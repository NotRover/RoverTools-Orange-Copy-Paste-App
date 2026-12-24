//! Fixed vectors. If one of these fails, the format changed and existing data
//! no longer opens. Never fix that by making new vectors: raise the format
//! version instead.
//!
//! Before anything has shipped, a deliberate change is recorded with
//! `cargo test print_vectors -- --ignored --nocapture`.

use std::collections::BTreeMap;

use serde_json::Value;

use super::super::{
    comment::seal_comment_with,
    item::{seal_blob_with, seal_item_with},
    ring::wrap_ring_with,
    settings::seal_settings_with,
    share::{share_to_group_with, wrap_personal_with},
};
use super::xwing_draft::unhex;
use super::*;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// One of every object, from fixed inputs.
fn build() -> BTreeMap<&'static str, String> {
    let rng = &mut counter_rng("golden");
    let (owner, alice, carol) = (account(1), account(2), account(4));
    let ring1 = KeyRing::generate_with(GROUP, rng).unwrap();
    let ring2 = ring1.rotate_with(rng).unwrap();
    let list1 = sign_first_list(&owner, OPEN, &[Member::new(alice.identity())], &ring1).unwrap();
    let mut state = GroupState::open(&list1, GROUP, owner.identity()).unwrap();
    let list2 =
        sign_next_list(&owner, &state, OPEN, &[Member::new(alice.identity())], &ring2).unwrap();
    state.advance(&list2, owner.identity()).unwrap();
    let approval = sign_approval(&alice, &state, carol.identity(), 1_700_000_000_500).unwrap();
    let ring_wrap = wrap_ring_with(&owner, &state, &ring2, alice.identity(), rng).unwrap();

    let key = ContentKey::generate_with(rng).unwrap();
    let (blob, blob_ref) = seal_blob_with(&alice, &key, item(9), b"file bytes", rng).unwrap();
    let d = ItemDraft { kind: ItemKind::File, pinned: true, blob: Some(blob_ref), ..draft(9) };
    let sealed = seal_item_with(&alice, &key, &d, b"hello", b"{\"a\":1}", rng).unwrap();
    let personal = wrap_personal_with(&alice, d.item, &key, rng).unwrap();
    let share = share_to_group_with(&alice, &state, &ring2, d.item, &key, 1, rng).unwrap();
    let removal = sign_group_removal(
        &owner,
        &state,
        (alice.user(), alice.code()),
        d.item,
        2,
        1_700_000_003_000,
    )
    .unwrap();
    let mut pins = PinStore::new(alice.user());
    let owner_bundle = VerifiedBundle::parse(owner.bundle()).unwrap();
    pins.pin_first(&owner_bundle, 1_700_000_000_000).unwrap();
    pins.mark_verified(&pins.trust(&owner_bundle).unwrap(), 1_700_000_000_100).unwrap();

    let pin_store = pins.seal_with(&alice, rng).unwrap();
    let v = VerifiedItem::verify(&sealed.record, alice.identity()).unwrap();
    // New objects go last, so the random bytes of the ones above stay the same.
    let comment = seal_comment_with(
        &owner,
        &state,
        &ring2,
        &v,
        CommentId([0xc0; 16]),
        1_700_000_004_000,
        b"nice one",
        rng,
    )
    .unwrap();
    let settings = seal_settings_with(&alice, 3, b"{\"slots\":9}", rng).unwrap();

    BTreeMap::from([
        ("account_marker", hex(&account_marker(&alice, 1_700_000_000_000).unwrap())),
        ("approval", hex(&approval)),
        ("blob", hex(&blob)),
        ("comment", hex(&comment)),
        ("settings", hex(&settings)),
        ("bundle", hex(alice.bundle())),
        ("comparison_code", comparison_code(&owner.code(), &alice.code())),
        ("content", hex(&sealed.content)),
        ("content_key", hex(key.0.as_ref())),
        ("identity_code", hex(&alice.code().0)),
        ("item_record", hex(&sealed.record)),
        ("member_list_1", hex(&list1)),
        ("member_list_2", hex(&list2)),
        ("metadata", hex(&sealed.metadata)),
        ("personal_wrap", hex(&personal)),
        ("pin_store", hex(&pin_store)),
        ("ring_wrap", hex(&ring_wrap)),
        ("group_key_1", hex(ring2.key(1).unwrap().as_ref())),
        ("group_key_2", hex(ring2.key(2).unwrap().as_ref())),
        ("group_removal", hex(&removal)),
        ("group_share", hex(&share)),
        ("tombstone", hex(&seal_tombstone(&alice, &tombstone(9)).unwrap())),
    ])
}

