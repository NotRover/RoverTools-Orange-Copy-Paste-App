//! Reminder records and the `reminders` table they are written through to.

use std::sync::Arc;

use rusqlite::{params, Row};
use serde::Serialize;

use crate::storage::cipher::Cipher;
use crate::storage::Db;

/// How long a finished reminder stays on the Reminders screen. The list is for
/// what is still to do, so the finished ones are cleared out at launch.
const DONE_TTL_MS: u64 = 30 * 24 * 60 * 60 * 1000;

/// The longest note kept. A sticky note, not a document: the Notes screen is
/// where a longer one belongs.
pub const MAX_NOTE_CHARS: usize = 1000;

/// A link to come back to. Times are this machine's own clock, not the shared
/// one (`clock::now_ms`): "tomorrow at 9" means 9 on the clock the user sees.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Reminder {
    pub id: String,
    pub url: String,
    /// The site's name, worked out from `url` and not stored.
    pub site: String,
    pub note: String,
    pub due_at: u64,
    pub created_at: u64,
    /// When the user was told it is due. Cleared by giving it a new time.
    pub fired_at: Option<u64>,
    pub done_at: Option<u64>,
}

#[derive(Debug, Default)]
pub struct ReminderStore {
    items: Vec<Reminder>,
    db: Option<Arc<Db>>,
    cipher: Option<Arc<Cipher>>,
}

fn row_to_reminder(r: &Row, cipher: Option<&Cipher>) -> rusqlite::Result<Option<Reminder>> {
    let id: String = r.get("id")?;
    let (mut url, mut note): (String, String) = (r.get("url")?, r.get("note")?);
    if r.get::<_, bool>("enc")? {
        let open = |column: &str, sealed: &str| cipher?.open("reminders", &id, column, sealed).ok();
        let (Some(u), Some(n)) = (open("url", &url), open("note", &note)) else {
            return Ok(None);
        };
        (url, note) = (u, n);
    }
    let time = |column: &str| r.get::<_, Option<i64>>(column).map(|t| t.map(|t| t as u64));
    Ok(Some(Reminder {
        site: super::links::site_name(&url),
        url,
        note,
        due_at: r.get::<_, i64>("due_at")? as u64,
        created_at: r.get::<_, i64>("created_at")? as u64,
        fired_at: time("fired_at")?,
        done_at: time("done_at")?,
        id,
    }))
}

