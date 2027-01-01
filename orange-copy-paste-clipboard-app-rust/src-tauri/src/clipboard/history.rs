//! Clipboard history store.
//!
//! Holds every clipboard entry in memory, most recent first (text, rich text,
//! file lists, or images externalised to files).  The store is wrapped
//! in a [`parking_lot::Mutex`] so it can be shared across Tauri commands and
//! global-shortcut handlers.

use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::fs;

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use rusqlite::params;
use serde::{Deserialize, Serialize};

use crate::storage::cipher::Cipher;
use crate::storage::Db;

// Constants

/// Largest text-shaped payload (text, rich text, file list) kept in history.
///
/// Until this existed nothing capped how large one entry could be - and every
/// entry is duplicated several times over on its way to the user: into the
/// store, into each webview that shows it, into
/// MessagePack on every flush, and into ciphertext when sync pushes it. That
/// multiplier is harmless for a paragraph and fatal for a whole file; one
/// 500 MB copy took the process to several GB and crashed the UI.
///
/// Refusing past this point costs the user a history row and nothing else. The
/// OS clipboard is never touched by the capture path, so the data is still
/// there and an ordinary paste still works - and the refusal always shows a
/// toast, whatever the notification settings say, because the only other sign
/// is the item's absence.
///
/// Well above what the server will store (see `Limits::inline_bytes` in
/// `sync`), on purpose: what this app holds locally and what a row in the cloud
/// may weigh are different questions, and history is useful without sync. An
/// item between the two is kept and marked local-only.
pub const MAX_TEXT_BYTES: usize = 4 * 1024 * 1024;

/// Separator embedded in an `Html` entry's content between the HTML fragment
/// and its plain-text fallback.  Written by `new_html`, split by `html_parts`.
const HTML_PLAINTEXT_MARKER: &str = "\n---PLAINTEXT---\n";

/// Format a human-readable label for a clipboard image from its timestamp.
fn format_image_label(timestamp_ms: u64) -> String {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
        use windows_sys::Win32::System::Time::{
            FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime,
        };

        // Windows FILETIME epoch = 1601-01-01, offset from Unix epoch = 11644473600 seconds
        let ft_ticks =
            ((timestamp_ms / 1000) + 11_644_473_600) * 10_000_000 + (timestamp_ms % 1000) * 10_000;
        let ft = FILETIME {
            dwLowDateTime: ft_ticks as u32,
            dwHighDateTime: (ft_ticks >> 32) as u32,
        };
        let mut utc_st: SYSTEMTIME = unsafe { std::mem::zeroed() };
        let mut local_st: SYSTEMTIME = unsafe { std::mem::zeroed() };
        unsafe {
            FileTimeToSystemTime(&ft, &mut utc_st);
            SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc_st, &mut local_st);
        }
        let months = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ];
        let month = months
            .get(local_st.wMonth.wrapping_sub(1) as usize)
            .unwrap_or(&"???");
        let (h12, ampm) = match local_st.wHour {
            0 => (12, "AM"),
            1..=11 => (local_st.wHour, "AM"),
            12 => (12, "PM"),
            _ => (local_st.wHour - 12, "PM"),
        };
        format!(
            "Image {} {}, {}:{:02} {}",
            month, local_st.wDay, h12, local_st.wMinute, ampm
        )
    }
    #[cfg(not(windows))]
    {
        // The same label, from libc's local time.
        let secs = (timestamp_ms / 1000) as libc::time_t;
        let mut tm: libc::tm = unsafe { std::mem::zeroed() };
        unsafe {
            libc::localtime_r(&secs, &mut tm);
        }
        let months = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ];
        let month = months.get(tm.tm_mon as usize).unwrap_or(&"???");
        let (h12, ampm) = match tm.tm_hour {
            0 => (12, "AM"),
            1..=11 => (tm.tm_hour, "AM"),
            12 => (12, "PM"),
            _ => (tm.tm_hour - 12, "PM"),
        };
        format!("Image {} {}, {}:{:02} {}", month, tm.tm_mday, h12, tm.tm_min, ampm)
    }
}

/// Global monotonically increasing ID counter for clipboard entries.
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// Advance the global ID counter past any loaded IDs to avoid collisions.
fn advance_id_past(entries: &[ClipboardEntry]) {
    let max_id = entries
        .iter()
        .filter_map(|e| e.id.parse::<u64>().ok())
        .max()
        .unwrap_or(0);
    let _ = NEXT_ID.fetch_max(max_id + 1, Ordering::Relaxed);
}

/// Decode a `data:<mime>;base64,<data>` URL and write the raw image bytes
/// to the images directory.  The file is named `{id}_{label}.{ext}` so it
/// is both human-readable and unique.  Returns the absolute file path on
/// success, or `None` if decoding / writing fails.
fn save_image_to_disk(entry: &ClipboardEntry, images_dir: &std::path::Path) -> Option<String> {
    let pos = entry.content.find(";base64,")?;
    let mime = &entry.content[5..pos];
    let b64_data = &entry.content[pos + 8..];
    let raw = B64.decode(b64_data).ok()?;

    let ext = match mime {
        "image/jpeg" | "image/jpg" => "jpg",
        "image/webp" => "webp",
        "image/gif" => "gif",
        "image/bmp" => "bmp",
        _ => "png",
    };

    let name = entry.name.as_deref().unwrap_or("Image");
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == ' ' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let filename = format!("{}_{}.{}", entry.id, safe.trim(), ext);
    let filepath = images_dir.join(&filename);

    // Atomic: the caller stores this path on the entry, so a truncated file here
    // becomes a permanently broken thumbnail. Unflushed — images can be large and
    // this runs on the capture path, and a power cut costs one thumbnail.
    crate::health::replace_atomic(&filepath, &raw).ok()?;

    Some(filepath.to_string_lossy().to_string())
}

/// Check whether two entries have equivalent content.
///
/// For most entry types this is a simple string comparison.  For images,
/// the `content` field might be a data-URL in one entry and a file path
/// in the other (after externalisation).  To handle that cheaply, each
/// image entry carries a `content_hash` computed from the original
/// data-URL at creation time.  Comparing two u64 hashes is O(1) with no
/// I/O or base64 decoding.
pub(crate) fn content_matches(a: &ClipboardEntry, b: &ClipboardEntry) -> bool {
    if a.kind != b.kind {
        return false;
    }
    if a.content == b.content {
        return true;
    }
    // For images, compare the content hash (survives externalisation).
    if a.kind == EntryKind::Image {
        if let (Some(ha), Some(hb)) = (a.content_hash, b.content_hash) {
            return ha == hb;
        }
    }
    false
}

/// What [`ClipboardHistory::capture`] did with a capture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Captured {
    /// A new entry was prepended.
    Added,
    /// An existing entry with the same content was moved to the top.
    Moved,
    /// The newest entry already holds this content; nothing changed.
    Unchanged,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum EntryKind {
    Text,
    Image,
    File,
    Html,
}

impl EntryKind {
    /// Short lowercase label for this kind, used in event payloads and popups.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Image => "image",
            Self::File => "file",
            Self::Html => "html",
        }
    }

    /// Parse a wire label back into an `EntryKind` (defaults to `Text`).
    pub fn from_label(label: &str) -> Self {
        match label {
            "image" => Self::Image,
            "file" => Self::File,
            "html" => Self::Html,
            _ => Self::Text,
        }
    }
}

/// A single clipboard history entry.
///
/// `content` is either a plain text string (for [`EntryKind::Text`]) or a
/// `data:image/png;base64,…` data-URL (for [`EntryKind::Image`]).
///
/// `Serialize` is written by hand below: serialisation is the IPC shape, and
/// it withholds a secret's text (`clipboard::secret`).
#[derive(Debug, Clone, Deserialize)]
pub struct ClipboardEntry {
    pub id: String,
    /// Serialised as `"type"` so the frontend sees `{ type: "text" | "image" }`.
    #[serde(rename = "type")]
    pub kind: EntryKind,
    pub content: String,
    /// Unix epoch in milliseconds, matching `Date.now()` on the JS side.
    pub timestamp: u64,
    /// Whether this entry is pinned (shown in paste popup's pinned section).
    #[serde(default)]
    pub pinned: bool,
    /// User-defined label tags assigned to this entry.
    #[serde(default)]
    pub labels: Vec<String>,
    /// Optional display name (e.g. "Image Mar 17, 2:45 PM" for clipboard images).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Whether the row on disk holds this entry's text sealed (section 7.1).
    /// Set by the write that stored it, never a request; the UI shows it as
    /// the shield badge.
    ///
    /// Last, and absent when false: an older build's MessagePack file is
    /// positional, with `name` dropped when `None`, so a field after `name`
    /// that is present when `name` is not would be read as the name. The
    /// import only ever reads such files, and never a sealed entry.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub encrypted: bool,
    /// Fast content fingerprint for image deduplication.  Computed from the
    /// original data-URL at creation time so it survives externalisation to
    /// a file path.  Not persisted — only relevant within a single session.
    #[serde(skip)]
    pub content_hash: Option<u64>,
}

/// The wire shape of [`ClipboardEntry`], borrowed so serialising does not
/// copy content. Field order and skips match the derived shape it replaced,
/// so a plain entry serialises byte for byte as before; a secret goes out
/// with empty `content` and its hint appended.
#[derive(Serialize)]
struct EntryWire<'a> {
    id: &'a str,
    #[serde(rename = "type")]
    kind: &'a EntryKind,
    content: &'a str,
    timestamp: u64,
    pinned: bool,
    labels: &'a [String],
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<&'a str>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    encrypted: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    secret: Option<crate::clipboard::secret::SecretHint>,
}

