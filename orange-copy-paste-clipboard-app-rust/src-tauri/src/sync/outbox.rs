//! What still needs to reach the server, persisted in the `sync_outbox` table.
//!
//! One row per entry key, holding intent and nothing else: this item needs
//! sending, or this item needs deleting. Content, groups and keys are read when
//! the row is sent, so a retry never carries an old copy to an old list of
//! groups. Two changes to one item are one row, and the newest one decides what
//! the row asks for.
//!
//! A row leaves only when the server has answered the version that was sent. An
//! item changed while its push was in the air has a newer `rev` than the
//! [`Ticket`] the push holds, so the answer does not clear it and it goes out
//! again. Nothing is marked while a push runs: the row simply stays, and a
//! process that dies mid-push sends it again on the next launch.
//!
//! A push the server will never take keeps its row too, with a [`Refusal`]. It
//! is not sent again until the user retries it or changes the item.
//!
//! Losing a `Delete` row loses the deletion: the local copy is already gone, so
//! nothing else records it, and the next restore would bring the item back.

use rusqlite::{params, Connection};
use serde::Deserialize;
use uuid::Uuid;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::storage::Db;

/// What a row asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Upsert,
    Delete,
}

impl Action {
    fn as_str(self) -> &'static str {
        match self {
            Self::Upsert => "upsert",
            Self::Delete => "delete",
        }
    }
}

/// Why a push will not go through however often it is sent. The code is stored
/// and handed to the UI, so a code never changes meaning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    EntryTooLarge,
    AccountFull,
    NotYourEntry,
    NotAMember,
    InvalidBlob,
    FileTooLarge,
    StorageFull,
    Unreadable,
    /// The server only takes a format this build cannot write.
    NewerFormat,
    /// Anything the server says that this build has no word for.
    Rejected,
}

impl Refusal {
    const ALL: [Self; 10] = [
        Self::EntryTooLarge,
        Self::AccountFull,
        Self::NotYourEntry,
        Self::NotAMember,
        Self::InvalidBlob,
        Self::FileTooLarge,
        Self::StorageFull,
        Self::Unreadable,
        Self::NewerFormat,
        Self::Rejected,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Self::EntryTooLarge => "entry_too_large",
            Self::AccountFull => "account_full",
            Self::NotYourEntry => "not_your_entry",
            Self::NotAMember => "not_a_member",
            Self::InvalidBlob => "invalid_blob",
            Self::FileTooLarge => "file_too_large",
            Self::StorageFull => "storage_full",
            Self::Unreadable => "unreadable",
            Self::NewerFormat => "newer_format",
            Self::Rejected => "rejected",
        }
    }

    pub fn from_code(code: &str) -> Self {
        Self::ALL.into_iter().find(|r| r.code() == code).unwrap_or(Self::Rejected)
    }

    /// The reason in an error answer. Its message ends with the server's own
    /// `detail`, which is a code for the refusals that have one.
    pub fn from_error(e: &crate::sync::client::ApiError) -> Self {
        if e.status == Some(413) {
            return Self::EntryTooLarge;
        }
        Self::from_code(e.message.rsplit(' ').next().unwrap_or_default())
    }

    /// What the user reads.
    pub fn message(self, action: Action) -> &'static str {
        if action == Action::Delete {
            return "The server refused to delete this item. It is still in the cloud.";
        }
        match self {
            Self::EntryTooLarge => "Too big to sync. It stays on this device.",
            Self::AccountFull => {
                "Your account has reached its limit of synced items. Remove some from the cloud, then try again."
            }
            Self::NotYourEntry => "Only the member who wrote this can change it in the group.",
            Self::NotAMember => {
                "You are no longer in a group this item is shared in. Stop sharing it there, then try again."
            }
            Self::InvalidBlob => "The server could not find the uploaded file. Try again.",
            Self::FileTooLarge => {
                "Over the size limit for synced images and files. It stays on this device."
            }
            Self::StorageFull => {
                "Cloud storage is full. Remove some synced files or larger images, then try again."
            }
            Self::Unreadable => "The file could not be read. It may have been moved or deleted.",
            Self::NewerFormat => "Update the app to sync this item. Until then it stays on this device.",
            Self::Rejected => "The server refused this item. It stays on this device.",
        }
    }
}

