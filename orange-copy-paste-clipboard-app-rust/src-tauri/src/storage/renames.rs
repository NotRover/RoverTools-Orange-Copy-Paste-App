//! Saved data from before 0.8.0, brought to the names the app uses now.
//!
//! What was called a `space` is a `group`, what was called a `group` is a
//! `label`, and an entry's own `label` is its `name`. The database is converted
//! once, by schema step 6. Settings are converted when they are read, because
//! the account's copy on the server can still hold the old names.

use rusqlite::{params, Connection};
use serde_json::{Map, Value};

/// `kv` keys that ask a store to write all its rows again after its next load.
/// The step below has no key to open sealed text with, and the stores do.
pub const REWRITE_ENTRIES: &str = "rewrite_entries";
pub const REWRITE_NOTES: &str = "rewrite_notes";

const SQL: &str = "
ALTER TABLE entries RENAME COLUMN label TO name;
ALTER TABLE entries RENAME COLUMN groups TO labels;
ALTER TABLE notes RENAME COLUMN groups TO labels;
UPDATE sync_entries SET base = NULL;
UPDATE sync_outbox SET sealed = NULL;
UPDATE sync_vault SET key = 'group/' || substr(key, 7) WHERE key LIKE 'space/%';
DELETE FROM kv WHERE key = 'spaces';
INSERT OR REPLACE INTO kv (key, value) SELECT 'rewrite_entries', '1' WHERE EXISTS (SELECT 1 FROM entries);
INSERT OR REPLACE INTO kv (key, value) SELECT 'rewrite_notes', '1' WHERE EXISTS (SELECT 1 FROM notes);
";

/// Schema step 6. `sync_entries.base` is emptied because its fingerprints are
/// made with the field names: without one, the next change to an item is judged
/// by its time, as for an item synced before bases were kept. A push sealed and
/// not yet answered holds such a base too, so it is dropped and sealed again
/// from the item, as a push that was never sealed is.
pub fn database(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(SQL)?;
    each_json(conn, "sync_vault", "key", "value", "key LIKE 'item/%'", |row| rename(row, "spaces", "groups"))?;
    each_json(conn, "sync_entries", "key", "deleted_marker", "deleted_marker IS NOT NULL", |row| {
        rename(row, "space_ids", "group_ids")
    })?;
    each_json(conn, "kv", "key", "value", "key = 'sync_state'", |row| {
        rename(row, "spaces_announced", "groups_announced");
        if let Some(base) = row.get_mut("settings_base").and_then(Value::as_object_mut) {
            settings(base);
        }
    })?;
    each_json(conn, "notifications", "id", "data", "1", |row| {
        for key in ["id", "kind"] {
            if let Some(Value::String(s)) = row.get_mut(key) {
                if let Some(rest) = s.strip_prefix("space") {
                    *s = format!("group{rest}");
                }
            }
        }
        if let Some(data) = row.get_mut("data").and_then(Value::as_object_mut) {
            rename(data, "space_id", "group_id");
            rename(data, "space_name", "group_name");
        }
    })?;
    conn.execute("UPDATE notifications SET id = 'group' || substr(id, 6) WHERE id LIKE 'space%'", [])?;
    Ok(())
}

/// Settings from `settings.json` or from the account. True when any changed.
pub fn settings(map: &mut Map<String, Value>) -> bool {
    let before = map.clone();
    for key in before.keys() {
        let new = match key.as_str() {
            "group_names" => "label_names".into(),
            "group_colors" => "label_colors".into(),
            "confirm_space_remove" => "confirm_group_remove".into(),
            k => match k.strip_prefix("space_") {
                Some(rest) => format!("group_{rest}"),
                None => continue,
            },
        };
        rename(map, key, &new);
    }
    // Which labels a group takes. A filter read without its list would send
    // everything, so this one matters most.
    if let Some(filters) = map.get_mut(crate::sync::SEND_FILTERS_KEY).and_then(Value::as_object_mut) {
        for filter in filters.values_mut().filter_map(Value::as_object_mut) {
            rename(filter, "groups", "labels");
        }
    }
    *map != before
}

/// An item's encrypted details, as another device or an older version wrote them.
pub fn metadata(meta: &mut Value) {
    if let Some(map) = meta.as_object_mut() {
        rename(map, "groups", "labels");
        rename(map, "label", "name");
    }
}

