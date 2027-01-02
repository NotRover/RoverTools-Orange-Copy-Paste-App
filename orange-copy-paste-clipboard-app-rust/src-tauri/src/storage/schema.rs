//! Schema versions. `PRAGMA user_version` names the one a file is at; each
//! step below takes it one version forward inside the caller's transaction.
//!
//! Rules: never edit a shipped step, add the next one. Columns are nullable or
//! defaulted so a step is one `ALTER TABLE ... ADD COLUMN` where it can be.

use rusqlite::Connection;

/// The version this build writes.
pub const CURRENT: u32 = 7;

const V1: &str = "
CREATE TABLE entries (
    id       TEXT PRIMARY KEY,
    kind     TEXT NOT NULL,
    content  TEXT NOT NULL,
    ts       INTEGER NOT NULL,
    pinned   INTEGER NOT NULL DEFAULT 0,
    label    TEXT,
    groups   TEXT NOT NULL DEFAULT '[]'
);
CREATE INDEX entries_ts ON entries (ts DESC);

CREATE TABLE notes (
    id         TEXT PRIMARY KEY,
    title      TEXT NOT NULL,
    content    TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    pinned     INTEGER NOT NULL DEFAULT 0,
    groups     TEXT NOT NULL DEFAULT '[]'
);

CREATE TABLE notifications (
    id         TEXT PRIMARY KEY,
    created_at INTEGER NOT NULL,
    read       INTEGER NOT NULL DEFAULT 0,
    data       TEXT NOT NULL
);

CREATE TABLE sync_entries (
    key            TEXT PRIMARY KEY,
    server_id      TEXT,
    shares         TEXT,
    remote         INTEGER NOT NULL DEFAULT 0,
    owner          TEXT,
    arrival        INTEGER,
    unpushed       INTEGER NOT NULL DEFAULT 0,
    deleted_marker TEXT
);