#[derive(Debug, Clone)]
struct Row {
    action: Action,
    /// When the oldest change still waiting here was made. A later change to
    /// the same item keeps it.
    created_at: u64,
    /// When the newest change was made. The last-write-wins time the push
    /// carries, so a change that waited offline does not outrank one made
    /// elsewhere since.
    touched_at: u64,
    /// Names the newest change on every device it reaches. A resend keeps it.
    trace: Uuid,
    /// Which version of the row this is. Memory only: no push outlives the
    /// process that would compare it.
    rev: u64,
    refused: Option<(Refusal, u64)>,
    /// The user has cleared this refusal from the "not synced" list.
    dismissed: bool,
    /// v3 only: the finished push, from sealing until the server's answer. It
    /// goes out again as it is, whatever changed since.
    sealed: Option<String>,
}

/// The version of a row a push was started for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ticket {
    pub action: Action,
    pub touched_at: u64,
    pub trace: Uuid,
    pub rev: u64,
}

/// One refused row, for the "not synced" list.
#[derive(Debug, Clone)]
pub struct Refused {
    pub key: String,
    pub action: Action,
    pub reason: Refusal,
    pub at: u64,
    pub dismissed: bool,
}

pub struct Outbox {
    rows: HashMap<String, Row>,
    db: Arc<Db>,
    /// Keys changed since the last write that landed.
    dirty: HashSet<String>,
    next_rev: u64,
}

fn read_rows(conn: &Connection) -> rusqlite::Result<HashMap<String, Row>> {
    let mut st = conn.prepare(
        "SELECT key, action, created_at, touched_at, refused, refused_at, dismissed, trace_id, sealed FROM sync_outbox",
    )?;
    let rows = st.query_map([], |r| {
        let action = match r.get::<_, String>(1)?.as_str() {
            "delete" => Action::Delete,
            _ => Action::Upsert,
        };
        let refused_at = r.get::<_, Option<i64>>(5)?.unwrap_or_default() as u64;
        Ok((
            r.get::<_, String>(0)?,
            Row {
                action,
                created_at: r.get::<_, i64>(2)? as u64,
                touched_at: r.get::<_, i64>(3)? as u64,
                trace: r
                    .get::<_, Option<String>>(7)?
                    .and_then(|t| Uuid::parse_str(&t).ok())
                    .unwrap_or_else(Uuid::new_v4),
                rev: 0,
                refused: r
                    .get::<_, Option<String>>(4)?
                    .map(|code| (Refusal::from_code(&code), refused_at)),
                dismissed: r.get(6)?,
                sealed: r.get(8)?,
            },
        ))
    })?;
    rows.collect()
}

impl Outbox {
    pub fn load(db: Arc<Db>) -> Self {
        let rows = db.read("load outbox", read_rows).unwrap_or_default();
        Self { rows, db, dirty: HashSet::new(), next_rev: 1 }
    }

    /// The keep set read straight from the table, for the exit flush with sync
    /// off. `None` when the read failed.
    pub fn keep_keys_in(db: &Db) -> Option<Vec<String>> {
        Some(keep_keys(&db.read("read outbox keys", read_rows)?))
    }

    /// Write every row changed since the last write that landed.
    fn persist(&mut self) {
        if self.dirty.is_empty() {
            return;
        }
        let (rows, dirty) = (&self.rows, &self.dirty);
        let written = self.db.write("write outbox", |tx| {
            let mut upsert = tx.prepare(
                "INSERT INTO sync_outbox (key, action, created_at, touched_at, refused, refused_at, dismissed, trace_id, sealed)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                 ON CONFLICT(key) DO UPDATE SET action = excluded.action,
                     created_at = excluded.created_at, touched_at = excluded.touched_at,
                     refused = excluded.refused, refused_at = excluded.refused_at,
                     dismissed = excluded.dismissed, trace_id = excluded.trace_id,
                     sealed = excluded.sealed",
            )?;
            let mut delete = tx.prepare("DELETE FROM sync_outbox WHERE key = ?1")?;
            for key in dirty {
                match rows.get(key) {
                    Some(r) => upsert.execute(params![
                        key,
                        r.action.as_str(),
                        r.created_at as i64,
                        r.touched_at as i64,
                        r.refused.map(|(why, _)| why.code()),
                        r.refused.map(|(_, at)| at as i64),
                        r.dismissed,
                        r.trace.to_string(),
                        r.sealed,
                    ])?,
                    None => delete.execute([key])?,
                };
            }
            Ok(())
        });
        if written.is_some() {
            self.dirty.clear();
        }
    }