impl Serialize for ClipboardEntry {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let secret = self.is_secret();
        EntryWire {
            id: &self.id,
            kind: &self.kind,
            content: if secret { "" } else { &self.content },
            timestamp: self.timestamp,
            pinned: self.pinned,
            labels: &self.labels,
            name: self.name.as_deref(),
            encrypted: self.encrypted,
            secret: secret.then(|| crate::clipboard::secret::hint_for(self)),
        }
        .serialize(s)
    }
}

/// Whether an entry's content is within [`MAX_TEXT_BYTES`], and so small
/// enough to keep.
///
/// Image content is a path to a file on disk however large the picture is, so
/// it is always within the cap.
pub fn fits(entry: &ClipboardEntry) -> bool {
    entry.kind == EntryKind::Image || entry.content.len() <= MAX_TEXT_BYTES
}

/// Compute a fast 64-bit hash of the given string.
fn hash_content(s: &str) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut hasher);
    hasher.finish()
}

impl ClipboardEntry {
    fn new(kind: EntryKind, content: String) -> Self {
        // Corrected against the server rather than read raw, so an entry
        // copied here is comparable with one copied on another machine. See
        // `crate::clock`.
        let timestamp = crate::clock::now_ms();
        let name = if kind == EntryKind::Image {
            Some(format_image_label(timestamp))
        } else {
            None
        };
        let content_hash = if kind == EntryKind::Image {
            Some(hash_content(&content))
        } else {
            None
        };
        Self {
            // Globally-unique so it doubles as the cross-device sync client_id.
            id: uuid::Uuid::new_v4().to_string(),
            kind,
            content,
            timestamp,
            pinned: false,
            labels: Vec::new(),
            name,
            encrypted: false,
            content_hash,
        }
    }

    pub fn new_text(content: String) -> Self {
        Self::new(EntryKind::Text, content)
    }

    pub fn new_image(data_url: String) -> Self {
        Self::new(EntryKind::Image, data_url)
    }

    /// `content` stores newline-delimited absolute file paths.
    pub fn new_file(content: String) -> Self {
        Self::new(EntryKind::File, content)
    }

    /// `content` stores the HTML fragment extracted from CF_HTML.
    /// A plain-text fallback is embedded via [`HTML_PLAINTEXT_MARKER`].
    pub fn new_html(html: String, plain_text: String) -> Self {
        let content = format!("{html}{HTML_PLAINTEXT_MARKER}{plain_text}");
        Self::new(EntryKind::Html, content)
    }

    /// For Html entries, split content into (html, plain_text).
    pub fn html_parts(&self) -> (&str, &str) {
        match self.content.find(HTML_PLAINTEXT_MARKER) {
            // `find` returns a char boundary and the marker is ASCII, so both
            // slices are always valid — never hardcode the marker's length here.
            Some(idx) => (
                &self.content[..idx],
                &self.content[idx + HTML_PLAINTEXT_MARKER.len()..],
            ),
            None => (&self.content, ""),
        }
    }

    /// Whether this entry is saved (pinned OR has the "Saved" label tag).
    pub fn is_saved(&self) -> bool {
        self.pinned || self.labels.iter().any(|g| g == "Saved")
    }

    /// Whether this entry carries the reserved "Secret" tag.
    pub fn is_secret(&self) -> bool {
        crate::clipboard::secret::is_secret_labels(&self.labels)
    }
}

// History

/// Shared clipboard history.
///
/// Entries are prepended (most-recent first). Nothing caps how many are held.
#[derive(Debug, Default)]
pub struct ClipboardHistory {
    entries: Vec<ClipboardEntry>,
    /// Directory where externalised image files are stored.
    /// Configured once at startup via [`Self::set_images_dir`].
    images_dir: Option<std::path::PathBuf>,
    /// Directory where a synced file entry's blob is extracted, one subdir per
    /// entry (`received-files/{id}/`). Configured once at startup via
    /// [`Self::set_received_files_dir`].
    received_files_dir: Option<std::path::PathBuf>,
    /// Files of entries removed since the last write that landed, as (entry id,
    /// path). Deleted only once the write dropping their rows has committed, so
    /// a refused write never leaves a row naming a file that is gone.
    gone_files: Vec<(String, PathBuf)>,
    /// Where every mutation writes through to. `None` only before startup has
    /// attached it, and in tests of the in-memory behaviour.
    db: Option<Arc<Db>>,
    /// Encryption at rest. Set, every row written is sealed under it and every
    /// sealed row is opened with it; unset, rows are written in plain text.
    cipher: Option<Arc<Cipher>>,
    /// Seals secret rows when encryption at rest is off, so a secret is never
    /// written in plain text. Its own keychain item, apart from the at-rest
    /// key, which turning encryption off deletes.
    secret_cipher: Option<Arc<Cipher>>,
}

const SELECT_ENTRY: &str = "id, kind, content, ts, pinned, name, labels, enc";

/// One `entries` row as the struct, in [`SELECT_ENTRY`] order. `Ok(None)` is a
/// sealed row this launch cannot open - no key, or not this key - which is
/// logged and left in the table for a launch that can.
fn row_to_entry(
    r: &rusqlite::Row<'_>,
    cipher: Option<&Cipher>,
    secret_cipher: Option<&Cipher>,
) -> rusqlite::Result<Option<ClipboardEntry>> {
    let id: String = r.get(0)?;
    let kind: String = r.get(1)?;
    let mut content: String = r.get(2)?;
    let mut name: Option<String> = r.get(5)?;
    let labels: String = r.get(6)?;
    let encrypted: bool = r.get(7)?;
    if encrypted {
        let open_with = |c: &Cipher| -> Result<(String, Option<String>), String> {
            let content = c.open("entries", &id, "content", &content)?;
            // Before schema step 6 the column was `label`, and its name is in the seal.
            let name = name
                .as_deref()
                .map(|l| c.open("entries", &id, "name", l).or_else(|_| c.open("entries", &id, "label", l)))
                .transpose()?;
            Ok((content, name))
        };
        // A secret row is sealed under the secrets key when encryption at
        // rest was off as it was written, so a row the at-rest key will not
        // open gets a second try.
        let opened = match (cipher, secret_cipher) {
            (None, None) => Err("no key loaded".to_string()),
            (Some(c), None) | (None, Some(c)) => open_with(c),
            (Some(c), Some(s)) => open_with(c).or_else(|_| open_with(s)),
        };
        match opened {
            Ok((c, l)) => {
                content = c;
                name = l;
            }
            Err(e) => {
                log::warn!(target: "storage", "entry {id} skipped: {e}");
                return Ok(None);
            }
        }
    }
    Ok(Some(ClipboardEntry {
        id,
        kind: EntryKind::from_label(&kind),
        content,
        timestamp: r.get::<_, i64>(3)? as u64,
        pinned: r.get(4)?,
        name,
        labels: serde_json::from_str(&labels).unwrap_or_default(),
        encrypted,
        content_hash: None,
    }))
}

const UPSERT_ENTRY: &str = "INSERT INTO entries (id, kind, content, ts, pinned, name, labels, enc)
     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
     ON CONFLICT(id) DO UPDATE SET kind = excluded.kind, content = excluded.content,
         ts = excluded.ts, pinned = excluded.pinned, name = excluded.name, labels = excluded.labels,
         enc = excluded.enc";

/// The cipher `e`'s row is sealed with: the at-rest key when set, else the
/// secrets key for a secret, else none.
fn row_cipher<'c>(e: &ClipboardEntry, cipher: Option<&'c Cipher>, secret_cipher: Option<&'c Cipher>) -> Option<&'c Cipher> {
    cipher.or_else(|| if e.is_secret() { secret_cipher } else { None })
}

/// Write `e` as its row, inserting or replacing, sealed when `cipher` is set.
fn upsert_entry(tx: &rusqlite::Transaction<'_>, e: &ClipboardEntry, cipher: Option<&Cipher>) -> rusqlite::Result<()> {
    let seal = |column: &str, text: &str| -> rusqlite::Result<String> {
        match cipher {
            Some(c) => c
                .seal("entries", &e.id, column, text)
                .map_err(|m| rusqlite::Error::ToSqlConversionFailure(m.into())),
            None => Ok(text.to_string()),
        }
    };
    let content = seal("content", &e.content)?;
    let name = e.name.as_deref().map(|l| seal("name", l)).transpose()?;
    tx.execute(
        UPSERT_ENTRY,
        params![
            e.id,
            e.kind.label(),
            content,
            e.timestamp as i64,
            e.pinned,
            name,
            serde_json::to_string(&e.labels).unwrap_or_else(|_| "[]".into()),
            cipher.is_some(),
        ],
    )?;
    Ok(())
}

/// Read and remove a one-time `kv` flag, so a later launch does not redo the work.
pub(crate) fn take_flag(db: &crate::storage::Db, key: &str) -> bool {
    let set = db
        .read("read flag", |c| c.query_row("SELECT count(*) FROM kv WHERE key = ?1", [key], |r| r.get::<_, i64>(0)))
        .is_some_and(|n| n > 0);
    set && db.write("clear flag", |tx| tx.execute("DELETE FROM kv WHERE key = ?1", [key])).is_some()
}

impl ClipboardHistory {
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the directory used to persist clipboard images as files on disk.
    pub fn set_images_dir(&mut self, dir: std::path::PathBuf) {
        self.images_dir = Some(dir);
    }