/// A note's text, where a label it mentions is a node with a type.
pub fn note_text(text: String) -> String {
    if !text.contains("\"groupRef\"") && !text.contains("\"groupCard\"") {
        return text;
    }
    let Ok(mut doc) = serde_json::from_str::<Value>(&text) else { return text };
    fn walk(node: &mut Value) {
        match node {
            Value::Object(map) => {
                if let Some(Value::String(kind)) = map.get_mut("type") {
                    match kind.as_str() {
                        "groupRef" => *kind = "labelRef".into(),
                        "groupCard" => *kind = "labelCard".into(),
                        _ => {}
                    }
                }
                map.values_mut().for_each(walk);
            }
            Value::Array(list) => list.iter_mut().for_each(walk),
            _ => {}
        }
    }
    walk(&mut doc);
    doc.to_string()
}

/// A value already under the new name wins.
fn rename(map: &mut Map<String, Value>, old: &str, new: &str) {
    if let Some(value) = map.remove(old) {
        map.entry(new).or_insert(value);
    }
}

fn each_json(
    conn: &Connection,
    table: &str,
    id: &str,
    column: &str,
    only: &str,
    change: impl Fn(&mut Map<String, Value>),
) -> rusqlite::Result<()> {
    let rows = conn
        .prepare(&format!("SELECT {id}, {column} FROM {table} WHERE {only}"))?
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (key, json) in rows {
        let Ok(Value::Object(mut row)) = serde_json::from_str(&json) else { continue };
        change(&mut row);
        let json = Value::Object(row).to_string();
        conn.execute(&format!("UPDATE {table} SET {column} = ?2 WHERE {id} = ?1"), params![key, json])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn old_database() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::storage::schema::migrate_to(&conn, 5).unwrap();
        conn.execute_batch(
            r#"
            INSERT INTO entries (id, kind, content, ts, label, groups) VALUES ('e1', 'text', 'hi', 1, 'My name', '["Work"]');
            INSERT INTO notes (id, title, content, created_at, updated_at, groups) VALUES ('n1', 't', 'x', 1, 1, '["Home"]');
            INSERT INTO sync_entries (key, base, deleted_marker) VALUES ('clipboard:e1', '{"ts":3}', '{"space_ids":["s"],"deleted_at":2}');
            INSERT INTO sync_outbox (key, action, created_at, touched_at, sealed) VALUES ('note:n1', 'upsert', 1, 1, '{}');
            INSERT INTO sync_vault (key, value) VALUES
                ('space/11111111-1111-1111-1111-111111111111', '{"owner":null}'),
                ('item/note/22222222-2222-2222-2222-222222222222/33333333-3333-3333-3333-333333333333', '{"spaces":{"s":1},"record":"r"}');
            INSERT INTO kv (key, value) VALUES
                ('spaces', '[]'),
                ('sync_state', '{"spaces_announced":["s"],"settings_base":{"space_send_filters":{"s":{"enabled":true,"groups":["Work"]}},"group_names":"[\"Work\"]"}}');
            INSERT INTO notifications (id, created_at, data) VALUES
                ('space-joined:s', 1, '{"id":"space-joined:s","kind":"space_activity","data":{"space_id":"s","space_name":"Family"}}');
            "#,
        )
        .unwrap();
        conn
    }

    fn one(conn: &Connection, sql: &str) -> String {
        conn.query_row(sql, [], |r| r.get(0)).unwrap()
    }

    #[test]
    fn step_six_renames_everything_saved_and_keeps_the_items() {
        let conn = old_database();
        crate::storage::schema::migrate(&conn).unwrap();
        assert_eq!(one(&conn, "SELECT name || labels FROM entries"), r#"My name["Work"]"#);
        assert_eq!(one(&conn, "SELECT labels FROM notes"), r#"["Home"]"#);
        let base: Option<String> = conn.query_row("SELECT base FROM sync_entries", [], |r| r.get(0)).unwrap();
        let sealed: Option<String> = conn.query_row("SELECT sealed FROM sync_outbox", [], |r| r.get(0)).unwrap();
        assert_eq!((base, sealed), (None, None));
        assert_eq!(one(&conn, "SELECT deleted_marker FROM sync_entries"), r#"{"deleted_at":2,"group_ids":["s"]}"#);
        assert_eq!(one(&conn, "SELECT key FROM sync_vault WHERE key LIKE 'group/%'"), "group/11111111-1111-1111-1111-111111111111");
        assert_eq!(one(&conn, "SELECT value FROM sync_vault WHERE key LIKE 'item/%'"), r#"{"groups":{"s":1},"record":"r"}"#);
        let state: Value = serde_json::from_str(&one(&conn, "SELECT value FROM kv WHERE key = 'sync_state'")).unwrap();
        assert_eq!(state["groups_announced"], json!(["s"]));
        assert_eq!(state["settings_base"]["group_send_filters"]["s"]["labels"], json!(["Work"]));
        assert_eq!(state["settings_base"]["label_names"], json!("[\"Work\"]"));
        let n: Value = serde_json::from_str(&one(&conn, "SELECT data FROM notifications")).unwrap();
        assert_eq!(one(&conn, "SELECT id FROM notifications"), "group-joined:s");
        assert_eq!((n["id"].as_str(), n["kind"].as_str()), (Some("group-joined:s"), Some("group_activity")));
        assert_eq!(n["data"], json!({ "group_id": "s", "group_name": "Family" }));
        let n: i64 = conn.query_row("SELECT count(*) FROM kv WHERE key IN ('spaces', 'rewrite_entries', 'rewrite_notes')", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 2, "the saved group list goes, both rewrite flags are set");
    }

    /// A send rule read without its list of labels would share everything.
    #[test]
    fn a_send_rule_keeps_its_labels() {
        let mut map = json!({
            "space_send_filters": { "s": { "enabled": true, "groups": ["Work"], "content": "both" } },
            "space_autocopy:s": true,
            "confirm_space_remove": false,
            "theme": "dark",
        })
        .as_object()
        .unwrap()
        .clone();
        assert!(settings(&mut map));
        assert_eq!(
            Value::Object(map.clone()),
            json!({
                "group_send_filters": { "s": { "enabled": true, "labels": ["Work"], "content": "both" } },
                "group_autocopy:s": true,
                "confirm_group_remove": false,
                "theme": "dark",
            })
        );
        assert!(!settings(&mut map), "a second pass changes nothing");
        let filters: std::collections::BTreeMap<String, crate::sync::types::SendFilter> =
            serde_json::from_value(map["group_send_filters"].clone()).unwrap();
        assert_eq!(filters["s"].labels, vec!["Work".to_string()]);
    }

    #[test]
    fn older_item_details_and_notes_read_in_the_new_names() {
        let mut meta = json!({ "groups": ["Work"], "label": "Mine", "pinned": true });
        metadata(&mut meta);
        assert_eq!(meta, json!({ "labels": ["Work"], "name": "Mine", "pinned": true }));
        let note = r#"{"type":"doc","content":[{"type":"groupRef","attrs":{"name":"Work"}},{"type":"groupCard","attrs":{"name":"Home"}}]}"#;
        let text = note_text(note.into());
        assert!(text.contains("\"labelRef\"") && text.contains("\"labelCard\"") && !text.contains("group"));
        assert_eq!(note_text("plain text".into()), "plain text");
    }

    /// Converts a copy of a real install, opened with this machine's at-rest key
    /// (read, never written). `RENAME_COPY_DIR` names a folder holding a copied
    /// `app.db` and `settings.json`; never point it at the app's own folder.
    /// Prints counts only.
    #[test]
    #[ignore]
    fn converts_a_copy_of_real_data() {
        let dir = std::path::PathBuf::from(std::env::var("RENAME_COPY_DIR").expect("RENAME_COPY_DIR"));
        assert!(!dir.to_string_lossy().contains("io.github.notrover"), "a copy, not the app's own folder");
        let path = dir.join("app.db");
        let (rows, named, version): (i64, i64, i64) = {
            let raw = Connection::open(&path).unwrap();
            let v = raw.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
            let col = if v < 6 { "label" } else { "name" };
            let (a, b) = raw
                .query_row(&format!("SELECT count(*), count({col}) FROM entries"), [], |r| Ok((r.get(0)?, r.get(1)?)))
                .unwrap();
            (a, b, v)
        };
        assert_eq!(version, 5, "start from an unconverted copy");
        let db = crate::storage::Db::open(&path).unwrap();
        // Test builds use their own keychain service, so read the app's by name.
        let read = |purpose: &str| {
            use base64::Engine;
            let entry = keyring::Entry::new("orange-clipboard", &format!("{purpose}:_install")).unwrap();
            let encoded = zeroize::Zeroizing::new(entry.get_password().ok()?);
            let bytes = zeroize::Zeroizing::new(base64::engine::general_purpose::STANDARD.decode(encoded.as_bytes()).ok()?);
            let mut key = zeroize::Zeroizing::new([0u8; 32]);
            key.copy_from_slice(&bytes);
            Some(std::sync::Arc::new(crate::storage::cipher::Cipher::new(key)))
        };
        let key = read("db_key");
        let secrets = read("secrets_key");
        assert!(key.is_some(), "the at-rest key is in the keychain");
        let load = || {
            let mut h = crate::clipboard::history::ClipboardHistory::new();
            h.attach_db(db.clone());
            h.set_cipher(key.clone());
            h.set_secret_cipher(secrets.clone());
            assert!(h.load_from_db());
            h
        };
        let first = load();
        assert_eq!(first.all().len() as i64, rows, "every entry opens");
        assert_eq!(first.all().iter().filter(|e| e.name.is_some()).count() as i64, named, "every name opens");
        // Every name is now sealed under its new column: open each one with only that.
        let c = key.clone().unwrap();
        let sealed: Vec<(String, String)> = db
            .read("names", |conn| {
                let mut st = conn.prepare("SELECT id, name FROM entries WHERE name IS NOT NULL AND enc = 1")?;
                let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
                rows.collect()
            })
            .unwrap();
        let resealed = sealed.iter().filter(|(id, n)| c.open("entries", id, "name", n).is_ok()).count();
        assert_eq!(resealed, sealed.len(), "every name resealed under `name`");
        assert_eq!(load().all().len() as i64, rows, "a second launch opens them all too");

        let mut notes = crate::notes::store::NoteStore::new();
        notes.attach_db(db.clone());
        notes.set_cipher(key.clone());
        assert!(notes.load_from_db());
        let flag: i64 = db.read("flag", |c| c.query_row("SELECT count(*) FROM kv WHERE key LIKE 'rewrite_%'", [], |r| r.get(0))).unwrap();
        let old_links = notes.all().iter().filter(|n| n.content.contains("\"groupRef\"") || n.content.contains("\"groupCard\"")).count();

        let (space_keys, old_state, old_notes): (i64, i64, i64) = db
            .read("leftovers", |conn| {
                Ok((
                    conn.query_row("SELECT count(*) FROM sync_vault WHERE key LIKE 'space/%'", [], |r| r.get(0))?,
                    conn.query_row("SELECT count(*) FROM kv WHERE value LIKE '%spaces_announced%' OR key = 'spaces'", [], |r| r.get(0))?,
                    conn.query_row("SELECT count(*) FROM notifications WHERE id LIKE 'space%' OR data LIKE '%\"space_id\"%'", [], |r| r.get(0))?,
                ))
            })
            .unwrap();
        let items_old: i64 = db
            .read("items", |conn| conn.query_row("SELECT count(*) FROM sync_vault WHERE key LIKE 'item/%' AND value LIKE '%\"spaces\"%'", [], |r| r.get(0)))
            .unwrap();
        let markers_old: i64 = db
            .read("markers", |conn| conn.query_row("SELECT count(*) FROM sync_entries WHERE deleted_marker LIKE '%space_ids%'", [], |r| r.get(0)))
            .unwrap();

        let file = dir.join("settings.json");
        let mut map: serde_json::Map<String, Value> = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let changed = settings(&mut map);
        let filters: std::collections::BTreeMap<String, crate::sync::types::SendFilter> =
            serde_json::from_value(map.get(crate::sync::SEND_FILTERS_KEY).cloned().unwrap_or(Value::Object(Default::default()))).unwrap();
        let old_keys = map.keys().filter(|k| k.starts_with("space") || k.starts_with("group_names") || k.starts_with("group_colors")).count();
        let filter_groups = map.get(crate::sync::SEND_FILTERS_KEY).map_or(0, |f| f.to_string().matches("\"groups\"").count());
        std::fs::write(&file, serde_json::to_string_pretty(&map).unwrap()).unwrap();

        println!(
            "entries {rows} (named {named}), resealed names {resealed}, flags left {flag}, notes {} (old links {old_links}), \
             leftovers: space vault keys {space_keys}, old sync state {old_state}, old notifications {old_notes}, \
             items with spaces {items_old}, markers with space_ids {markers_old}; settings changed {changed}, \
             send filters {} with labels {}, old setting keys {old_keys}, filters still saying groups {filter_groups}",
            notes.all().len(),
            filters.len(),
            filters.values().filter(|f| !f.labels.is_empty()).count(),
        );
        assert_eq!((flag, old_links, space_keys, old_state, old_notes, items_old, markers_old, old_keys, filter_groups), (0, 0, 0, 0, 0, 0, 0, 0, 0));
    }
}