    /// Ask for `key` to be sent. A row already there takes the new action and
    /// starts over: a refusal was about the old version.
    pub fn enqueue(&mut self, key: &str, action: Action, now: u64) {
        self.enqueue_many(std::iter::once(key), action, now);
    }

    /// [`Self::enqueue`] for a change that already has its trace id.
    pub fn enqueue_as(&mut self, key: &str, action: Action, now: u64, trace: Uuid) {
        self.put(key, action, now, trace);
        self.persist();
    }

    /// [`Self::enqueue`] for several keys, with one write.
    pub fn enqueue_many<'a>(&mut self, keys: impl Iterator<Item = &'a str>, action: Action, now: u64) {
        for key in keys {
            self.put(key, action, now, Uuid::new_v4());
        }
        self.persist();
    }

    fn put(&mut self, key: &str, action: Action, now: u64, trace: Uuid) {
        let rev = self.next_rev;
        self.next_rev += 1;
        let (created_at, touched_at, sealed) = match self.rows.remove(key) {
            // Strictly later, or the server reads a second change made in
            // the same millisecond as one it already has.
            Some(old) => (old.created_at, now.max(old.touched_at + 1), old.sealed),
            None => (now, now, None),
        };
        self.rows.insert(
            key.to_string(),
            Row { action, created_at, touched_at, trace, rev, refused: None, dismissed: false, sealed },
        );
        self.dirty.insert(key.to_string());
    }

    /// The version of `key` to send now, or `None` when nothing is due: no
    /// row, or one the server refused.
    pub fn ticket(&self, key: &str) -> Option<Ticket> {
        self.rows
            .get(key)
            .filter(|r| r.refused.is_none())
            .map(|r| Ticket { action: r.action, touched_at: r.touched_at, trace: r.trace, rev: r.rev })
    }

    /// The push sealed for `key` that the server has not answered yet.
    pub fn sealed(&self, key: &str) -> Option<&str> {
        self.rows.get(key)?.sealed.as_deref()
    }

    /// Keep a sealed push, or drop it once it is answered.
    pub fn set_sealed(&mut self, key: &str, sealed: Option<String>) {
        if let Some(row) = self.rows.get_mut(key) {
            row.sealed = sealed;
            self.dirty.insert(key.to_string());
            self.persist();
        }
    }

    /// The server has answered version `rev`. Returns whether the row went:
    /// false when the item changed since, and has to go out again.
    pub fn done(&mut self, key: &str, rev: u64) -> bool {
        if self.rows.get(key).is_none_or(|r| r.rev != rev) {
            return false;
        }
        self.rows.remove(key);
        self.dirty.insert(key.to_string());
        self.persist();
        true
    }

    /// Version `rev` will never be accepted. Returns whether that was recorded:
    /// a newer version has not been judged yet, so it stays due.
    pub fn refuse(&mut self, key: &str, rev: u64, why: Refusal, now: u64) -> bool {
        let Some(row) = self.rows.get_mut(key).filter(|r| r.rev == rev) else {
            return false;
        };
        row.refused = Some((why, now));
        self.dirty.insert(key.to_string());
        self.persist();
        true
    }

    /// Drop a row that has nothing left to send.
    pub fn forget(&mut self, key: &str) {
        if self.rows.remove(key).is_some() {
            self.dirty.insert(key.to_string());
            self.persist();
        }
    }

    pub fn contains(&self, key: &str) -> bool {
        self.rows.contains_key(key)
    }

    pub fn is_delete(&self, key: &str) -> bool {
        self.rows.get(key).is_some_and(|r| r.action == Action::Delete)
    }

    /// Keys due to be sent, oldest first.
    pub fn due(&self) -> Vec<String> {
        let mut due: Vec<(&u64, &String)> = self
            .rows
            .iter()
            .filter(|(_, r)| r.refused.is_none())
            .map(|(k, r)| (&r.created_at, k))
            .collect();
        due.sort_unstable();
        due.into_iter().map(|(_, k)| k.clone()).collect()
    }

    /// Keys a restore or a merged live row must not bring back: due work, and a
    /// deletion the server refused, which the user still asked for.
    pub fn keep_out(&self) -> Vec<String> {
        self.rows
            .iter()
            .filter(|(_, r)| r.refused.is_none() || r.action == Action::Delete)
            .map(|(k, _)| k.clone())
            .collect()
    }

    /// Keys the exit flush keeps with Keep history off. A refusal the user has
    /// dismissed no longer holds its item.
    pub fn keep_keys(&self) -> Vec<String> {
        keep_keys(&self.rows)
    }

    /// Every refused row, newest first.
    pub fn refused(&self) -> Vec<Refused> {
        let mut out: Vec<Refused> = self
            .rows
            .iter()
            .filter_map(|(key, r)| {
                r.refused.map(|(reason, at)| Refused {
                    key: key.clone(),
                    action: r.action,
                    reason,
                    at,
                    dismissed: r.dismissed,
                })
            })
            .collect();
        out.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| a.key.cmp(&b.key)));
        out
    }

    /// Clear the "not synced" list. The rows stay refused, so the items keep
    /// their badge and still wait for a retry or a change.
    pub fn dismiss_refused(&mut self) {
        for (key, row) in &mut self.rows {
            if row.refused.is_some() && !row.dismissed {
                row.dismissed = true;
                self.dirty.insert(key.clone());
            }
        }
        self.persist();
    }

    /// Forget everything: the signed-in account changed. A row names an item
    /// on this device, so left behind it would send the old account's items to
    /// the new one.
    pub fn reset(&mut self) {
        self.rows.clear();
        self.dirty.clear();
        self.db.write("reset outbox", |tx| tx.execute("DELETE FROM sync_outbox", []).map(|_| ()));
    }

    /// Move the ops of the old `sync_pending.json` (and its in-flight file)
    /// into the table, once. Returns how many ops were read.
    pub fn import_files(db: &Db, queue_path: &std::path::Path) -> Result<usize, String> {
        let mut ops: Vec<LegacyOp> = Vec::new();
        for file in [&queue_path.with_extension("inflight.json"), queue_path] {
            match std::fs::read(file) {
                Ok(bytes) => {
                    let parsed: Vec<LegacyOp> = serde_json::from_slice(&bytes)
                        .map_err(|e| format!("{}: {e}", file.display()))?;
                    ops.extend(parsed);
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("{}: {e}", file.display())),
            }
        }
        db.write("import queue", |tx| write_legacy(tx, &ops, crate::sync::now_ms()))
            .ok_or_else(|| "queue rows did not land".to_string())?;
        Ok(ops.len())
    }
}