    /// Set the directory holding extracted synced-file entries (one subdir per
    /// entry id), so a save can delete the subdir of a removed entry.
    pub fn set_received_files_dir(&mut self, dir: std::path::PathBuf) {
        self.received_files_dir = Some(dir);
    }

    // ── Persistence ─────────────────────────────────────────────────
    //
    // Memory is the model; the `entries` table follows it. Each mutation below
    // updates the Vec and then writes exactly the rows it touched, so the two
    // never differ by more than the statement in flight. A write that fails is
    // reported by the health layer and memory keeps the change, same as a
    // refused file write did; the next write that lands carries it only if it
    // touches that row again, which is the one cost of row-level writes.

    /// Attach the database every mutation from now on writes through to.
    pub fn attach_db(&mut self, db: Arc<Db>) {
        self.db = Some(db);
    }

    /// Set, or clear, the cipher rows are written with from now on. Rows
    /// already on disk stay as they are until written again; `persist_all`
    /// rewrites them all.
    pub fn set_cipher(&mut self, cipher: Option<Arc<Cipher>>) {
        self.cipher = cipher;
    }

    /// Set the key secret rows are sealed with while encryption at rest is off.
    pub fn set_secret_cipher(&mut self, cipher: Option<Arc<Cipher>>) {
        self.secret_cipher = cipher;
    }

    /// Whether rows written now are sealed.
    pub fn cipher_active(&self) -> bool {
        self.cipher.is_some()
    }

    /// Replace memory with the `entries` table, newest first. `false` when the
    /// read failed or no database is attached; memory is then left alone.
    /// A sealed row the cipher will not open is skipped, not dropped.
    pub fn load_from_db(&mut self) -> bool {
        let Some(db) = self.db.clone() else {
            return false;
        };
        let cipher = self.cipher.clone();
        let secret_cipher = self.secret_cipher.clone();
        let Some(rows) = db.read("load entries", |c| {
            let mut st = c.prepare(&format!(
                // rowid breaks a same-millisecond tie the way memory ordered
                // them: the later insert first.
                "SELECT {SELECT_ENTRY} FROM entries ORDER BY ts DESC, rowid DESC"
            ))?;
            let rows = st.query_map([], |r| row_to_entry(r, cipher.as_deref(), secret_cipher.as_deref()))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        }) else {
            return false;
        };
        let total = rows.len();
        let rows: Vec<ClipboardEntry> = rows.into_iter().flatten().collect();
        if rows.len() < total {
            log::warn!(target: "storage", "{} entries skipped: sealed and not opened by this launch's key", total - rows.len());
        }
        advance_id_past(&rows);
        let complete = rows.len() == total;
        self.entries = rows;
        self.externalize_images();
        // Sealed again under the new column name, once every row could be opened.
        if complete && take_flag(&db, crate::storage::renames::REWRITE_ENTRIES) {
            self.persist_all();
        }
        true
    }

    /// Write every entry held, in one transaction. For the one-time import of
    /// a file-based history, and for turning encryption at rest on or off;
    /// idempotent, since rows are keyed by id.
    pub fn persist_all(&mut self) -> bool {
        let ids: Vec<String> = self.entries.iter().map(|e| e.id.clone()).collect();
        self.write_rows(&ids)
    }

    /// Write the rows of the entries with these ids. Ids not in memory are skipped.
    fn write_rows(&mut self, ids: &[String]) -> bool {
        let Some(db) = self.db.clone() else {
            return false;
        };
        let cipher = self.cipher.clone();
        let secret_cipher = self.secret_cipher.clone();
        let landed = db
            .write("write entries", |tx| {
                // Oldest first, so a batch's rowids order it the way memory does.
                for e in self.entries.iter().rev().filter(|e| ids.contains(&e.id)) {
                    upsert_entry(tx, e, row_cipher(e, cipher.as_deref(), secret_cipher.as_deref()))?;
                }
                Ok(())
            })
            .is_some();
        if landed {
            for e in self.entries.iter_mut().filter(|e| ids.contains(&e.id)) {
                e.encrypted = row_cipher(e, cipher.as_deref(), secret_cipher.as_deref()).is_some();
            }
            self.reap_gone_files();
        }
        landed
    }

    /// Write one entry's pin flag and labels, the columns the metadata
    /// mutations change. Avoids copying a large content column to flip a flag.
    fn write_meta(&mut self, id: &str) -> bool {
        let Some(db) = self.db.clone() else {
            return false;
        };
        let Some(e) = self.find(id) else {
            return false;
        };
        // Tagging or untagging a secret changes whether its row is sealed,
        // which the metadata columns alone cannot say.
        let sealed = row_cipher(e, self.cipher.as_deref(), self.secret_cipher.as_deref()).is_some();
        if sealed != e.encrypted {
            let id = id.to_string();
            return self.write_rows(&[id]);
        }
        let labels = serde_json::to_string(&e.labels).unwrap_or_else(|_| "[]".into());
        let pinned = e.pinned;
        let landed = db
            .write("write entry metadata", |tx| {
                tx.execute(
                    "UPDATE entries SET pinned = ?1, labels = ?2 WHERE id = ?3",
                    params![pinned, labels, id],
                )
                .map(|_| ())
            })
            .is_some();
        if landed {
            self.reap_gone_files();
        }
        landed
    }

    /// Delete the rows for these ids. Their files, if any, are queued by the
    /// caller through [`Self::note_gone`] and go once this write has landed.
    fn delete_rows(&mut self, ids: &[String]) -> bool {
        if ids.is_empty() {
            return true;
        }
        let Some(db) = self.db.clone() else {
            return false;
        };
        let landed = db
            .write("delete entries", |tx| {
                let mut st = tx.prepare("DELETE FROM entries WHERE id = ?1")?;
                for id in ids {
                    st.execute([id])?;
                }
                Ok(())
            })
            .is_some();
        if landed {
            self.reap_gone_files();
        }
        landed
    }

    /// Delete the files of removed entries, now that the write dropping their
    /// rows has committed. Never for an id that is live again (removed, then
    /// restored by a merge).
    fn reap_gone_files(&mut self) {
        if self.gone_files.is_empty() {
            return;
        }
        let live: HashSet<&str> = self.entries.iter().map(|e| e.id.as_str()).collect();
        for (id, file) in std::mem::take(&mut self.gone_files) {
            if live.contains(id.as_str()) {
                continue;
            }
            let _ = if file.is_dir() {
                fs::remove_dir_all(&file)
            } else {
                crate::clipboard::thumbs::remove_for(&file);
                fs::remove_file(&file)
            };
        }
    }

    // ── Mutations ───────────────────────────────────────────────────

    /// Prepend an entry. Returns a clone of the newly inserted entry.
    pub fn push(&mut self, mut entry: ClipboardEntry) -> ClipboardEntry {
        // For image entries still carrying an inline data-URL, persist the
        // raw bytes to disk and replace the content with the file path.
        // This keeps the in-memory footprint small and paste fast.
        if entry.kind == EntryKind::Image && entry.content.starts_with("data:") {
            if let Some(ref dir) = self.images_dir {
                if let Some(path) = save_image_to_disk(&entry, dir) {
                    entry.content = path;
                }
            }
        }
        self.entries.insert(0, entry);
        let id = self.entries[0].id.clone();
        self.write_rows(std::slice::from_ref(&id));
        // After the write, so the copy handed back says whether it was sealed.
        self.entries[0].clone()
    }

    /// Take a capture into history.
    ///
    /// Content that already tops the history is left alone. Content held
    /// further down is, with `move_repeats`, moved to the top: the existing
    /// entry takes the capture's timestamp and keeps everything else (its id,
    /// pin, labels, name, and for an image the file already on disk), so a
    /// repeat copy does not add a second card. Otherwise the capture is
    /// prepended as a new entry, tagged Secret when it is a key the app knows.
    ///
    /// Images match on `content_hash`, which is only known for entries
    /// captured in this session, so an image copied again after a restart is
    /// added as new.
    pub fn capture(
        &mut self,
        mut entry: ClipboardEntry,
        move_repeats: bool,
    ) -> (ClipboardEntry, Captured) {
        if let Some(existing) = self.entries.first() {
            if content_matches(existing, &entry) {
                return (existing.clone(), Captured::Unchanged);
            }
        }
        if move_repeats {
            if let Some(pos) = self.entries.iter().position(|e| content_matches(e, &entry)) {
                let mut existing = self.entries.remove(pos);
                existing.timestamp = entry.timestamp;
                // A repeat copy that came in marked private makes the entry a
                // secret; the reverse is the user's call, never a copy's.
                if entry.is_secret() && !existing.is_secret() {
                    existing.labels.push(crate::clipboard::secret::SECRET_LABEL.to_string());
                }
                if existing.content_hash.is_none() {
                    existing.content_hash = entry.content_hash;
                }
                self.entries.insert(0, existing);
                let id = self.entries[0].id.clone();
                self.write_rows(std::slice::from_ref(&id));
                return (self.entries[0].clone(), Captured::Moved);
            }
        }
        // A known key is kept as a secret, unless the history already holds the
        // same text in view: the user may have said it is not one.
        if !entry.is_secret()
            && crate::clipboard::secret::is_known_key(&entry)
            && !self.entries.iter().any(|e| !e.is_secret() && content_matches(e, &entry))
        {
            entry.labels.push(crate::clipboard::secret::SECRET_LABEL.to_string());
        }
        (self.push(entry), Captured::Added)
    }