impl ReminderStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn attach_db(&mut self, db: Arc<Db>) {
        self.db = Some(db);
    }

    /// The cipher rows are written with from now on. `None` writes plain text.
    pub fn set_cipher(&mut self, cipher: Option<Arc<Cipher>>) {
        self.cipher = cipher;
    }

    pub fn encrypted(&self) -> bool {
        self.cipher.is_some()
    }

    /// Replace memory with the table, without the finished ones past
    /// [`DONE_TTL_MS`]. A sealed row this launch cannot open stays on disk.
    pub fn load_from_db(&mut self, now: u64) -> bool {
        let Some(db) = self.db.clone() else {
            return false;
        };
        let cutoff = now.saturating_sub(DONE_TTL_MS) as i64;
        db.write("clear finished reminders", |tx| {
            tx.execute("DELETE FROM reminders WHERE done_at < ?1", [cutoff])
        });
        let cipher = self.cipher.clone();
        let Some(rows) = db.read("load reminders", |c| {
            let mut st = c.prepare("SELECT * FROM reminders")?;
            let rows = st.query_map([], |r| row_to_reminder(r, cipher.as_deref()))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        }) else {
            return false;
        };
        let total = rows.len();
        self.items = rows.into_iter().flatten().collect();
        if self.items.len() < total {
            log::warn!(target: "storage", "{} reminders skipped: sealed and not opened by this launch's key", total - self.items.len());
        }
        true
    }

    /// Write every reminder held, for turning encryption at rest on or off.
    pub fn persist_all(&self) -> bool {
        self.write_rows(&self.items)
    }

    fn write_rows(&self, items: &[Reminder]) -> bool {
        let Some(db) = &self.db else {
            return false;
        };
        let cipher = self.cipher.as_deref();
        db.write("write reminders", |tx| {
            let mut st = tx.prepare(
                "INSERT OR REPLACE INTO reminders
                     (id, url, note, due_at, created_at, fired_at, done_at, enc)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            )?;
            for r in items {
                let text = |column: &str, plain: &str| match cipher {
                    Some(c) => c
                        .seal("reminders", &r.id, column, plain)
                        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(e.into())),
                    None => Ok(plain.to_string()),
                };
                st.execute(params![
                    r.id,
                    text("url", &r.url)?,
                    text("note", &r.note)?,
                    r.due_at as i64,
                    r.created_at as i64,
                    r.fired_at.map(|t| t as i64),
                    r.done_at.map(|t| t as i64),
                    cipher.is_some(),
                ])?;
            }
            Ok(())
        })
        .is_some()
    }

    /// Every reminder, soonest first.
    pub fn all(&self) -> Vec<Reminder> {
        let mut items = self.items.clone();
        items.sort_by_key(|r| r.due_at);
        items
    }

    pub fn find(&self, id: &str) -> Option<&Reminder> {
        self.items.iter().find(|r| r.id == id)
    }

    /// Whether this link already has a reminder still to come.
    pub fn is_waiting(&self, url: &str) -> bool {
        self.items.iter().any(|r| r.url == url && r.done_at.is_none())
    }

    pub fn add(&mut self, url: String, note: String, due_at: u64, now: u64) -> Reminder {
        let reminder = Reminder {
            id: uuid::Uuid::new_v4().to_string(),
            site: super::links::site_name(&url),
            url,
            note,
            due_at,
            created_at: now,
            fired_at: None,
            done_at: None,
        };
        self.write_rows(std::slice::from_ref(&reminder));
        self.items.push(reminder.clone());
        reminder
    }

    /// Change one reminder and write it. `None` when it is gone.
    fn change(&mut self, id: &str, f: impl FnOnce(&mut Reminder)) -> Option<Reminder> {
        let item = self.items.iter_mut().find(|r| r.id == id)?;
        f(item);
        let changed = item.clone();
        self.write_rows(std::slice::from_ref(&changed));
        Some(changed)
    }

    /// A new time makes it a reminder to come again, whatever it was before.
    pub fn update(&mut self, id: &str, note: Option<String>, due_at: Option<u64>) -> Option<Reminder> {
        self.change(id, |r| {
            if let Some(note) = note {
                r.note = note;
            }
            if let Some(due_at) = due_at.filter(|t| *t != r.due_at) {
                r.due_at = due_at;
                r.fired_at = None;
                r.done_at = None;
            }
        })
    }

    pub fn finish(&mut self, id: &str, now: u64) -> Option<Reminder> {
        self.change(id, |r| r.done_at = Some(now))
    }

    pub fn delete(&mut self, id: &str) -> bool {
        let Some(at) = self.items.iter().position(|r| r.id == id) else {
            return false;
        };
        self.items.remove(at);
        if let Some(db) = &self.db {
            db.write("delete reminder", |tx| {
                tx.execute("DELETE FROM reminders WHERE id = ?1", [id])
            });
        }
        true
    }

    /// The reminders whose time has come, marked as told, soonest first.
    pub fn take_due(&mut self, now: u64) -> Vec<Reminder> {
        let mut due: Vec<Reminder> = self
            .items
            .iter_mut()
            .filter(|r| r.due_at <= now && r.fired_at.is_none() && r.done_at.is_none())
            .map(|r| {
                r.fired_at = Some(now);
                r.clone()
            })
            .collect();
        if !due.is_empty() {
            self.write_rows(&due);
            due.sort_by_key(|r| r.due_at);
        }
        due
    }
}