fn keep_keys(rows: &HashMap<String, Row>) -> Vec<String> {
    rows.iter().filter(|(_, r)| !r.dismissed).map(|(k, _)| k.clone()).collect()
}

// ── The queue this replaced ─────────────────────────────────────────

/// An op of the old queue, which held finished ciphertext. Only read, to turn
/// each one into a row here.
#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum LegacyOp {
    Push { entry_json: String, entry_type: String },
    Update { entry_json: String, entry_type: String },
    Delete { client_id: String, entry_type: String },
    PushLocal { client_id: String, entry_type: String },
}

impl LegacyOp {
    /// Key, action, and the time of the change when the op carried one.
    fn intent(&self) -> Option<(String, Action, Option<u64>)> {
        #[derive(Deserialize)]
        struct Sent {
            client_id: String,
            updated_at: Option<u64>,
            deleted_at: Option<u64>,
        }
        match self {
            Self::Push { entry_json, entry_type } | Self::Update { entry_json, entry_type } => {
                let sent: Sent = serde_json::from_str(entry_json).ok()?;
                let action = if sent.deleted_at.is_some() { Action::Delete } else { Action::Upsert };
                Some((format!("{entry_type}:{}", sent.client_id), action, sent.updated_at))
            }
            Self::Delete { client_id, entry_type } => {
                Some((format!("{entry_type}:{client_id}"), Action::Delete, None))
            }
            Self::PushLocal { client_id, entry_type } => {
                Some((format!("{entry_type}:{client_id}"), Action::Upsert, None))
            }
        }
    }
}