    /// Insert or replace a synced entry by id.  Used by the cloud-sync merge:
    /// entries arrive already materialised, so this bypasses image
    /// externalisation.  Call [`Self::sort_recent`]
    /// once after a merge batch to restore ordering.
    ///
    /// `false` when the entry was refused for its size. A device on a build
    /// without the capture cap can push an entry of any size, and taking it
    /// would put this device back in exactly the state the cap exists to
    /// prevent. Image content is a path to a file on disk, so it is exempt.
    pub fn upsert_synced(&mut self, entry: ClipboardEntry) -> bool {
        if !fits(&entry) {
            log::warn!(target: "history", "merge: {} is {} bytes, past the {} byte cap (skipped)",
                entry.id,
                entry.content.len(),
                MAX_TEXT_BYTES
            );
            return false;
        }
        let id = entry.id.clone();
        if let Some(pos) = self.entries.iter().position(|e| e.id == entry.id) {
            self.entries[pos] = entry;
        } else {
            self.entries.push(entry);
        }
        self.write_rows(std::slice::from_ref(&id));
        true
    }

    /// Drop every entry past [`MAX_TEXT_BYTES`], returning the sizes removed.
    ///
    /// For a history file written before the cap existed. Such an entry cannot
    /// be shown, searched or pushed without the memory blowup the cap was added
    /// to stop, so keeping it only reproduces the fault on every launch. Image
    /// entries are exempt: their content is a path, and a legacy inline one has
    /// already been externalised by the time this runs.
    pub fn drop_oversized(&mut self) -> Vec<usize> {
        let mut dropped = Vec::new();
        let mut ids = Vec::new();
        self.entries.retain(|e| {
            if fits(e) {
                return true;
            }
            dropped.push(e.content.len());
            ids.push(e.id.clone());
            false
        });
        self.delete_rows(&ids);
        dropped
    }

    /// Re-sort most-recent first by timestamp.
    pub fn sort_recent(&mut self) {
        self.entries.sort_by(|a, b| b.timestamp.cmp(&a.timestamp));
    }

    /// Return the full history slice (most-recent first).
    pub fn all(&self) -> &[ClipboardEntry] {
        &self.entries
    }

    /// Return the top `n` entries (most-recent first).
    pub fn top(&self, n: usize) -> Vec<ClipboardEntry> {
        self.entries.iter().take(n).cloned().collect()
    }

    /// Whether `entry` is the same content as the newest entry already held.
    ///
    /// The capture dedupe's question, answered without copying anything: the
    /// obvious `top(1)` spelling clones the newest entry on every clipboard
    /// change just to compare it and drop it again.
    pub fn top_matches(&self, entry: &ClipboardEntry) -> bool {
        self.entries
            .first()
            .is_some_and(|top| content_matches(top, entry))
    }

    /// Remove the entry with the given `id`. Returns `true` if found.
    /// Pinned entries can also be removed.
    pub fn remove(&mut self, id: &str) -> bool {
        if let Some(pos) = self.entries.iter().position(|e| e.id == id) {
            let e = self.entries.remove(pos);
            self.note_gone(&e);
            self.delete_rows(std::slice::from_ref(&e.id));
            true
        } else {
            false
        }
    }

    /// Clear all non-saved entries. Pinned and saved entries are retained.
    /// Returns the (id, timestamp) of each entry dropped, so exactly those are
    /// tombstoned.
    pub fn clear(&mut self) -> Vec<(String, u64)> {
        let (kept, dropped): (Vec<_>, Vec<_>) = std::mem::take(&mut self.entries)
            .into_iter()
            .partition(ClipboardEntry::is_saved);
        self.entries = kept;
        let out: Vec<(String, u64)> = dropped
            .into_iter()
            .map(|e| {
                self.note_gone(&e);
                (e.id, e.timestamp)
            })
            .collect();
        let ids: Vec<String> = out.iter().map(|(id, _)| id.clone()).collect();
        self.delete_rows(&ids);
        out
    }

    /// Drop every entry a save with this `also_keep` would not write, queueing
    /// its file for that save to delete. For the last save before the process
    /// ends only: nothing outlives it to show those entries, and nothing else
    /// would ever delete their files.
    ///
    /// An entry whose file something still points at stays, file and all: one
    /// of `clipboard_refs` (what the system clipboard holds right now, so a
    /// paste after the quit still works), or a path a kept entry names.
    pub fn drop_unkept(&mut self, also_keep: impl Fn(&str) -> bool, clipboard_refs: &[PathBuf]) {
        let keep = |e: &ClipboardEntry| e.is_saved() || also_keep(&e.id);
        let mut refs: Vec<PathBuf> = clipboard_refs.to_vec();
        refs.extend(self.entries.iter().filter(|e| keep(e)).flat_map(entry_paths));
        // An entry whose file the clipboard or a kept entry still points at
        // stays too: dropping it would leave a file nothing names.
        let (kept, dropped): (Vec<_>, Vec<_>) = std::mem::take(&mut self.entries)
            .into_iter()
            .partition(|e| keep(e) || self.owned_file(e).is_some_and(|f| path_in_use(&f, &refs)));
        self.entries = kept;
        for e in &dropped {
            self.note_gone(e);
        }
        let ids: Vec<String> = dropped.into_iter().map(|e| e.id).collect();
        self.delete_rows(&ids);
    }

    /// Queue the file a removed entry owns for the next save to delete.
    fn note_gone(&mut self, e: &ClipboardEntry) {
        if let Some(file) = self.owned_file(e) {
            self.gone_files.push((e.id.clone(), file));
        }
    }

    /// The file an entry owns under app data, if any. Only a single path
    /// component is joined onto its directory, so nothing outside `images/` or
    /// `received-files/` can be named.
    fn owned_file(&self, e: &ClipboardEntry) -> Option<PathBuf> {
        match e.kind {
            EntryKind::Image if !e.content.starts_with("data:") => self
                .images_dir
                .as_ref()
                .zip(Path::new(&e.content).file_name())
                .map(|(dir, name)| dir.join(name)),
            EntryKind::File => self
                .received_files_dir
                .as_ref()
                .zip(Path::new(&e.id).file_name())
                .map(|(dir, name)| dir.join(name)),
            EntryKind::Image | EntryKind::Text | EntryKind::Html => None,
        }
    }

    /// Look up an entry by `id`.
    pub fn find(&self, id: &str) -> Option<&ClipboardEntry> {
        self.entries.iter().find(|e| e.id == id)
    }

    /// Look up a mutable entry by `id`.
    pub fn find_mut(&mut self, id: &str) -> Option<&mut ClipboardEntry> {
        self.entries.iter_mut().find(|e| e.id == id)
    }

    /// Pin an entry by ID.
    /// Returns `true` if found and pinned.
    pub fn pin(&mut self, id: &str) -> bool {
        let found = self.find_mut(id).map(|e| e.pinned = true).is_some();
        if found {
            self.write_meta(id);
        }
        found
    }

    pub fn unpin(&mut self, id: &str) -> bool {
        let found = self.find_mut(id).map(|e| e.pinned = false).is_some();
        if found {
            self.write_meta(id);
        }
        found
    }

    /// Get all pinned entries (for paste popup).
    pub fn pinned_entries(&self) -> Vec<ClipboardEntry> {
        self.entries.iter().filter(|e| e.pinned).cloned().collect()
    }

    /// Replace the labels list for an entry. Returns `true` if found.
    pub fn set_labels(&mut self, id: &str, labels: Vec<String>) -> bool {
        let found = self.find_mut(id).map(|e| e.labels = labels).is_some();
        if found {
            self.write_meta(id);
        }
        found
    }

    /// Name an entry, or clear its name with `None`. The name is part of the
    /// row (sealed with a secret's text), so the whole row is rewritten.
    pub fn set_name(&mut self, id: &str, name: Option<String>) -> bool {
        let found = self.find_mut(id).map(|e| e.name = name).is_some();
        if found {
            self.write_rows(&[id.to_string()]);
        }
        found
    }

    /// Add a single label to an entry (no duplicates). Returns `true` if found.
    pub fn add_label(&mut self, id: &str, label: &str) -> bool {
        let Some(e) = self.find_mut(id) else {
            return false;
        };
        if !e.labels.iter().any(|g| g == label) {
            e.labels.push(label.to_string());
            self.write_meta(id);
        }
        true
    }

    /// Remove a single label from an entry. Returns `true` if found.
    pub fn remove_label(&mut self, id: &str, label: &str) -> bool {
        let Some(e) = self.find_mut(id) else {
            return false;
        };
        let before = e.labels.len();
        e.labels.retain(|g| g != label);
        if e.labels.len() != before {
            self.write_meta(id);
        }
        true
    }

    /// Remove a label name from all entries that have it.
    pub fn purge_label(&mut self, label: &str) {
        let mut changed = Vec::new();
        for e in &mut self.entries {
            let before = e.labels.len();
            e.labels.retain(|g| g != label);
            if e.labels.len() != before {
                changed.push(e.id.clone());
            }
        }
        self.write_metas(&changed);
    }

    /// Rename a label across all entries that have it.
    pub fn rename_label(&mut self, old_name: &str, new_name: &str) {
        let mut changed = Vec::new();
        for e in &mut self.entries {
            let mut hit = false;
            for g in &mut e.labels {
                if g == old_name {
                    *g = new_name.to_string();
                    hit = true;
                }
            }
            if hit {
                changed.push(e.id.clone());
            }
        }
        self.write_metas(&changed);
    }