CREATE TABLE sync_queue (
    seq      INTEGER PRIMARY KEY AUTOINCREMENT,
    op       TEXT NOT NULL,
    inflight INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE sync_work (
    key  TEXT NOT NULL,
    kind TEXT NOT NULL,
    PRIMARY KEY (key, kind)
);

CREATE TABLE kv (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
";

/// Encryption at rest: whether a row's text columns are sealed (`cipher.rs`).
const V2: &str = "
ALTER TABLE entries ADD COLUMN enc INTEGER NOT NULL DEFAULT 0;
ALTER TABLE notes ADD COLUMN enc INTEGER NOT NULL DEFAULT 0;
";

/// The sync queue holds what to send, not the finished ciphertext: one row per
/// entry key. `sync_entries.shares` goes from a list of spaces to a state per
/// space in the same step.
const V3: &str = "
CREATE TABLE sync_outbox (
    key        TEXT PRIMARY KEY,
    action     TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    touched_at INTEGER NOT NULL,
    refused    TEXT,
    refused_at INTEGER,
    dismissed  INTEGER NOT NULL DEFAULT 0
);
";

/// `sync_entries.base`: the version of an entry this device and the server last
/// agreed on, which a push names (`sync/conflict.rs`). `sync_outbox.trace_id`:
/// the id that follows one action everywhere (`sync/trace.rs`).
const V4: &str = "
ALTER TABLE sync_entries ADD COLUMN base TEXT;
ALTER TABLE sync_outbox ADD COLUMN trace_id TEXT;
";

/// What the v3 encryption remembers (`sync/signed_sync.rs`), and the sealed push
/// an outbox row keeps until the server has answered it.
const V5: &str = "
CREATE TABLE sync_vault (key TEXT PRIMARY KEY, value TEXT NOT NULL);
ALTER TABLE sync_outbox ADD COLUMN sealed TEXT;
";

/// Links to come back to (`reminders/store.rs`). Times are this machine's own.
const V7: &str = "
CREATE TABLE reminders (
    id         TEXT PRIMARY KEY,
    url        TEXT NOT NULL,
    note       TEXT NOT NULL,
    due_at     INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    fired_at   INTEGER,
    done_at    INTEGER,
    enc        INTEGER NOT NULL DEFAULT 0
);
";

fn step_v3(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(V3)?;
    crate::sync::outbox::migrate_queue(conn)?;
    crate::sync::id_map::migrate_shares(conn)?;
    conn.execute_batch("DROP TABLE sync_queue;")
}

/// Bring `conn` from whatever version it is at to [`CURRENT`]. Runs inside a
/// transaction the caller owns, so a step that fails leaves the file as it was.
pub fn migrate(conn: &Connection) -> rusqlite::Result<()> {
    migrate_to(conn, CURRENT)
}

/// [`migrate`], stopping at `target`: what a test of one step starts from.
pub(crate) fn migrate_to(conn: &Connection, target: u32) -> rusqlite::Result<()> {
    let mut version: u32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version > CURRENT {
        return Err(rusqlite::Error::InvalidQuery);
    }
    while version < target {
        match version {
            0 => conn.execute_batch(V1)?,
            1 => conn.execute_batch(V2)?,
            2 => step_v3(conn)?,
            3 => conn.execute_batch(V4)?,
            4 => conn.execute_batch(V5)?,
            5 => super::renames::database(conn)?,
            6 => conn.execute_batch(V7)?,
            _ => unreachable!("every version below CURRENT has a step"),
        }
        version += 1;
        conn.pragma_update(None, "user_version", version)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fresh_file_reaches_current_and_stays_there() {
        let conn = Connection::open_in_memory().unwrap();
        migrate(&conn).unwrap();
        let v: u32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(v, CURRENT);
        migrate(&conn).unwrap();
        let n: i64 = conn
            .query_row("SELECT count(*) FROM sqlite_master WHERE name = 'entries'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1);
    }

    /// A file from the first build steps forward one version at a time.
    #[test]
    fn a_version_one_file_gains_the_enc_columns() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(V1).unwrap();
        conn.pragma_update(None, "user_version", 1).unwrap();
        migrate(&conn).unwrap();
        let v: u32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(v, CURRENT);
        for table in ["entries", "notes"] {
            let n: i64 = conn
                .query_row(&format!("SELECT count(*) FROM pragma_table_info('{table}') WHERE name = 'enc'"), [], |r| r.get(0))
                .unwrap();
            assert_eq!(n, 1, "{table}.enc");
        }
    }

    /// What waits to be sent survives the step that adds the v3 table.
    #[test]
    fn a_version_four_file_keeps_its_outbox() {
        let conn = Connection::open_in_memory().unwrap();
        migrate_to(&conn, 4).unwrap();
        conn.execute("INSERT INTO sync_outbox (key, action, created_at, touched_at) VALUES ('note:a', 'upsert', 1, 2)", [])
            .unwrap();
        migrate(&conn).unwrap();
        let row: (String, Option<String>) =
            conn.query_row("SELECT key, sealed FROM sync_outbox", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!(row, ("note:a".into(), None));
        conn.execute("INSERT INTO sync_vault (key, value) VALUES ('meta', '{}')", []).unwrap();
    }

    #[test]
    fn a_version_six_file_gains_reminders_and_keeps_its_rows() {
        let conn = Connection::open_in_memory().unwrap();
        migrate_to(&conn, 6).unwrap();
        conn.execute("INSERT INTO kv (key, value) VALUES ('a', '1')", []).unwrap();
        migrate(&conn).unwrap();
        let n = |table: &str| -> i64 {
            conn.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0)).unwrap()
        };
        assert_eq!((n("kv"), n("reminders")), (1, 0));
    }

    #[test]
    fn a_newer_file_is_refused() {
        let conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "user_version", CURRENT + 1).unwrap();
        assert!(migrate(&conn).is_err());
    }
}