fn stored() -> Value {
    serde_json::from_str(include_str!("../testdata/golden.json")).unwrap()
}

#[test]
fn output_matches_the_stored_vectors() {
    let stored = stored();
    let built = build();
    assert_eq!(built.len(), stored.as_object().unwrap().len());
    for (name, value) in built {
        assert_eq!(stored[name].as_str(), Some(value.as_str()), "{name}");
    }
}

/// Reads the stored bytes without building anything first, so writer and reader
/// cannot drift together.
#[test]
fn stored_vectors_open() {
    let stored = stored();
    let get = |name: &str| unhex(stored[name].as_str().unwrap());
    let (owner, alice) = (account(1), account(2));
    let bundle = VerifiedBundle::parse(&get("bundle")).unwrap();
    assert_eq!(bundle.code().0[..], get("identity_code"));

    let mut state = GroupState::open(&get("member_list_1"), GROUP, owner.identity()).unwrap();
    state.advance(&get("member_list_2"), owner.identity()).unwrap();
    state.admit(&get("approval"), alice.identity()).unwrap();
    assert!(state.is_member(account(4).identity()));
    let ring = unwrap_ring(&get("ring_wrap"), &alice, owner.identity(), &state).unwrap();
    assert_eq!(ring.key(1).unwrap()[..], get("group_key_1"));
    assert_eq!(ring.key(2).unwrap()[..], get("group_key_2"));

    let v = VerifiedItem::verify(&get("item_record"), alice.identity()).unwrap();
    assert!(v.header().pinned && v.header().kind == ItemKind::File);
    let share =
        open_group_share(&get("group_share"), alice.identity(), &v, &state, &ring).unwrap();
    let own = unwrap_personal(&alice, &v, &get("personal_wrap")).unwrap();
    for key in [share.key, own] {
        assert_eq!(key.0[..], get("content_key"));
        let opened = v.open(&key, &get("content"), &get("metadata")).unwrap();
        assert_eq!(opened.content.as_slice(), b"hello");
        assert_eq!(opened.metadata.as_slice(), b"{\"a\":1}");
        assert_eq!(v.open_blob(&key, &get("blob")).unwrap().as_slice(), b"file bytes");
    }
    let comment = open_comment(&get("comment"), owner.identity(), &v, &state, &ring).unwrap();
    assert_eq!(comment.body.as_slice(), b"nice one");
    assert_eq!(comment.id, CommentId([0xc0; 16]));
    let settings = open_settings(&alice, &get("settings"), 3).unwrap();
    assert_eq!(settings.settings.as_slice(), b"{\"slots\":9}");
    let removal = VerifiedRemoval::verify(&get("group_removal"), owner.identity(), &state).unwrap();
    assert!(removal.by_owner && removal.item == v.header().item);
    let tomb = VerifiedItem::verify(&get("tombstone"), alice.identity()).unwrap();
    assert_eq!(tomb.freshness(&v.mark()), Freshness::Newer);
    let pins = PinStore::open(&alice, &get("pin_store"), 2).unwrap();
    assert_eq!(pins.check(owner.user(), owner.code()), PinStatus::Match { verified: true });
    check_account_marker(&alice, Some(&get("account_marker")), true).unwrap();
}

#[test]
#[ignore = "prints new vectors; see the note at the top of this file"]
fn print_vectors() {
    println!("VECTORS {}", serde_json::to_string(&build()).unwrap());
}
