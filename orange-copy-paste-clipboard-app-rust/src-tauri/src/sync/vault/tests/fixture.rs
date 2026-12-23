//! `testdata/requests.json`: whole requests made by the vault, in an order the
//! real service can replay. The fake server answers them here, so the expected
//! answers are the ones the vault was built against.
//!
//! After a deliberate change, `cargo test write_requests -- --ignored` writes
//! the file again.

use serde_json::{json, Value};

use super::*;

const FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src/sync/vault/testdata/requests.json");
const NOTE: &str = "Requests made by src/vault with repeatable random bytes. Replay the steps in \
order against an empty database. Before step 1: create the four accounts with one device each, turn \
v3 on, and insert the space with its owner and the members and approval policy given under `space`. Paths leave out the \
API prefix. `expect` is the HTTP status, and for a push also what becomes of its one entry. \
{request} is the id of the pending join request the actor sees. Steps without a body are ordinary \
requests that need no vault. Times in the signed objects are from November 2023. All keys are test \
keys: account n has the master key and the id of 16 or 32 bytes n.";

struct Script {
    server: Server,
    steps: Vec<Value>,
}

impl Script {
    fn step(&mut self, by: u8, call: &str, body: Value, expect: Value, about: &str) {
        let (method, path) = call.split_once(' ').unwrap();
        self.steps.push(json!({
            "n": self.steps.len() + 1, "by": name_of(by), "method": method, "path": path,
            "body": body, "expect": expect, "about": about,
        }));
    }

    fn push(&mut self, by: u8, entry: &PushEntry, about: &str) -> Pushed {
        let answer = self.server.push(user(by), entry).unwrap();
        let becomes = match &answer {
            Pushed::Accepted => "accepted",
            Pushed::Refused(why, _) => why,
        };
        let expect = json!({ "status": 200, "entry": becomes });
        self.step(by, "POST /sync/push", json!({ "entries": [entry] }), expect, about);
        answer
    }

    /// Seal, push and record.
    fn put(&mut self, d: &mut Device, n: u8, content: &[u8], spaces: &[SpaceId], about: &str) -> PushEntry {
        let entry = d.seal(n, content, spaces).entry;
        assert_eq!(self.push(d.n, &entry, about), Pushed::Accepted);
        d.accepted(&entry);
        entry
    }

    fn publish(&mut self, owner: &mut Device, settings: Option<SpaceSettings>, about: &str) {
        let ListPlan::Publish(p) = owner.plan(&self.server, HOME, settings) else { panic!() };
        self.server.publish(HOME, owner.id(), &p.body).unwrap();
        self.step(owner.n, &format!("POST /spaces/{}/chain", home()), json!(p.body), status(204), about);
        owner.vault.list_published(*p).unwrap();
        owner.save();
    }
}

fn status(n: u16) -> Value {
    json!({ "status": n })
}

fn name_of(n: u8) -> &'static str {
    ["", "owner", "bob", "carol", "dave"][usize::from(n)]
}

fn home() -> String {
    to_uuid(&HOME.0)
}