/// Turn old ops, oldest first, into rows. The last op for an item decides, as
/// it did when they were replayed in order.
///
/// The ciphertext is dropped: the item is still here and is read again when the
/// row is sent. A row whose item turns out to be gone clears itself then, which
/// cannot be decided now because the item may not be imported yet.
fn write_legacy(conn: &Connection, ops: &[LegacyOp], now: u64) -> rusqlite::Result<()> {
    let mut st = conn.prepare(
        "INSERT INTO sync_outbox (key, action, created_at, touched_at) VALUES (?1, ?2, ?3, ?3)
         ON CONFLICT(key) DO UPDATE SET action = excluded.action,
             touched_at = max(touched_at, excluded.touched_at)",
    )?;
    for (key, action, at) in ops.iter().filter_map(LegacyOp::intent) {
        st.execute(params![key, action.as_str(), at.unwrap_or(now) as i64])?;
    }
    Ok(())
}

/// Schema step: every row of the old `sync_queue` into `sync_outbox`. Ops a
/// flush had taken sit at the lowest `seq`, so the order is the one they were
/// made in.
pub(crate) fn migrate_queue(conn: &Connection) -> rusqlite::Result<()> {
    let mut st = conn.prepare("SELECT op FROM sync_queue ORDER BY seq")?;
    let ops: Vec<LegacyOp> = st
        .query_map([], |r| r.get::<_, String>(0))?
        .filter_map(|json| serde_json::from_str(&json.ok()?).ok())
        .collect();
    write_legacy(conn, &ops, crate::sync::now_ms())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outbox() -> (Arc<Db>, Outbox) {
        let db = Db::open_in_memory();
        (Arc::clone(&db), Outbox::load(db))
    }

    #[test]
    fn several_changes_to_one_item_are_one_row() {
        let (db, mut out) = outbox();
        out.enqueue("clipboard:a", Action::Upsert, 100);
        out.enqueue("clipboard:a", Action::Upsert, 200);
        out.enqueue("clipboard:a", Action::Delete, 300);

        for out in [&out, &Outbox::load(db)] {
            assert_eq!(out.due(), vec!["clipboard:a"]);
            let t = out.ticket("clipboard:a").unwrap();
            assert_eq!((t.action, t.touched_at), (Action::Delete, 300));
            assert_eq!(out.rows["clipboard:a"].created_at, 100, "the wait started with the first");
        }
    }

    /// One action has one id, however often and from whichever run it is sent.
    #[test]
    fn a_trace_id_lasts_until_the_next_change() {
        let (db, mut out) = outbox();
        let id = Uuid::new_v4();
        out.enqueue_as("note:a", Action::Upsert, 100, id);
        assert_eq!(Outbox::load(Arc::clone(&db)).ticket("note:a").unwrap().trace, id);
        out.enqueue("note:a", Action::Upsert, 200);
        assert_ne!(out.ticket("note:a").unwrap().trace, id);
    }

    /// The server drops a push that is not strictly newer than what it has.
    #[test]
    fn a_second_change_in_the_same_millisecond_is_still_newer() {
        let (_, mut out) = outbox();
        out.enqueue("note:a", Action::Upsert, 100);
        out.enqueue("note:a", Action::Upsert, 100);
        assert_eq!(out.ticket("note:a").unwrap().touched_at, 101);
    }

    #[test]
    fn an_answer_for_an_old_version_leaves_the_row() {
        let (db, mut out) = outbox();
        out.enqueue("note:a", Action::Upsert, 100);
        let sent = out.ticket("note:a").unwrap();
        out.enqueue("note:a", Action::Upsert, 200);

        assert!(!out.done("note:a", sent.rev));
        assert!(!out.refuse("note:a", sent.rev, Refusal::Rejected, 300));
        assert!(out.ticket("note:a").is_some(), "the edit is still due");

        let sent = out.ticket("note:a").unwrap();
        assert!(out.done("note:a", sent.rev));
        assert!(!Outbox::load(db).contains("note:a"));
    }

    /// The server may have taken a push whose answer was lost, so exactly that
    /// one has to go out again, also after a restart and a later edit.
    #[test]
    fn a_sealed_push_is_kept_until_it_is_answered() {
        let (db, mut out) = outbox();
        out.enqueue("note:a", Action::Upsert, 100);
        out.set_sealed("note:a", Some("sealed".into()));
        out.enqueue("note:a", Action::Upsert, 200);

        let mut out = Outbox::load(Arc::clone(&db));
        assert_eq!(out.sealed("note:a"), Some("sealed"));
        out.set_sealed("note:a", None);

        let out = Outbox::load(db);
        assert_eq!(out.sealed("note:a"), None);
        assert!(out.ticket("note:a").is_some(), "the later edit is still due");
    }

    /// The process ends with a push in the air. The deletion is recorded
    /// nowhere else, so the row has to be there on the next launch.
    #[test]
    fn a_row_whose_push_never_finished_is_due_after_a_restart() {
        let (db, mut out) = outbox();
        out.enqueue_many(["clipboard:a", "clipboard:b"].into_iter(), Action::Delete, 100);
        let _in_the_air = out.ticket("clipboard:a").unwrap();
        drop(out);
        let next = Outbox::load(db);
        assert_eq!(next.due(), vec!["clipboard:a", "clipboard:b"]);
        assert!(next.is_delete("clipboard:a"));
    }

    #[test]
    fn a_refused_row_is_kept_with_its_code_and_not_due() {
        let (db, mut out) = outbox();
        out.enqueue("clipboard:a", Action::Upsert, 100);
        let t = out.ticket("clipboard:a").unwrap();
        assert!(out.refuse("clipboard:a", t.rev, Refusal::AccountFull, 200));

        let next = Outbox::load(db);
        assert!(next.due().is_empty() && next.ticket("clipboard:a").is_none());
        let refused = next.refused();
        assert_eq!(refused.len(), 1);
        assert_eq!(refused[0].reason.code(), "account_full");
        assert_eq!(refused[0].at, 200);
        assert_eq!(next.keep_keys(), vec!["clipboard:a"]);
        assert!(next.keep_out().is_empty(), "a refused upload blocks no merge");
    }

    #[test]
    fn a_retry_or_a_new_change_makes_a_refused_row_due_again() {
        let (_, mut out) = outbox();
        out.enqueue("clipboard:a", Action::Upsert, 100);
        let t = out.ticket("clipboard:a").unwrap();
        out.refuse("clipboard:a", t.rev, Refusal::Rejected, 200);
        out.enqueue("clipboard:a", Action::Upsert, 300);
        assert!(out.ticket("clipboard:a").is_some());
        assert!(out.refused().is_empty());
    }

    /// Dismissing clears the list, not the record: an item that never synced
    /// must not start to look as if it had.
    #[test]
    fn a_dismissed_refusal_stays_refused_and_releases_its_item() {
        let (db, mut out) = outbox();
        out.enqueue("clipboard:a", Action::Upsert, 100);
        let t = out.ticket("clipboard:a").unwrap();
        out.refuse("clipboard:a", t.rev, Refusal::Rejected, 200);
        out.dismiss_refused();
        assert_eq!(Outbox::keep_keys_in(&db), Some(Vec::new()));
        let next = Outbox::load(db);
        assert!(next.refused()[0].dismissed);
        assert!(next.due().is_empty());
    }

    #[test]
    fn a_refused_deletion_still_keeps_the_item_out() {
        let (_, mut out) = outbox();
        out.enqueue("clipboard:a", Action::Delete, 100);
        let t = out.ticket("clipboard:a").unwrap();
        out.refuse("clipboard:a", t.rev, Refusal::AccountFull, 200);
        assert_eq!(out.keep_out(), vec!["clipboard:a"]);
    }

    #[test]
    fn a_different_account_starts_empty() {
        let (db, mut out) = outbox();
        out.enqueue("clipboard:a", Action::Upsert, 100);
        out.reset();
        assert!(out.due().is_empty() && Outbox::load(db).due().is_empty());
    }

    #[test]
    fn codes_round_trip_and_an_unknown_one_is_rejected() {
        for r in Refusal::ALL {
            assert_eq!(Refusal::from_code(r.code()), r);
        }
        assert_eq!(Refusal::from_code("something new"), Refusal::Rejected);
        let err = |status, message: &str| crate::sync::client::ApiError {
            status: Some(status),
            message: message.to_string(),
        };
        assert_eq!(Refusal::from_error(&err(422, "push 422: not_a_member")), Refusal::NotAMember);
        assert_eq!(Refusal::from_error(&err(413, "push 413: x")), Refusal::EntryTooLarge);
        assert_eq!(Refusal::from_error(&err(422, "push 422: a body error")), Refusal::Rejected);
    }

    fn push(id: &str, at: u64) -> String {
        let entry = serde_json::json!({ "client_id": id, "updated_at": at, "group_ids": ["s"] });
        serde_json::json!({ "op": "push", "entry_type": "clipboard", "entry_json": entry.to_string() })
            .to_string()
    }

    fn delete(id: &str) -> String {
        serde_json::json!({ "op": "delete", "entry_type": "clipboard", "client_id": id }).to_string()
    }

    /// The upgrade of an install with work waiting: each item keeps exactly one
    /// row, the last op decides, and an op that will not read costs only itself.
    #[test]
    fn the_old_queue_table_becomes_one_row_per_item() {
        let conn = Connection::open_in_memory().unwrap();
        crate::storage::schema::migrate_to(&conn, 2).unwrap();
        let ops = [
            // Taken by a flush that never settled.
            (push("edited", 100), true),
            (push("edited", 200), false),
            (push("deleted", 100), false),
            (delete("deleted"), false),
            (delete("back-again"), false),
            (push("back-again", 300), false),
            (r#"{"op":"push_local","entry_type":"clipboard","client_id":"image"}"#.into(), false),
            ("not json".into(), false),
        ];
        for (op, inflight) in ops {
            conn.execute("INSERT INTO sync_queue (op, inflight) VALUES (?1, ?2)", params![op, inflight])
                .unwrap();
        }
        crate::storage::schema::migrate(&conn).unwrap();

        let rows = read_rows(&conn).unwrap();
        assert_eq!(rows.len(), 4);
        let row = |id: &str| &rows[&format!("clipboard:{id}")];
        assert_eq!((row("edited").action, row("edited").touched_at), (Action::Upsert, 200));
        assert_eq!(row("edited").created_at, 100);
        assert_eq!(row("deleted").action, Action::Delete);
        assert_eq!(row("back-again").action, Action::Upsert);
        assert_eq!(row("image").action, Action::Upsert);
        assert!(rows.values().all(|r| r.refused.is_none()));
    }

    #[test]
    fn the_old_queue_files_import_in_flight_first() {
        let db = Db::open_in_memory();
        let dir = std::env::temp_dir().join(format!("rovertools-queue-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sync_pending.json");
        std::fs::write(&path, format!("[{},{}]", delete("a"), push("b", 5))).unwrap();
        std::fs::write(path.with_extension("inflight.json"), format!("[{}]", push("a", 1))).unwrap();
        assert_eq!(Outbox::import_files(&db, &path).unwrap(), 3);
        let out = Outbox::load(db);
        assert!(out.is_delete("clipboard:a"), "the in-flight push came before the deletion");
        assert_eq!(out.ticket("clipboard:b").unwrap().touched_at, 5);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