    /// [`Self::write_meta`] for several entries, in one transaction.
    fn write_metas(&mut self, ids: &[String]) {
        if ids.is_empty() {
            return;
        }
        let Some(db) = self.db.clone() else {
            return;
        };
        let rows: Vec<(String, bool, String)> = self
            .entries
            .iter()
            .filter(|e| ids.contains(&e.id))
            .map(|e| {
                (
                    e.id.clone(),
                    e.pinned,
                    serde_json::to_string(&e.labels).unwrap_or_else(|_| "[]".into()),
                )
            })
            .collect();
        let landed = db
            .write("write entry metadata", |tx| {
                let mut st = tx.prepare("UPDATE entries SET pinned = ?1, labels = ?2 WHERE id = ?3")?;
                for (id, pinned, labels) in &rows {
                    st.execute(params![pinned, labels, id])?;
                }
                Ok(())
            })
            .is_some();
        if landed {
            self.reap_gone_files();
        }
    }

    /// Fold in a copy an older build set aside beside `history.bin`, for the
    /// import. By id, adding only what is missing: the main file wins any
    /// overlap. `None` means the bytes did not parse.
    pub fn merge_leftover(&mut self, bytes: &[u8]) -> Option<usize> {
        let Ok(entries) = rmp_serde::from_slice::<Vec<ClipboardEntry>>(bytes) else {
            // Adopting garbage would be its own data loss.
            return None;
        };
        advance_id_past(&entries);
        let mut added = 0;
        for entry in entries.into_iter().rev() {
            if self.find(&entry.id).is_none() {
                self.entries.insert(0, entry);
                added += 1;
            }
        }
        if added > 0 {
            self.externalize_images();
        }
        Some(added)
    }

    /// Read the files the pre-SQLite build wrote, once, for the import.
    ///
    /// `legacy_saved` is pinned_entries.bin, which only an install from before
    /// that file was folded into history.bin still has; `legacy_keep` is what
    /// that build did with history.bin. With Keep history off it never read
    /// history.bin, so that copy is stale and is left alone, unless a
    /// `.pre-upgrade` or `.folded` marker says a later build already folded
    /// the two. The saved copy wins an overlap by id.
    pub fn load_legacy(&mut self, history: &Path, legacy_saved: &Path, legacy_keep: bool) {
        let legacy = legacy_saved.exists();
        let pre_upgrade = history.with_extension("bin.pre-upgrade");
        let folded = legacy_saved.with_extension("bin.folded");
        let stale = legacy && !legacy_keep && !pre_upgrade.exists() && !folded.exists();
        let mut entries: Vec<ClipboardEntry> = if stale {
            Vec::new()
        } else {
            crate::storage::import::read_legacy(history)
        };
        if legacy && !folded.exists() {
            let saved: Vec<ClipboardEntry> = crate::storage::import::read_legacy(legacy_saved);
            let ids: HashSet<&str> = saved.iter().map(|e| e.id.as_str()).collect();
            entries.retain(|e| !ids.contains(e.id.as_str()));
            entries.splice(0..0, saved);
        }
        advance_id_past(&entries);
        self.entries = entries;
        self.externalize_images();
    }

    /// Migrate any in-memory data-URL images to on-disk files, and point paths of
    /// images and received files outside the data folder in use back into it.
    /// Called after loading entries from a previous session so that old
    /// inline images are externalised to the images directory.
    ///
    /// Rows name the folder their files were saved in, and that changes when the
    /// user moves the data folder ([`crate::folders`]), as it did with the
    /// bundle-identifier rename. Only a path whose file is present in the folder
    /// in use, under the same name, is rewritten.
    fn externalize_images(&mut self) {
        let Some(ref dir) = self.images_dir else {
            return;
        };
        let received = self.received_files_dir.clone();
        let mut changed = Vec::new();
        for entry in &mut self.entries {
            if let (EntryKind::File, Some(root)) = (&entry.kind, &received) {
                if let Some(content) = rebase_received(entry, root) {
                    entry.content = content;
                    changed.push(entry.id.clone());
                }
            }
            if entry.kind != EntryKind::Image {
                continue;
            }
            if entry.content.starts_with("data:") {
                if let Some(path) = save_image_to_disk(entry, dir) {
                    entry.content = path;
                    changed.push(entry.id.clone());
                }
                continue;
            }
            let path = Path::new(&entry.content);
            if path.parent() == Some(dir.as_path()) {
                continue;
            }
            if let Some(here) = path.file_name().map(|n| dir.join(n)).filter(|p| p.is_file()) {
                entry.content = here.to_string_lossy().into_owned();
                changed.push(entry.id.clone());
            }
        }
        if !changed.is_empty() {
            self.write_rows(&changed);
        }
    }
}

/// A file entry's paths with those in another data folder's `received-files/{id}/`
/// moved to `root/{id}/`, or `None` when nothing changes.
fn rebase_received(e: &ClipboardEntry, root: &Path) -> Option<String> {
    let own = root.join(&e.id);
    let dir = root.file_name()?;
    let mut moved = false;
    let paths: Vec<String> = crate::clipboard::files::content_to_files(&e.content)
        .into_iter()
        .map(|p| {
            let path = Path::new(&p);
            let here = path
                .ancestors()
                .find(|a| a.ends_with(Path::new(dir).join(&e.id)))
                .filter(|a| *a != own)
                .and_then(|a| path.strip_prefix(a).ok())
                .map(|rest| own.join(rest))
                .filter(|h| h.exists());
            match here {
                Some(h) => {
                    moved = true;
                    h.to_string_lossy().into_owned()
                }
                None => p,
            }
        })
        .collect();
    moved.then(|| crate::clipboard::files::files_to_content(&paths))
}

/// The paths on disk an entry points at: an image's file, a file entry's
/// files and folders.
fn entry_paths(e: &ClipboardEntry) -> Vec<PathBuf> {
    match e.kind {
        EntryKind::Image if !e.content.starts_with("data:") => vec![PathBuf::from(&e.content)],
        EntryKind::File => e
            .content
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(PathBuf::from)
            .collect(),
        EntryKind::Image | EntryKind::Text | EntryKind::Html => Vec::new(),
    }
}