fn build() -> Value {
    repeatable_random();
    let mut s = Script { server: Server::default(), steps: vec![] };
    let [mut owner, mut bob, mut carol, mut dave] = [1, 2, 3, 4].map(Device::offline);
    for d in [&mut owner, &mut bob, &mut carol, &mut dave] {
        d.sign_in(&mut s.server);
        s.step(d.n, "PUT /account/keys/bundle", json!(d.vault.bundle()), status(204), "publish the identity");
    }

    // The account's own objects.
    s.server.new_space(HOME, user(1), &[user(2), user(3)]);
    owner.vault.allow_member(HOME, user(2));
    owner.vault.allow_member(HOME, user(3));
    s.publish(&mut owner, Some(OPEN), "first list: owner, bob, carol; key 1");
    let pins = owner.vault.pins_to_send().unwrap().unwrap();
    s.server.put_pins(user(1), &pins.body).unwrap();
    owner.vault.pins_sent(&pins);
    s.step(1, "PUT /account/keys/pins", json!(pins.body), status(204), "pins, revision 1");
    s.step(1, "PUT /account/keys/pins", json!(pins.body), status(409), "the same revision again: pins_changed");
    let settings = owner.vault.seal_settings(b"{\"slots\":9}").unwrap();
    s.server.put_settings(user(1), &settings).unwrap();
    s.step(1, "PUT /account/keys/settings", json!(settings), status(204), "settings, revision 1");

    // One item from start to end.
    let new = s.put(&mut owner, 40, b"hello", &[], "new item, not shared");
    s.push(1, &new, "the same entry again, after a lost answer");
    let mut phone = Device::new(&mut s.server, 1);
    phone.sync(&s.server);
    s.put(&mut owner, 40, b"edited", &[], "edit: version 2");
    let late = phone.seal(40, b"from the other device", &[]).entry;
    s.push(1, &late, "another device edits version 1");
    s.push(1, &new, "a replay of version 1");
    s.put(&mut owner, 40, b"edited", &[HOME], "share it: version 3");
    let first = s.put(&mut owner, 40, b"edited", &[], "unshare, with a signed removal: version 4");
    assert_eq!(first.removals.len(), 1);
    s.put(&mut owner, 40, b"edited", &[HOME], "share it again: version 5");
    let mut note = owner.draft(41, b"# title", &[HOME]);
    note.kind = ItemKind::Note;
    note.item.entry_type = EntryType::Note;
    note.pinned = true;
    let note = owner.vault.seal(&note, owner.now).unwrap().entry;
    s.push(1, &note, "a pinned note");
    owner.accepted(&note);

    // Bob's item, taken down by the owner and shared again.
    bob.sync(&s.server);
    s.put(&mut bob, 42, b"by bob", &[HOME], "bob shares an item");
    owner.sync(&s.server);
    let now = owner.tick();
    let removal = owner.vault.remove_from_space(HOME, user(2), clip(42), now).unwrap();
    s.server.remove(HOME, user(1), user(2), &text_id(42), &removal);
    owner.vault.removal_sent(HOME, &removal).unwrap();
    s.step(
        1,
        &format!("POST /spaces/{}/entries/{}/remove", home(), text_id(42)),
        json!(removal),
        status(204),
        "the owner takes it down",
    );
    bob.now = owner.now;
    bob.sync(&s.server);
    s.put(&mut bob, 42, b"by bob", &[HOME], "bob shares it again");

    // A comment.
    let id = CommentId([0xc0; 16]);
    let comment = bob.vault.seal_comment(HOME, user(1), clip(40), id, NOW, b"nice").unwrap();
    s.server.comment(HOME, user(2), &comment).unwrap();
    let comments = format!("POST /spaces/{}/comments", home());
    s.step(2, &comments, json!(comment), status(201), "bob comments on the owner's item");
    s.step(2, &comments, json!(comment), status(409), "the same comment again: comment_exists");

    // Dave is let in by Bob, and listed by the owner.
    s.step(4, "POST /spaces/join", Value::Null, status(200), "dave asks to join with the invite code");
    bob.meet(&s.server, &[user(4)]);
    let admission = bob.vault.admit(HOME, user(4), bob.now).unwrap();
    s.server.join(HOME, user(2), user(4), &admission).unwrap();
    s.step(
        2,
        &format!("POST /spaces/{}/join-requests/{{request}}/approve", home()),
        json!({ "admission": admission }),
        status(204),
        "bob lets dave in",
    );
    owner.read_chain(&s.server, HOME);
    s.publish(&mut owner, None, "list 2: dave is listed; same key");

    // Carol leaves, and the key changes.
    bob.sync(&s.server);
    s.server.leave(HOME, user(3));
    s.step(
        1,
        &format!("DELETE /spaces/{}/members/{}", home(), text_id(3)),
        Value::Null,
        status(204),
        "the owner removes carol",
    );
    s.publish(&mut owner, None, "list 3: without carol; key 2");
    let old_key = bob.seal(43, b"too late", &[HOME]).entry;
    s.push(2, &old_key, "bob seals under key 1");
    bob.sync(&s.server);
    s.put(&mut bob, 43, b"too late", &[HOME], "bob reads the chain and seals again");
    let gaps = owner.vault.fill_gaps(HOME, &[user(2), user(4)]).unwrap().body.unwrap();
    s.server.wraps(HOME, user(1), &gaps).unwrap();
    s.step(1, &format!("POST /spaces/{}/wraps", home()), json!(gaps), status(204), "the owner sends key 2 again");

    // The end of the item, and the move.
    let gone = owner.delete(&mut s.server, 40);
    let expect = json!({ "status": 200, "entry": "accepted" });
    s.step(1, "POST /sync/push", json!({ "entries": [gone] }), expect, "delete");
    let marker = owner.vault.marker(NOW).unwrap();
    s.server.put_marker(user(1), marker.clone());
    s.step(1, "PUT /account/keys/marker", json!(marker), status(204), "the owner's account has moved");

    dave.sync(&s.server);
    carol.sync(&s.server);
    let id = |n: u8| json!({ "name": name_of(n), "user_id": text_id(n) });
    json!({
        "note": NOTE,
        "actors": [id(1), id(2), id(3), id(4)],
        "space": { "id": home(), "owner": "owner", "members": ["bob", "carol"],
                   "members_can_approve": true },
        "steps": s.steps,
        // To check the server's answers with: what a pull by dave must hold.
        "final": {
            "actor": "dave",
            "entries": s.server.pull(user(4), 0).entries.iter()
                .map(|e| json!([e.client_id, e.version, e.deleted_at.is_some(), e.record]))
                .collect::<Vec<_>>(),
        },
    })
}

#[test]
fn requests_match_the_stored_file() {
    let stored: Value = serde_json::from_str(&std::fs::read_to_string(FILE).unwrap()).unwrap();
    let built = build();
    for (a, b) in built["steps"].as_array().unwrap().iter().zip(stored["steps"].as_array().unwrap()) {
        assert_eq!(a, b, "step {}", a["n"]);
    }
    assert_eq!(built, stored);
}

#[test]
#[ignore = "writes testdata/requests.json"]
fn write_requests() {
    let text = serde_json::to_string_pretty(&build()).unwrap();
    std::fs::write(FILE, text + "\n").unwrap();
}