/// Whether the row for `id` is sealed. For tests of the rewrite.
#[cfg(test)]
pub(crate) fn is_sealed(db: &Db, id: &str) -> Option<bool> {
    use rusqlite::OptionalExtension;
    db.read("enc", |c| {
        c.query_row("SELECT enc FROM reminders WHERE id = ?1", [id], |r| r.get(0)).optional()
    })
    .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINK: &str = "https://www.tiktok.com/@a/video/1";

    fn store(db: &Arc<Db>) -> ReminderStore {
        let mut s = ReminderStore::new();
        s.attach_db(Arc::clone(db));
        s
    }

    #[test]
    fn a_reminder_comes_due_once_and_survives_a_restart() {
        let db = Db::open_in_memory();
        let mut s = store(&db);
        let r = s.add(LINK.into(), "pasta recipe".into(), 1_000, 10);
        assert_eq!(r.site, "TikTok");
        assert!(s.take_due(999).is_empty());

        // The app was closed when it came due.
        let mut s = store(&db);
        assert!(s.load_from_db(5_000));
        assert_eq!(s.all(), vec![r.clone()]);
        assert_eq!(s.take_due(5_000)[0].id, r.id);
        assert!(s.take_due(6_000).is_empty());

        // Told already, so the next launch does not tell again.
        let mut s = store(&db);
        s.load_from_db(7_000);
        assert!(s.take_due(7_000).is_empty());
        assert!(s.is_waiting(LINK));
    }

    #[test]
    fn a_new_time_makes_it_come_due_again() {
        let db = Db::open_in_memory();
        let mut s = store(&db);
        let id = s.add(LINK.into(), String::new(), 1_000, 10).id;
        s.take_due(1_000);
        s.update(&id, Some("watch first".into()), None);
        assert!(s.take_due(9_000).is_empty(), "a note alone does not");
        s.update(&id, None, Some(10_000));
        assert!(s.take_due(9_999).is_empty());
        assert_eq!(s.take_due(10_000)[0].note, "watch first");
    }

    #[test]
    fn a_finished_one_never_comes_due_and_is_cleared_out_later() {
        let db = Db::open_in_memory();
        let mut s = store(&db);
        let id = s.add(LINK.into(), String::new(), 1_000, 10).id;
        s.finish(&id, 500);
        assert!(s.take_due(2_000).is_empty());
        assert!(!s.is_waiting(LINK));
        s.load_from_db(500 + DONE_TTL_MS);
        assert_eq!(s.all().len(), 1);
        s.load_from_db(501 + DONE_TTL_MS);
        assert!(s.all().is_empty());
    }

    #[test]
    fn a_deleted_one_is_gone_from_the_table() {
        let db = Db::open_in_memory();
        let mut s = store(&db);
        let id = s.add(LINK.into(), String::new(), 1_000, 10).id;
        assert!(s.delete(&id));
        assert!(!s.delete(&id));
        s.load_from_db(20);
        assert!(s.all().is_empty());
    }

    #[test]
    fn a_sealed_row_needs_its_key_and_is_kept_without_it() {
        let db = Db::open_in_memory();
        let cipher = Some(Arc::new(Cipher::generate()));
        let mut s = store(&db);
        s.set_cipher(cipher.clone());
        let id = s.add(LINK.into(), "private".into(), 1_000, 10).id;
        let on_disk: String = db
            .read("raw", |c| c.query_row("SELECT url || note FROM reminders", [], |r| r.get(0)))
            .unwrap();
        assert!(!on_disk.contains("tiktok") && !on_disk.contains("private"));
        assert_eq!(is_sealed(&db, &id), Some(true));

        let mut locked = store(&db);
        locked.load_from_db(20);
        assert!(locked.all().is_empty());
        locked.set_cipher(cipher);
        locked.load_from_db(20);
        assert_eq!(locked.all()[0].note, "private");
    }
}