/// Whether `file` (a file, or a folder and everything under it) is one of
/// `refs` or holds one. Case-insensitive on Windows, where the file system is.
pub(crate) fn path_in_use(file: &Path, refs: &[PathBuf]) -> bool {
    let fold = |p: &Path| -> PathBuf {
        if cfg!(windows) {
            PathBuf::from(p.to_string_lossy().to_lowercase())
        } else {
            p.to_path_buf()
        }
    };
    let file = fold(file);
    refs.iter().map(|r| fold(r)).any(|r| r.starts_with(&file))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `html_parts` used to skip a hardcoded 18 bytes past a 17-byte marker, so
    /// re-copying an Html entry panicked out of `write_entry_to_clipboard`:
    /// out of bounds when the plain-text fallback was empty (apps that offer
    /// CF_HTML without CF_UNICODETEXT), off a char boundary when it started with
    /// a multi-byte character, and silently eating the first byte otherwise.
    #[test]
    fn html_parts_round_trips_every_plain_text_fallback() {
        for plain in [
            "hello",  // ASCII: used to lose the 'h'
            "",       // empty: used to slice out of bounds
            "— dash", // leading multi-byte: used to hit a char boundary
            "日本語",
            "🎉 emoji",
            "has\n---PLAINTEXT---\nthe marker inside it",
        ] {
            let entry = ClipboardEntry::new_html("<b>hi</b>".into(), plain.to_string());
            let (html, recovered) = entry.html_parts();
            assert_eq!(html, "<b>hi</b>", "html half changed for {plain:?}");
            assert_eq!(recovered, plain, "plain half changed for {plain:?}");
        }
    }

    /// Scratch directory unique to one test run.
    fn scratch() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rovertools-hist-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn text_with_id(id: &str) -> ClipboardEntry {
        let mut e = ClipboardEntry::new_text(format!("text {id}"));
        e.id = id.to_string();
        e
    }

    fn pinned(id: &str) -> ClipboardEntry {
        let mut e = text_with_id(id);
        e.pinned = true;
        e
    }

    fn ids(hist: &ClipboardHistory) -> Vec<String> {
        hist.all().iter().map(|e| e.id.clone()).collect()
    }

    /// Write `entries` as a history file, the way an older build did.
    fn write_file(path: &Path, entries: &[ClipboardEntry]) {
        fs::write(path, rmp_serde::to_vec(entries).unwrap()).unwrap();
    }

    /// A fresh history holding what the database reads back as.
    fn reload(db: &Arc<Db>) -> ClipboardHistory {
        let mut hist = with_db(db);
        hist.load_from_db();
        hist
    }

    /// Make every later write on `db` fail, the way a full or refusing disk
    /// would. Returns a guard: the failures land in the process-wide write
    /// notice, which is cleared again when the guard drops.
    fn break_writes(db: &Db) -> impl Drop {
        struct Clear {
            _one_at_a_time: parking_lot::MutexGuard<'static, ()>,
        }
        impl Drop for Clear {
            fn drop(&mut self) {
                crate::health::note_store_write_ok();
            }
        }
        let hold = Clear { _one_at_a_time: crate::health::WRITE_NOTICE_TEST_LOCK.lock() };
        db.read("break", |c| c.execute_batch("DROP TABLE entries"));
        hold
    }

    /// History was capped at 100 unsaved entries, so older captures fell off the
    /// end without the user doing anything.
    #[test]
    fn history_has_no_entry_cap() {
        let mut hist = ClipboardHistory::new();
        for i in 0..150 {
            hist.push(ClipboardEntry::new_text(format!("entry {i}")));
        }
        assert_eq!(hist.all().len(), 150);
    }

    /// Clear all tombstones exactly what it drops, so the list must come from
    /// the same pass that drops them.
    #[test]
    fn clear_returns_what_it_dropped_and_keeps_saved() {
        let mut hist = ClipboardHistory::new();
        let mut saved = text_with_id("saved");
        saved.labels.push("Saved".into());
        let plain = text_with_id("plain");
        let plain_ts = plain.timestamp;
        hist.entries = vec![pinned("pin"), plain, saved];

        let dropped = hist.clear();

        assert_eq!(dropped, vec![("plain".to_string(), plain_ts)]);
        assert_eq!(ids(&hist), ["pin", "saved"]);
    }

    /// A removed entry's file goes with it, and only its file: the directory is
    /// never swept, so a file no entry ever named stays.
    #[test]
    fn a_remove_deletes_files_only_for_removed_entries() {
        let db = Db::open_in_memory();
        let dir = scratch();
        let recv = dir.join("received-files");
        let images = dir.join("images");
        for sub in ["live-id", "gone-id", "stray-id"] {
            fs::create_dir_all(recv.join(sub)).unwrap();
            fs::write(recv.join(sub).join("f.txt"), b"x").unwrap();
        }
        fs::create_dir_all(&images).unwrap();
        let image_file = images.join("img-id.png");
        fs::write(&image_file, b"png").unwrap();

        let mut hist = with_db(&db);
        hist.set_received_files_dir(recv.clone());
        hist.set_images_dir(images.clone());
        for id in ["live-id", "gone-id"] {
            let mut e = ClipboardEntry::new_file(format!("{}/f.txt", recv.join(id).display()));
            e.id = id.to_string();
            hist.push(e);
        }
        let mut img = ClipboardEntry::new_image(image_file.to_string_lossy().to_string());
        img.id = "img-id".to_string();
        hist.push(img);

        assert!(hist.remove("gone-id"));
        assert!(hist.remove("img-id"));

        assert!(!recv.join("gone-id").exists(), "removed entry's dir kept");
        assert!(!image_file.exists(), "removed image's file kept");
        assert!(recv.join("live-id").exists(), "live entry's dir removed");
        assert!(recv.join("stray-id").exists(), "unnamed dir swept");
        assert_eq!(ids(&reload(&db)), ["live-id"]);
        let _ = fs::remove_dir_all(&dir);
    }

    /// Images captured before the bundle-identifier rename named the old
    /// app-data folder, which the webview may not load from, so their cards
    /// rendered broken. A load points them at the copy in the images directory
    /// and leaves a path with no such copy alone.
    #[test]
    fn a_load_rebases_image_paths_into_the_images_dir() {
        let db = Db::open_in_memory();
        let dir = scratch();
        let (old, images) = (dir.join("old-identifier").join("images"), dir.join("images"));
        fs::create_dir_all(&old).unwrap();
        fs::create_dir_all(&images).unwrap();
        for name in ["moved.png", "current.png"] {
            fs::write(images.join(name), b"png").unwrap();
        }
        fs::write(old.join("moved.png"), b"png").unwrap();
        fs::write(old.join("only-old.png"), b"png").unwrap();

        let mut hist = with_db(&db);
        for (id, path) in [
            ("moved", old.join("moved.png")),
            ("only-old", old.join("only-old.png")),
            ("current", images.join("current.png")),
        ] {
            let mut e = ClipboardEntry::new_image(path.to_string_lossy().into_owned());
            e.id = id.to_string();
            hist.push(e);
        }

        let mut again = with_db(&db);
        again.set_images_dir(images.clone());
        assert!(again.load_from_db());
        let content = |id: &str| PathBuf::from(&again.find(id).unwrap().content);
        assert_eq!(content("moved"), images.join("moved.png"));
        assert_eq!(content("only-old"), old.join("only-old.png"));
        assert_eq!(content("current"), images.join("current.png"));
        // The rewrite reached the row, not just memory.
        assert_eq!(PathBuf::from(&reload(&db).find("moved").unwrap().content), images.join("moved.png"));
        let _ = fs::remove_dir_all(&dir);
    }

    /// The same for received files, folders and all. A file of the user's own, and
    /// one that is not in the new folder, keep their paths.
    #[test]
    fn a_load_rebases_received_files() {
        let db = Db::open_in_memory();
        let dir = scratch();
        let (old, recv) = (dir.join("old").join("received-files"), dir.join("new").join("received-files"));
        fs::create_dir_all(recv.join("x").join("inner")).unwrap();
        fs::write(recv.join("x").join("inner").join("a.txt"), b"a").unwrap();
        let own = dir.join("mine").join("b.txt");
        let list = |paths: &[PathBuf]| {
            paths.iter().map(|p| p.to_string_lossy().into_owned()).collect::<Vec<_>>().join("\n")
        };
        let mut hist = with_db(&db);
        let mut e = ClipboardEntry::new_file(list(&[
            old.join("x").join("inner").join("a.txt"),
            own.clone(),
            old.join("x").join("gone.txt"),
        ]));
        e.id = "x".to_string();
        hist.push(e);

        let mut again = with_db(&db);
        again.set_images_dir(dir.join("new").join("images"));
        again.set_received_files_dir(recv.clone());
        assert!(again.load_from_db());
        let want = list(&[recv.join("x").join("inner").join("a.txt"), own, old.join("x").join("gone.txt")]);
        assert_eq!(again.find("x").unwrap().content, want);
        assert_eq!(reload(&db).find("x").unwrap().content, want);
        let _ = fs::remove_dir_all(&dir);
    }

    /// A write that fails leaves the row naming the entry, so its file must
    /// stay until a write that drops the row has landed.
    #[test]
    fn a_failed_write_keeps_the_file_delete_pending() {
        let db = Db::open_in_memory();
        let dir = scratch();
        let recv = dir.join("received-files");
        fs::create_dir_all(recv.join("x")).unwrap();
        let mut hist = with_db(&db);
        hist.set_received_files_dir(recv.clone());
        let mut e = ClipboardEntry::new_file("f.txt".into());
        e.id = "x".to_string();
        hist.push(e);

        let _broken = break_writes(&db);
        assert!(hist.remove("x"));
        assert!(recv.join("x").exists(), "file deleted before a write landed");
        let _ = fs::remove_dir_all(&dir);
    }

    /// With Keep history off, the exit prune drops entries nothing keeps, and
    /// nothing else would ever delete their files. They go with that write,
    /// and only theirs.
    #[test]
    fn the_exit_prune_deletes_the_files_of_entries_it_drops() {
        let db = Db::open_in_memory();
        let dir = scratch();
        let (images, recv) = (dir.join("images"), dir.join("received-files"));
        fs::create_dir_all(&images).unwrap();
        let image = |id: &str| {
            let file = images.join(format!("{id}.png"));
            fs::write(&file, b"png").unwrap();
            let mut e = ClipboardEntry::new_image(file.to_string_lossy().to_string());
            e.id = id.to_string();
            e
        };
        let file = |id: &str| {
            fs::create_dir_all(recv.join(id)).unwrap();
            let mut e = ClipboardEntry::new_file(format!("{}/f.txt", recv.join(id).display()));
            e.id = id.to_string();
            e
        };
        let mut pinned_image = image("pinned");
        pinned_image.pinned = true;
        let mut saved_file = file("saved");
        saved_file.labels.push("Saved".into());
        let mut hist = with_db(&db);
        hist.set_images_dir(images.clone());
        hist.set_received_files_dir(recv.clone());
        for e in [image("local-img"), file("local-file"), image("cloud"), pinned_image, saved_file] {
            hist.push(e);
        }

        hist.drop_unkept(|id| id == "cloud", &[]);

        assert!(!images.join("local-img.png").exists(), "dropped image kept");
        assert!(!recv.join("local-file").exists(), "dropped entry's folder kept");
        for kept in [images.join("cloud.png"), images.join("pinned.png"), recv.join("saved")] {
            assert!(kept.exists(), "kept entry lost {}", kept.display());
        }
        let mut left = ids(&reload(&db));
        left.sort();
        assert_eq!(left, ["cloud", "pinned", "saved"]);
        let _ = fs::remove_dir_all(&dir);
    }

    /// A dropped entry whose file the system clipboard still names keeps the
    /// file: the user copied it and may paste it after the app has gone.
    #[test]
    fn an_entry_whose_file_is_on_the_clipboard_is_kept() {
        let db = Db::open_in_memory();
        let dir = scratch();
        let (images, recv) = (dir.join("images"), dir.join("received-files"));
        fs::create_dir_all(&images).unwrap();
        fs::create_dir_all(recv.join("got")).unwrap();
        fs::write(recv.join("got").join("a.txt"), b"a").unwrap();
        let png = images.join("img.png");
        fs::write(&png, b"png").unwrap();
        let mut hist = with_db(&db);
        hist.set_images_dir(images.clone());
        hist.set_received_files_dir(recv.clone());
        let mut file = ClipboardEntry::new_file(recv.join("got").join("a.txt").display().to_string());
        file.id = "got".to_string();
        let mut image = ClipboardEntry::new_image(png.to_string_lossy().to_string());
        image.id = "img".to_string();
        hist.push(file);
        hist.push(image);

        let on_clipboard = vec![recv.join("got").join("a.txt")];
        hist.drop_unkept(|_| false, &on_clipboard);

        assert!(recv.join("got").join("a.txt").exists(), "a file on the clipboard was deleted");
        assert!(hist.find("got").is_some(), "the entry naming it was dropped");
        assert!(!png.exists() && hist.find("img").is_none(), "an unreferenced entry was kept");
        assert_eq!(ids(&reload(&db)), ["got"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn path_in_use_matches_the_folder_and_what_is_under_it() {
        let root = PathBuf::from("root").join("id");
        assert!(path_in_use(&root, &[root.join("a.txt")]));
        assert!(path_in_use(&root, std::slice::from_ref(&root)));
        assert!(!path_in_use(&root, &[PathBuf::from("root").join("id2")]));
        assert!(!path_in_use(&root, &[]));
    }

    /// A failed exit prune leaves the rows as they were, still naming the
    /// dropped entries, so their files stay.
    #[test]
    fn a_failed_exit_prune_deletes_nothing() {
        let db = Db::open_in_memory();
        let dir = scratch();
        let recv = dir.join("received-files");
        fs::create_dir_all(recv.join("x")).unwrap();
        let mut hist = with_db(&db);
        hist.set_received_files_dir(recv.clone());
        let mut e = ClipboardEntry::new_file("f.txt".into());
        e.id = "x".to_string();
        hist.push(e);

        let _broken = break_writes(&db);
        hist.drop_unkept(|_| false, &[]);

        assert!(recv.join("x").exists(), "file deleted before a write landed");
        let _ = fs::remove_dir_all(&dir);
    }

    /// An older build with Keep history on wrote both files. The saved copy
    /// wins an overlap.
    #[test]
    fn legacy_keep_on_folds_both_files() {
        let dir = scratch();
        let (hf, pf) = (dir.join("history.bin"), dir.join("pinned_entries.bin"));
        write_file(&hf, &[text_with_id("x"), text_with_id("p")]);
        write_file(&pf, &[pinned("p")]);

        let mut hist = ClipboardHistory::new();
        hist.load_legacy(&hf, &pf, true);

        assert_eq!(ids(&hist), ["p", "x"]);
        assert!(hist.find("p").unwrap().pinned, "saved copy did not win");
        let _ = fs::remove_dir_all(&dir);
    }

    /// With Keep history off an older build never read history.bin, so what is
    /// in it must not come back.
    #[test]
    fn legacy_keep_off_ignores_a_stale_history_bin() {
        let dir = scratch();
        let (hf, pf) = (dir.join("history.bin"), dir.join("pinned_entries.bin"));
        write_file(&hf, &[text_with_id("x")]);
        write_file(&pf, &[pinned("p")]);

        let mut hist = ClipboardHistory::new();
        hist.load_legacy(&hf, &pf, false);

        assert_eq!(ids(&hist), ["p"]);
        let _ = fs::remove_dir_all(&dir);
    }

    /// A build between the two already folded pinned_entries.bin into
    /// history.bin and left a marker, so history.bin is the one to read,
    /// whatever the Keep setting, and the legacy file is not laid back over it.
    #[test]
    fn a_folded_marker_means_history_bin_already_holds_the_legacy_copy() {
        let dir = scratch();
        let (hf, pf) = (dir.join("history.bin"), dir.join("pinned_entries.bin"));
        write_file(&hf, &[text_with_id("new")]);
        write_file(&pf, &[pinned("p")]);
        fs::write(pf.with_extension("bin.folded"), b"").unwrap();

        let mut hist = ClipboardHistory::new();
        hist.load_legacy(&hf, &pf, false);

        assert_eq!(ids(&hist), ["new"]);
        let _ = fs::remove_dir_all(&dir);
    }

    /// Without a legacy file, history.bin is the only file, whatever the Keep
    /// setting. A history.bin that will not parse falls back to its `.bak`.
    #[test]
    fn a_history_bin_that_will_not_parse_falls_back_to_its_backup() {
        let dir = scratch();
        let (hf, pf) = (dir.join("history.bin"), dir.join("pinned_entries.bin"));
        write_file(&hf, &[text_with_id("x"), pinned("p")]);
        let mut hist = ClipboardHistory::new();
        hist.load_legacy(&hf, &pf, false);
        assert_eq!(ids(&hist), ["x", "p"]);

        fs::write(&hf, b"not msgpack").unwrap();
        write_file(&dir.join("history.bin.bak"), &[text_with_id("backup")]);
        let mut hist = ClipboardHistory::new();
        hist.load_legacy(&hf, &pf, true);
        assert_eq!(ids(&hist), ["backup"]);
        let _ = fs::remove_dir_all(&dir);
    }

    /// One 500 MB copy took the app to several GB and crashed the UI: nothing
    /// capped how large a single entry could be, and every entry is duplicated
    /// several times over between the store, each webview, MessagePack and
    /// ciphertext. A history file written before the cap has to be pruned on
    /// load, or the fault comes back on every launch.
    #[test]
    fn oversized_entries_are_dropped_on_load() {
        let mut hist = ClipboardHistory::new();
        let big = "a".repeat(MAX_TEXT_BYTES + 1);
        hist.entries.push(ClipboardEntry::new_text("keep me".into()));
        hist.entries.push(ClipboardEntry::new_text(big.clone()));
        hist.entries.push(ClipboardEntry::new_html(big, "plain".into()));
        // Image content is a path to a file on disk, however large the picture.
        hist.entries
            .push(ClipboardEntry::new_image("C:/images/shot.png".into()));

        let dropped = hist.drop_oversized();

        assert_eq!(dropped.len(), 2, "both oversized entries should go");
        assert!(dropped.iter().all(|n| *n > MAX_TEXT_BYTES));
        assert_eq!(hist.all().len(), 2);
        assert_eq!(hist.all()[0].content, "keep me");
        assert_eq!(hist.all()[1].kind, EntryKind::Image);
    }

    /// A device still on a build without the capture cap can push an entry of
    /// any size, so the merge has to refuse what capture would have.
    #[test]
    fn merge_refuses_an_oversized_entry() {
        let mut hist = ClipboardHistory::new();
        let over = ClipboardEntry::new_text("a".repeat(MAX_TEXT_BYTES + 1));
        let under = ClipboardEntry::new_text("a".repeat(MAX_TEXT_BYTES));

        assert!(!hist.upsert_synced(over), "oversized entry was accepted");
        assert!(hist.upsert_synced(under), "entry at the cap was refused");
        assert_eq!(hist.all().len(), 1);
    }

    /// The capture dedupe asks whether the newest entry already holds this
    /// content. It used to answer by cloning that entry - so every clipboard
    /// change copied the whole of the previous one just to compare and drop it.
    #[test]
    fn top_matches_without_copying() {
        let mut hist = ClipboardHistory::new();
        assert!(!hist.top_matches(&ClipboardEntry::new_text("hello".into())));

        hist.push(ClipboardEntry::new_text("hello".into()));
        assert!(hist.top_matches(&ClipboardEntry::new_text("hello".into())));
        assert!(!hist.top_matches(&ClipboardEntry::new_text("goodbye".into())));
        // Same bytes, different kind, is not the same content.
        assert!(!hist.top_matches(&ClipboardEntry::new_file("hello".into())));
    }

    /// A repeat copy moves the entry it repeats to the top, keeping its id and
    /// what the user did to it, instead of adding a second card.
    #[test]
    fn capture_moves_a_repeat_to_the_top() {
        let mut hist = ClipboardHistory::new();
        let (a, _) = hist.capture(ClipboardEntry::new_text("A".into()), true);
        hist.pin(&a.id);
        hist.add_label(&a.id, "Work");
        hist.capture(ClipboardEntry::new_text("B".into()), true);

        let mut again = ClipboardEntry::new_text("A".into());
        again.timestamp = a.timestamp + 1_000;
        let (moved, what) = hist.capture(again, true);

        assert_eq!(what, Captured::Moved);
        assert_eq!(moved.id, a.id);
        assert_eq!(moved.timestamp, a.timestamp + 1_000);
        assert!(moved.pinned);
        assert_eq!(moved.labels, vec!["Work".to_string()]);
        let order: Vec<&str> = hist.all().iter().map(|e| e.content.as_str()).collect();
        assert_eq!(order, ["A", "B"]);
    }

    /// A copied key comes in as a secret. One the user took the tag off stays
    /// in view when it is copied again, with repeats moved or kept.
    #[test]
    fn capture_hides_a_known_key_until_the_user_says_otherwise() {
        let key = || ClipboardEntry::new_text("ghp_8sK2Lq0VzR7mXw4Tn1Pb6Yc3f9a".into());
        for move_repeats in [true, false] {
            let mut hist = ClipboardHistory::new();
            assert!(hist.capture(key(), move_repeats).0.is_secret());
            hist.entries[0].labels.clear();
            let (plain, _) = hist.capture(ClipboardEntry::new_text("hello".into()), move_repeats);
            assert!(!plain.is_secret());
            assert!(!hist.capture(key(), move_repeats).0.is_secret());
        }
    }

    /// With the setting off every copy is kept, but the newest entry is
    /// still never repeated.
    #[test]
    fn capture_keeps_repeats_when_asked() {
        let mut hist = ClipboardHistory::new();
        hist.capture(ClipboardEntry::new_text("A".into()), false);
        hist.capture(ClipboardEntry::new_text("B".into()), false);
        let (_, what) = hist.capture(ClipboardEntry::new_text("A".into()), false);
        assert_eq!(what, Captured::Added);
        assert_eq!(hist.all().len(), 3);

        let (_, what) = hist.capture(ClipboardEntry::new_text("A".into()), false);
        assert_eq!(what, Captured::Unchanged);
        let (_, what) = hist.capture(ClipboardEntry::new_text("A".into()), true);
        assert_eq!(what, Captured::Unchanged);
        assert_eq!(hist.all().len(), 3);
    }

    /// Same bytes as a different kind is different content, so it is added.
    #[test]
    fn capture_matches_kind_and_content() {
        let mut hist = ClipboardHistory::new();
        hist.capture(ClipboardEntry::new_text("C:\\a.txt".into()), true);
        hist.capture(ClipboardEntry::new_text("B".into()), true);
        let (_, what) = hist.capture(ClipboardEntry::new_file("C:\\a.txt".into()), true);
        assert_eq!(what, Captured::Added);
        assert_eq!(hist.all().len(), 3);
    }

    /// Content with no marker at all — entries written before the Html kind
    /// existed, and every other entry kind — reads back as pure HTML.
    #[test]
    fn html_parts_without_a_marker_is_all_html() {
        let entry = ClipboardEntry::new(EntryKind::Html, "<i>legacy</i>".into());
        assert_eq!(entry.html_parts(), ("<i>legacy</i>", ""));
    }

    // ── Database-backed behaviour ───────────────────────────────────

    fn with_db(db: &Arc<Db>) -> ClipboardHistory {
        let mut hist = ClipboardHistory::new();
        hist.attach_db(Arc::clone(db));
        hist
    }

    /// Every mutation writes through: a fresh store on the same database reads
    /// back exactly what the first one holds.
    #[test]
    fn mutations_write_through_to_the_database() {
        let db = Db::open_in_memory();
        let mut hist = with_db(&db);
        hist.push(text_with_id("a"));
        hist.push(text_with_id("b"));
        hist.push(text_with_id("c"));
        assert!(hist.pin("b"));
        assert!(hist.set_labels("a", vec!["Saved".into(), "Work".into()]));
        assert!(hist.remove("c"));
        hist.rename_label("Work", "Office");

        let mut again = with_db(&db);
        assert!(again.load_from_db());
        assert_eq!(ids(&again), ids(&hist));
        assert!(again.find("b").unwrap().pinned);
        assert_eq!(again.find("a").unwrap().labels, vec!["Saved", "Office"]);
        assert!(again.find("c").is_none());
    }

    /// Clear all drops the unsaved rows and keeps the saved ones, in the table
    /// as in memory.
    /// With a cipher set, the row on disk is sealed and the entry says so; the
    /// same key opens it, no key skips it and leaves it, and clearing the
    /// cipher rewrites it in plain text.
    #[test]
    fn a_cipher_seals_rows_and_the_flag_follows_the_write() {
        let db = Db::open_in_memory();
        let cipher = Arc::new(Cipher::generate());
        let mut hist = with_db(&db);
        hist.set_cipher(Some(Arc::clone(&cipher)));
        let pushed = hist.push(text_with_id("a"));
        assert!(pushed.encrypted);
        let raw: (String, bool) = db
            .read("raw", |c| c.query_row("SELECT content, enc FROM entries WHERE id = 'a'", [], |r| Ok((r.get(0)?, r.get(1)?))))
            .unwrap();
        assert!(raw.1 && raw.0 != "text a");

        let mut same_key = with_db(&db);
        same_key.set_cipher(Some(Arc::clone(&cipher)));
        same_key.load_from_db();
        assert_eq!(same_key.find("a").map(|e| e.content.as_str()), Some("text a"));
        assert!(same_key.find("a").unwrap().encrypted);

        let mut no_key = with_db(&db);
        no_key.load_from_db();
        assert!(no_key.all().is_empty());
        let still: i64 = db.read("count", |c| c.query_row("SELECT count(*) FROM entries", [], |r| r.get(0))).unwrap();
        assert_eq!(still, 1);

        hist.set_cipher(None);
        assert!(hist.persist_all());
        assert!(!hist.find("a").unwrap().encrypted);
        let raw: (String, bool) = db
            .read("raw", |c| c.query_row("SELECT content, enc FROM entries WHERE id = 'a'", [], |r| Ok((r.get(0)?, r.get(1)?))))
            .unwrap();
        assert_eq!(raw, ("text a".to_string(), false));
    }

    /// With encryption at rest off, a secret row is still sealed, under the
    /// secrets key; tagging seals the row and untagging writes it plain.
    #[test]
    fn a_secret_is_sealed_with_encryption_at_rest_off() {
        let db = Db::open_in_memory();
        let secrets = Arc::new(Cipher::generate());
        let mut hist = with_db(&db);
        hist.set_secret_cipher(Some(Arc::clone(&secrets)));
        hist.push(text_with_id("a"));
        assert!(!hist.find("a").unwrap().encrypted);
        let raw = |db: &Db| -> (String, bool) {
            db.read("raw", |c| c.query_row("SELECT content, enc FROM entries WHERE id = 'a'", [], |r| Ok((r.get(0)?, r.get(1)?))))
                .unwrap()
        };

        assert!(hist.set_labels("a", vec!["Secret".into()]));
        assert!(hist.find("a").unwrap().encrypted);
        let sealed = raw(&db);
        assert!(sealed.1 && sealed.0 != "text a");

        let mut again = with_db(&db);
        again.set_secret_cipher(Some(Arc::clone(&secrets)));
        again.load_from_db();
        assert_eq!(again.find("a").map(|e| e.content.as_str()), Some("text a"));

        // Encryption at rest turned on later: the at-rest key is tried first
        // and the secrets key still opens the old row.
        let mut both = with_db(&db);
        both.set_cipher(Some(Arc::new(Cipher::generate())));
        both.set_secret_cipher(Some(Arc::clone(&secrets)));
        both.load_from_db();
        assert_eq!(both.find("a").map(|e| e.content.as_str()), Some("text a"));

        assert!(hist.set_labels("a", vec![]));
        assert!(!hist.find("a").unwrap().encrypted);
        assert_eq!(raw(&db), ("text a".to_string(), false));
    }

    #[test]
    fn clear_drops_rows_and_keeps_saved_ones() {
        let db = Db::open_in_memory();
        let mut hist = with_db(&db);
        hist.push(text_with_id("plain"));
        hist.push(pinned("kept"));
        assert_eq!(hist.clear().len(), 1);
        let mut again = with_db(&db);
        again.load_from_db();
        assert_eq!(ids(&again), vec!["kept"]);
    }

    /// An image's file goes only once the write dropping its row has landed,
    /// and never for an id that came back meanwhile.
    #[test]
    fn a_removed_image_loses_its_file_after_the_delete_commits() {
        let db = Db::open_in_memory();
        let dir = scratch();
        let mut hist = with_db(&db);
        hist.set_images_dir(dir.clone());
        let mut img = ClipboardEntry::new_image("data:image/png;base64,aGk=".into());
        img.id = "img".into();
        let img = hist.push(img);
        let file = PathBuf::from(&img.content);
        assert!(file.exists());
        assert!(hist.remove("img"));
        assert!(!file.exists(), "file deleted once the row delete committed");
    }

    /// First launch of this build: the file-based history is read through the
    /// old loader, written to the table, and the file retired.
    #[test]
    fn legacy_history_is_imported_once() {
        let db = Db::open_in_memory();
        let dir = scratch();
        let file = dir.join("history.bin");
        write_file(&file, &[text_with_id("old-1"), pinned("old-2")]);

        let mut hist = ClipboardHistory::new();
        assert!(crate::storage::import::history(&dir, &mut hist, &db, true));
        assert!(!file.exists());
        assert!(dir.join("history.bin.migrated").exists());

        let mut again = with_db(&db);
        again.load_from_db();
        assert_eq!(ids(&again), vec!["old-1", "old-2"]);

        // Nothing left to import: the caller loads from the table instead.
        let mut third = ClipboardHistory::new();
        assert!(!crate::storage::import::history(&dir, &mut third, &db, true));
    }

    /// What an older build's degraded or sealed session set aside beside the
    /// file is folded in, and every sibling is retired with the file.
    #[test]
    fn the_import_folds_the_old_quarantines_and_retires_every_sibling() {
        let db = Db::open_in_memory();
        let dir = scratch();
        let file = dir.join("history.bin");
        write_file(&file, &[text_with_id("main")]);
        write_file(&dir.join("history.bin.sealed.quarantine"), &[text_with_id("sealed")]);
        write_file(&dir.join("history.bin.bak"), &[text_with_id("bak")]);
        // Older than the file: a snapshot a later session superseded.
        write_file(&dir.join("history.bin.quarantine"), &[text_with_id("stale")]);
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
        fs::OpenOptions::new()
            .write(true)
            .open(dir.join("history.bin.quarantine"))
            .unwrap()
            .set_modified(old)
            .unwrap();

        let mut hist = ClipboardHistory::new();
        assert!(crate::storage::import::history(&dir, &mut hist, &db, true));

        assert_eq!(ids(&reload(&db)), ["sealed", "main"]);
        for name in ["history.bin", "history.bin.sealed.quarantine", "history.bin.bak", "history.bin.quarantine"] {
            assert!(!dir.join(name).exists(), "{name} left in place");
            assert!(dir.join(format!("{name}.migrated")).exists(), "{name} not retired");
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
