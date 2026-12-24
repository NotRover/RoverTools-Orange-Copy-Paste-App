//! The account's space list as last read, kept as one JSON value under the
//! `spaces` key of the `kv` table. A launch shows it at once and replaces it
//! when the server answers.
//!
//! For the screens only: what may be sent where is decided by the keyrings and
//! `joined`, which stay empty until the server has answered.

use serde::{Deserialize, Serialize};

use super::types::Space;
use crate::storage::Db;

const KV_KEY: &str = "spaces";

#[derive(Serialize, Deserialize)]
struct Saved {
    user_id: String,
    spaces: Vec<Space>,
}

pub fn save(db: &Db, user_id: &str, spaces: &[Space]) {
    let mut spaces = spaces.to_vec();
    for space in &mut spaces {
        // An invite code lets people in, so it is not kept.
        space.invite_code = None;
        space.invite_expires_at = None;
        // The screens leave this account out of the faces, but cannot tell which
        // member that is until it is signed in.
        space.members.retain(|m| m.user_id != user_id);
        for member in &mut space.members {
            member.online = false; // only true at the time
        }
    }
    let Ok(json) = serde_json::to_string(&Saved { user_id: user_id.into(), spaces }) else { return };
    db.write("write spaces", |tx| {
        tx.execute(
            "INSERT INTO kv (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [KV_KEY, json.as_str()],
        )
        .map(|_| ())
    });
}

/// The saved list, if it is this account's.
pub fn load(db: &Db, user_id: &str) -> Vec<Space> {
    let json: Option<String> = db.read("load spaces", |c| {
        let mut st = c.prepare("SELECT value FROM kv WHERE key = ?1")?;
        let mut rows = st.query([KV_KEY])?;
        rows.next()?.map(|r| r.get(0)).transpose()
    }).flatten();
    json.and_then(|j| serde_json::from_str::<Saved>(&j).ok())
        .filter(|s| s.user_id == user_id)
        .map(|s| s.spaces)
        .unwrap_or_default()
}

pub fn clear(db: &Db) {
    db.write("clear spaces", |tx| tx.execute("DELETE FROM kv WHERE key = ?1", [KV_KEY]).map(|_| ()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_list_comes_back_for_its_own_account_only() {
        let db = Db::open_in_memory();
        let member = |id: &str| serde_json::json!({
            "user_id": id, "display_name": id, "role": "member", "has_space_key": true, "online": true,
        });
        let space: Space = serde_json::from_value(serde_json::json!({
            "id": "s1", "name": "Family", "owner_id": "me", "is_owner": true, "has_key": true,
            "share_history": true, "member_count": 2, "members": [member("me"), member("ann")],
            "invite_code": "SECRET",
        }))
        .unwrap();
        save(&db, "me", &[space]);

        assert!(load(&db, "someone-else").is_empty());
        let back = load(&db, "me");
        assert_eq!((back[0].name.as_str(), back[0].has_key, back[0].member_count), ("Family", true, 2));
        assert_eq!(back[0].invite_code, None);
        let members: Vec<_> = back[0].members.iter().map(|m| (m.user_id.as_str(), m.online)).collect();
        assert_eq!(members, [("ann", false)]);

        clear(&db);
        assert!(load(&db, "me").is_empty());
    }
}
