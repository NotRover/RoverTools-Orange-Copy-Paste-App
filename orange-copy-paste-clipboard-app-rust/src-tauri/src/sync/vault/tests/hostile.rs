//! A server that lies. The honest rules are in `server`; each test bends one.

use super::*;

/// Mallory (9): an account the server controls. Nobody let her in anywhere.
fn mallory(s: &mut Server) -> Device {
    Device::new(s, 9)
}

/// The bundle of a person who has user id `n` and other keys.
fn impostor(n: u8) -> AccountKeys {
    AccountKeys::derive(&[0xEE; 32], user(n)).unwrap()
}

fn swap_identity(s: &mut Server, n: u8) -> AccountKeys {
    let fake = impostor(n);
    s.accounts.get_mut(&user(n)).unwrap().bundle = Some(to_base64(fake.bundle()));
    fake
}

fn members(s: &Server) -> Vec<UserId> {
    s.groups[&HOME].state.as_ref().unwrap().members().map(|m| m.user).collect()
}

fn key_number(s: &Server) -> u32 {
    s.groups[&HOME].state.as_ref().unwrap().key_number()
}

fn flip(text: &str) -> String {
    let mut raw = from_base64(text).unwrap();
    let last = raw.len() - 1;
    raw[last] ^= 1;
    to_base64(&raw)
}

// -- People and keys ---------------------------------------------------------

#[test]
fn a_swapped_key_gets_nothing_until_the_user_accepts_it() {
    let (mut s, mut owner, bob) = pair();
    let old = bob.vault.person(user(2)).pinned;
    assert_eq!(old, None);
    let fake = swap_identity(&mut s, 2);
    assert_eq!(owner.meet(&s, &[user(2)]), [Sighting::Changed(user(2))]);
    assert_eq!(owner.vault.person_status(user(2)), PersonStatus::Changed);

    // No list entry, and a new key, since the real Bob may be the one who lost it.
    let ListPlan::Publish(p) = owner.plan(&s, HOME, None) else { panic!() };
    assert_eq!((p.new_key, &p.waiting), (true, &vec![(user(2), Error::IdentityChanged)]));
    assert_eq!(p.body.wraps.len(), 1, "for the owner alone");
    s.publish(HOME, user(1), &p.body).unwrap();
    owner.vault.list_published(*p).unwrap();
    // No wrap, and no admission.
    let gaps = owner.vault.fill_gaps(HOME, &[user(2)]).unwrap();
    assert_eq!((gaps.body, gaps.look_up), (None, vec![]));
    let refused = owner.vault.admit(HOME, user(2), NOW).unwrap_err();
    assert_eq!(refused.code(), "identity_changed");
    assert!(matches!(owner.plan(&s, HOME, None), ListPlan::UpToDate { waiting, .. } if waiting.len() == 1));

    // The warning showed these two codes. Any other pair is refused.
    let view = owner.vault.person(user(2));
    let (was, now) = (view.pinned.unwrap(), view.offered.unwrap());
    assert_eq!(now, fake.code());
    assert_ne!(view.comparison, view.offered_comparison);
    for (a, b) in [(was, was), (now, now)] {
        assert!(owner.vault.accept_change(user(2), a, b, NOW).is_err());
        assert_eq!(owner.vault.person_status(user(2)), PersonStatus::Changed);
    }
    owner.vault.accept_change(user(2), was, now, NOW).unwrap();
    assert!(owner.reconcile(&mut s, HOME));
    assert_eq!((members(&s).len(), key_number(&s)), (2, 2));
}

#[test]
fn a_changed_member_gets_no_wrap_from_another_member() {
    let (mut s, _, mut bob, _) = trio(OPEN);
    swap_identity(&mut s, 3);
    bob.meet(&s, &[user(3)]);
    assert_eq!(bob.vault.fill_gaps(HOME, &[user(3)]).unwrap().body, None);
}

#[test]
fn the_wrong_bundle_is_not_pinned() {
    let mut s = Server::default();
    let mut a = Device::new(&mut s, 1);
    let m = mallory(&mut s);
    let hers = m.vault.bundle().bundle;
    let answer = |bundle: &str| vec![BundleOut { user_id: text_id(2), bundle: bundle.into() }];
    let someone_elses = a.vault.learn(&[user(2)], &answer(&hers), NOW).unwrap();
    assert_eq!(someone_elses, [Sighting::Invalid(user(2), Error::WrongSigner)]);
    let broken = a.vault.learn(&[user(2)], &answer(&flip(&hers)), NOW).unwrap();
    assert_eq!(broken, [Sighting::Invalid(user(2), Error::BadSignature)]);
    // Never asked for.
    let unasked = BundleOut { user_id: text_id(9), bundle: hers };
    assert_eq!(a.vault.learn(&[user(2)], &[unasked], NOW).unwrap(), []);
    assert_eq!(a.vault.person_status(user(9)), PersonStatus::Unknown);
    assert_eq!(a.vault.person_status(user(2)), PersonStatus::NoIdentity);
    // One for this very account.
    let mine = BundleOut { user_id: text_id(1), bundle: to_base64(impostor(1).bundle()) };
    assert_eq!(a.vault.learn(&[user(1)], &[mine], NOW).unwrap(), [Sighting::NotMine]);
}

#[test]
fn another_identity_published_for_this_account_is_reported() {
    let (mut s, mut owner, _) = pair();
    swap_identity(&mut s, 1);
    let e = owner.vault.check_account(&s.account(user(1))).unwrap_err();
    assert_eq!(e.code(), "own_identity");
}

#[test]
fn an_older_pin_store_is_refused() {
    let mut s = Server::default();
    Device::new(&mut s, 2);
    Device::new(&mut s, 3);
    let mut a = Device::new(&mut s, 1);
    let mut old = None;
    for n in [2, 3] {
        a.meet(&s, &[user(n)]);
        let up = a.vault.pins_to_send().unwrap().unwrap();
        s.put_pins(user(1), &up.body).unwrap();
        a.vault.pins_sent(&up);
        old.get_or_insert(s.pins(user(1)));
    }
    a.save();
    a.restart();
    for lie in [old.unwrap(), PinsOut { pins: None, revision: 0 }] {
        assert_eq!(a.vault.pins_from_server(&lie).unwrap_err().code(), "rollback");
    }
    let mut account = s.account(user(1));
    account.pins_revision = 1;
    assert_eq!(a.vault.check_account(&account).unwrap_err().code(), "rollback");
}

#[test]
fn devices_shown_different_identities_stop_trusting_both() {
    let mut s = Server::default();
    Device::new(&mut s, 2);
    let (mut a, mut b) = (Device::new(&mut s, 1), Device::new(&mut s, 1));
    a.meet(&s, &[user(2)]);
    swap_identity(&mut s, 2);
    b.meet(&s, &[user(2)]);
    let up = a.vault.pins_to_send().unwrap().unwrap();
    s.put_pins(user(1), &up.body).unwrap();
    assert_eq!(b.vault.pins_from_server(&s.pins(user(1))).unwrap(), [user(2)]);
    b.save();
    b.restart();
    assert_eq!(b.vault.person_status(user(2)), PersonStatus::Disputed);
    s.new_group(WORK, user(1), &[user(2)]);
    b.vault.allow_member(WORK, user(2));
    let ListPlan::Publish(p) = b.plan(&s, WORK, Some(OPEN)) else { panic!() };
    assert_eq!(p.waiting, [(user(2), Error::IdentityChanged)]);
    // Asking the server again settles nothing.
    b.meet(&s, &[user(2)]);
    assert_eq!(b.vault.person_status(user(2)), PersonStatus::Disputed);
    b.vault.keep_pinned(user(2));
    assert_eq!(b.vault.person_status(user(2)), PersonStatus::Trusted { verified: false });
}

// -- Groups ------------------------------------------------------------------

#[test]
fn an_invented_member_gets_no_key_from_anyone() {
    let (mut s, mut owner, mut bob) = pair();
    let mut m = mallory(&mut s);
    s.groups.get_mut(&HOME).unwrap().members.insert(user(9), Default::default());
    owner.meet(&s, &[user(9)]);
    let ListPlan::UpToDate { unapproved, .. } = owner.plan(&s, HOME, None) else { panic!() };
    assert_eq!(unapproved, [user(9)]);
    for d in [&mut owner, &mut bob] {
        d.reconcile(&mut s, HOME);
    }
    let seat = &s.groups[&HOME].members[&user(9)];
    assert_eq!((members(&s).len(), &seat.ring_wrap), (2, &None));
    assert_eq!(m.read_chain(&s, HOME).key, KeyStatus::NotAMember);

    // An approval she signs herself, or one for somebody else.
    let forged = |approval: &[u8]| ChainOut {
        approvals: vec![ApprovalOut { user_id: text_id(9), approval: to_base64(approval) }],
        lists: vec![],
        next_after: None,
        ring_wrap: None,
        waiting: vec![],
    };
    let state = s.groups[&HOME].state.clone().unwrap();
    let hers = AccountKeys::derive(&[9; 32], user(9)).unwrap();
    assert_eq!(sign_approval(&hers, &state, hers.identity(), NOW), Err(Error::NotAllowedToApprove));
    // As if she were in a group of her own with the same id.
    let ring = KeyRing::generate(HOME).unwrap();
    let list = sign_first_list(&hers, OPEN, &[], &ring).unwrap();
    let own = GroupState::open(&list, HOME, hers.identity()).unwrap();
    let approval = sign_approval(&hers, &own, hers.identity(), NOW).unwrap();
    bob.meet(&s, &[user(9)]);
    let report = bob.vault.apply_chain(HOME, user(1), &forged(&approval)).unwrap();
    assert_eq!(report.refused, [(user(9), Error::NotAllowedToApprove)]);
    assert_eq!(bob.vault.group_members(HOME), [user(1), user(2)]);
}

#[test]
fn an_owner_who_is_not_the_one_known_is_refused() {
    let (mut s, _, mut bob) = pair();
    let m = mallory(&mut s);
    bob.meet(&s, &[user(9)]);
    let hers = AccountKeys::derive(&[9; 32], user(9)).unwrap();
    let ring = KeyRing::generate(HOME).unwrap();
    let list = sign_first_list(&hers, OPEN, &[], &ring).unwrap();
    let chain = ChainOut {
        lists: vec![to_base64(&list)],
        next_after: None,
        ring_wrap: None,
        approvals: vec![],
        waiting: vec![],
    };
    let named = bob.vault.apply_chain(HOME, m.id(), &chain).unwrap();
    assert_eq!(named.key, KeyStatus::Rejected(Error::NotOwner));
    let hidden = bob.vault.apply_chain(HOME, user(1), &chain).unwrap();
    assert_eq!(hidden.key, KeyStatus::Rejected(Error::WrongSigner));
    assert_eq!(bob.vault.group_ready(HOME), Ok(()), "nothing was lost");
}

#[test]
fn a_replayed_list_is_refused_also_after_a_restart() {
    let (mut s, mut owner, mut bob, _) = trio(OPEN);
    let first = s.chain(HOME, user(2), 0);
    s.leave(HOME, user(3));
    owner.reconcile(&mut s, HOME);
    bob.sync(&s);
    bob.restart();
    let report = bob.vault.apply_chain(HOME, user(1), &first).unwrap();
    assert_eq!(report.key, KeyStatus::Rejected(Error::Rollback));
    assert_eq!(bob.vault.chain_position(HOME), 2);
    // A second list 2, signed by the real owner on a device the server misled.
    let mut other = Server { groups: s.groups.clone(), ..s.clone() };
    let sp = other.groups.get_mut(&HOME).unwrap();
    sp.lists.truncate(1);
    sp.state = None;
    let mut misled = Device::new(&mut other, 1);
    let old = ChainOut { ring_wrap: first.ring_wrap.clone(), ..other.chain(HOME, user(1), 0) };
    misled.meet(&other, &[user(2)]);
    misled.vault.apply_chain(HOME, user(1), &old).unwrap();
    let state = GroupState::open(
        &from_base64(&first.lists[0]).unwrap(),
        HOME,
        owner.vault.keys.identity(),
    )
    .unwrap();
    let ring = KeyRing::generate(HOME).unwrap().rotate().unwrap();
    let fork = sign_next_list(&owner.vault.keys, &state, OPEN, &[], &ring).unwrap();
    let fork = ChainOut { lists: vec![to_base64(&fork)], next_after: None, ..first };
    let report = bob.vault.apply_chain(HOME, user(1), &fork).unwrap();
    assert_eq!(report.key, KeyStatus::Rejected(Error::Fork));
}

#[test]
fn a_new_device_is_not_started_in_the_middle() {
    let (mut s, mut owner, _, _) = trio(OPEN);
    s.leave(HOME, user(3));
    owner.reconcile(&mut s, HOME);
    let mut fresh = Device::new(&mut s, 2);
    fresh.meet(&s, &[user(1)]);
    let late = s.chain(HOME, user(2), 1);
    let report = fresh.vault.apply_chain(HOME, user(1), &late).unwrap();
    assert_eq!(report.key, KeyStatus::Rejected(Error::Gap));
}

#[test]
fn a_withheld_list_shows_when_the_key_or_an_item_is_ahead_of_it() {
    let (mut s, mut owner, mut bob, _) = trio(OPEN);
    s.leave(HOME, user(3));
    owner.reconcile(&mut s, HOME);
    owner.put(&mut s, 11, b"new", &[HOME]);
    let hidden = ChainOut { lists: vec![], waiting: vec![], ..s.chain(HOME, user(2), 1) };
    bob.vault.restart_ring(HOME);
    let report = bob.vault.apply_chain(HOME, user(1), &hidden).unwrap();
    assert_eq!(report.key, KeyStatus::Rejected(Error::WrongKeyNumber));
    let row = s.row(user(2), user(1), &text_id(11));
    assert_eq!(bob.try_row(&row), "waiting key_missing");
    bob.sync(&s);
    assert_eq!(bob.sees(11), Some(&b"new"[..]));
}

#[test]
fn a_planted_key_is_not_adopted() {
    let (mut s, mut owner, mut bob) = pair();
    let hers = AccountKeys::derive(&[9; 32], user(9)).unwrap();
    mallory(&mut s);
    // She makes a group with the same id, with Bob in it, and a key she knows.
    let ring = KeyRing::generate(HOME).unwrap();
    bob.meet(&s, &[user(9)]);
    let bob_id = s.identity(user(2));
    let list = sign_first_list(&hers, OPEN, &[Member::new(&bob_id)], &ring).unwrap();
    let state = GroupState::open(&list, HOME, hers.identity()).unwrap();
    let wrap = to_base64(&wrap_ring(&hers, &state, &ring, &bob_id).unwrap());
    s.groups.get_mut(&HOME).unwrap().members.get_mut(&user(2)).unwrap().ring_wrap = Some(wrap);
    bob.vault.restart_ring(HOME);
    assert_eq!(bob.read_chain(&s, HOME).key, KeyStatus::Rejected(Error::NotMember));
    let push = bob.seal(18, b"x", &[HOME]);
    assert_eq!(push.waiting, [(HOME, Error::MissingKey)]);
    assert!(owner.vault.group_ready(HOME).is_ok());
    owner.reconcile(&mut s, HOME);
}

#[test]
fn someone_removed_gets_nothing_new() {
    let (mut s, mut owner, mut bob, mut carol) = trio(OPEN);
    s.leave(HOME, user(3));
    owner.reconcile(&mut s, HOME);
    bob.sync(&s);
    // The server puts her back, and says she waits for the key.
    s.groups.get_mut(&HOME).unwrap().members.insert(user(3), Default::default());
    let chain = s.chain(HOME, user(2), bob.vault.chain_position(HOME));
    assert_eq!(chain.waiting, [text_id(3)]);
    for d in [&mut owner, &mut bob] {
        d.reconcile(&mut s, HOME);
        assert_eq!(d.vault.fill_gaps(HOME, &[user(3)]).unwrap().body, None);
    }
    assert_eq!((members(&s).len(), key_number(&s)), (2, 2));
    owner.put(&mut s, 11, b"not for carol", &[HOME]);
    let row = s.row(user(3), user(1), &text_id(11));
    assert_eq!(carol.try_row(&row), "waiting key_missing");
    carol.read_chain(&s, HOME);
    assert_ne!(carol.try_row(&row), "applied");
    // Nor does an approval from before bring her back.
    let old = GroupState::open(
        &from_base64(&s.groups[&HOME].lists[0]).unwrap(),
        HOME,
        owner.vault.keys.identity(),
    )
    .unwrap();
    let approval = sign_approval(&owner.vault.keys, &old, &s.identity(user(3)), NOW).unwrap();
    let mut chain = s.chain(HOME, user(2), 2);
    chain.approvals = vec![ApprovalOut { user_id: text_id(3), approval: to_base64(&approval) }];
    let report = bob.vault.apply_chain(HOME, user(1), &chain).unwrap();
    assert_eq!(report.refused, [(user(3), Error::WrongKeyNumber)]);
}

// -- Items -------------------------------------------------------------------

#[test]
fn swapped_fields_are_refused() {
    let (mut s, mut owner, mut bob) = pair();
    owner.put(&mut s, 10, b"second", &[HOME]);
    owner.put(&mut s, 11, b"other", &[HOME]);
    let good = s.row(user(2), user(1), &text_id(10));
    let other = s.row(user(2), user(1), &text_id(11));
    let change = |f: &dyn Fn(&mut SyncEntryOut)| {
        let mut row = good.clone();
        f(&mut row);
        row
    };
    let mismatch = "rejected record_mismatch";
    let cases = [
        ("pin", change(&|r| r.pinned = true), mismatch),
        ("kind", change(&|r| r.kind = Some("html".into())), mismatch),
        ("time", change(&|r| r.updated_at += 1), mismatch),
        ("deleted", change(&|r| r.deleted_at = Some(1)), mismatch),
        ("version", change(&|r| r.version += 1), mismatch),
        ("id", change(&|r| r.client_id = text_id(12)), mismatch),
        ("type", change(&|r| r.entry_type = "note".into()), mismatch),
        ("file", change(&|r| r.blob_size = Some(5)), mismatch),
        ("content", change(&|r| r.encrypted_content = other.encrypted_content.clone()), mismatch),
        ("metadata", change(&|r| r.encrypted_metadata = other.encrypted_metadata.clone()), mismatch),
        ("share", change(&|r| r.shares = other.shares.clone()), mismatch),
        ("author", change(&|r| r.user_id = text_id(2)), "rejected bad_signature"),
        ("record", change(&|r| r.record = r.record.as_deref().map(flip)), "rejected bad_signature"),
        ("no record", change(&|r| r.record = None), "rejected bad_signature"),
        ("no share", change(&|r| r.shares.clear()), "rejected not_shared"),
        ("format", change(&|r| r.format = 4), "rejected unsupported_format"),
    ];
    for (what, row, expected) in cases {
        assert_eq!(bob.try_row(&row), expected, "{what}");
    }
    // The author's own devices check the same.
    let mut mine = s.row(user(1), user(1), &text_id(10));
    let mut phone = Device::new(&mut s, 1);
    let real = mine.wrapped_keys.clone();
    mine.wrapped_keys = s.row(user(1), user(1), &text_id(11)).wrapped_keys;
    assert_eq!(phone.try_row(&mine), "rejected decrypt_failed");
    mine.wrapped_keys = real;
    assert_eq!(phone.try_row(&mine), "applied");
    assert_eq!(bob.try_row(&good), "applied");
}

#[test]
fn a_share_moved_to_another_group_is_refused() {
    let (mut s, mut owner, mut bob) = pair();
    owner.start_group(&mut s, WORK, &[2], OPEN);
    bob.sync(&s);
    owner.put(&mut s, 11, b"home", &[HOME]);
    let mut row = s.row(user(2), user(1), &text_id(11));
    let share = row.shares.remove(&to_uuid(&HOME.0)).unwrap();
    row.shares.insert(to_uuid(&WORK.0), share.clone());
    assert_eq!(bob.try_row(&row), "rejected record_mismatch");
    // To a group he has never heard of: refused, not kept waiting for a key.
    let share = row.shares.remove(&to_uuid(&WORK.0)).unwrap();
    row.shares.insert(text_id(0x77), share.clone());
    assert_eq!(bob.try_row(&row), "rejected record_mismatch");
    // To the author's devices it would look as if the item were shared there.
    let mut mine = s.row(user(1), user(1), &text_id(11));
    mine.shares.insert(to_uuid(&WORK.0), share);
    assert_eq!(Device::new(&mut s, 1).try_row(&mine), "rejected record_mismatch");
}

#[test]
fn older_versions_are_not_shown_again() {
    let (mut s, mut owner, mut bob) = pair();
    let first = s.row(user(2), user(1), &text_id(10));
    let mine = s.row(user(1), user(1), &text_id(10));
    owner.put(&mut s, 10, b"second", &[HOME]);
    bob.sync(&s);
    bob.restart();
    assert_eq!(bob.try_row(&first), "skipped local_newer");
    owner.restart();
    assert_eq!(owner.try_row(&mine), "skipped local_newer");
    owner.delete(&mut s, 10);
    bob.sync(&s);
    bob.restart();
    assert_eq!(bob.try_row(&first), "skipped local_newer", "deleted stays deleted");
    assert_eq!(bob.sees(10), None);
}

#[test]
fn a_newer_version_that_cannot_be_read_yet_still_ends_the_older_ones() {
    let (mut s, mut owner, mut bob, _) = trio(OPEN);
    let first = s.row(user(2), user(1), &text_id(10));
    s.leave(HOME, user(3));
    owner.reconcile(&mut s, HOME);
    owner.put(&mut s, 10, b"second", &[HOME]);
    let second = s.row(user(2), user(1), &text_id(10));
    let mut fresh = Device::new(&mut s, 2);
    fresh.meet(&s, &[user(1)]);
    assert_eq!(fresh.try_row(&second), "waiting key_missing");
    assert_eq!(fresh.try_row(&first), "skipped local_newer");
    fresh.sync(&s);
    assert_eq!(fresh.sees(10), Some(&b"second"[..]));
    bob.sync(&s);
    assert_eq!(bob.sees(10), Some(&b"second"[..]));
}

#[test]
fn two_versions_with_one_number_are_reported() {
    let (mut s, mut owner, mut bob) = pair();
    let mut phone = Device::new(&mut s, 1);
    phone.sync(&s);
    let mut other = s.clone();
    owner.put(&mut s, 10, b"a", &[HOME]);
    phone.put(&mut other, 10, b"b", &[HOME]);
    bob.sync(&s);
    let row = other.row(user(2), user(1), &text_id(10));
    assert_eq!(bob.try_row(&row), "rejected version_conflict");
    assert_eq!(bob.sees(10), Some(&b"a"[..]));
}

#[test]
fn a_forged_deletion_is_refused() {
    let (mut s, mut owner, mut bob) = pair();
    let good = s.row(user(2), user(1), &text_id(10));
    // The server alone.
    let mut row = good.clone();
    row.deleted_at = Some(NOW);
    row.encrypted_content.clear();
    assert_eq!(bob.try_row(&row), "rejected record_mismatch");
    row.record = None;
    assert_eq!(bob.try_row(&row), "rejected bad_signature");
    // With a member's help.
    let mut carol = mallory(&mut s);
    let hers = carol.vault.seal_delete(&DeleteDraft {
        item: clip(10),
        deleted_at_ms: NOW,
        kind: ItemKind::Text,
        created_at_ms: NOW,
        groups: &[],
    });
    carol.save();
    let entry = hers.unwrap();
    s.push(user(9), &entry).unwrap();
    let mut row = s.row(user(9), user(9), &text_id(10));
    bob.meet(&s, &[user(9)]);
    assert_eq!(bob.try_row(&row), "skipped already_have", "hers, and not his copy");
    row.user_id = text_id(1);
    assert_eq!(bob.try_row(&row), "rejected bad_signature");
    assert_eq!(bob.sees(10), Some(&b"hello"[..]));
    owner.delete(&mut s, 10);
    bob.sync(&s);
    assert_eq!(bob.sees(10), None);
}

#[test]
fn an_item_under_an_id_somebody_else_uses_is_refused() {
    let (mut s, mut owner, mut bob, mut carol) = trio(OPEN);
    let mut elsewhere = s.clone();
    elsewhere.rows.clear();
    let mut twin = Device::new(&mut elsewhere, 3);
    twin.read_chain(&elsewhere, HOME);
    twin.put(&mut elsewhere, 10, b"not hello", &[HOME]);
    let row = elsewhere.row(user(2), user(3), &text_id(10));
    bob.meet(&s, &[user(3)]);
    assert_eq!(bob.try_row(&row), "rejected author_conflict");
    owner.meet(&s, &[user(3)]);
    assert_eq!(owner.try_row(&row), "rejected author_conflict");
    assert_eq!(owner.sees(10), Some(&b"hello"[..]));
    // A device that met the copy first still ends up with its own item.
    let mut phone = Device::new(&mut s, 1);
    phone.read_chain(&s, HOME);
    phone.meet(&s, &[user(3)]);
    assert_eq!(phone.try_row(&row), "applied");
    phone.sync(&s);
    assert_eq!(phone.sees(10), Some(&b"hello"[..]));
    assert_eq!(phone.vault.shown_author(clip(10)), None);
    carol.sync(&s);
}

#[test]
fn removals_need_the_right_signature_and_number() {
    let (mut s, mut owner, mut bob, mut carol) = trio(OPEN);
    let shared = s.row(user(2), user(1), &text_id(10));
    let out = |removal: Option<String>| RemovalOut {
        group_id: to_uuid(&HOME.0),
        client_id: text_id(10),
        entry_type: "clipboard".into(),
        author_id: text_id(1),
        removed_by: text_id(1),
        server_ts: 0,
        removal,
    };
    assert_eq!(name(&bob.take_removal(&out(None))), "rejected unsigned_removal");
    // Signed by a member who is neither the author nor the owner.
    let state = s.groups[&HOME].state.clone().unwrap();
    let code = s.identity(user(1)).code();
    let hers = &carol.vault.keys;
    assert!(sign_group_removal(hers, &state, (user(1), code), clip(10), 99, NOW).is_err());
    let own = GroupState::open(
        &sign_first_list(hers, OPEN, &[], &KeyRing::generate(HOME).unwrap()).unwrap(),
        HOME,
        hers.identity(),
    )
    .unwrap();
    let forged = sign_group_removal(hers, &own, (user(1), code), clip(10), u64::from(u32::MAX), NOW);
    bob.meet(&s, &[user(3)]);
    let forged = out(Some(to_base64(&forged.unwrap())));
    assert_eq!(name(&bob.take_removal(&forged)), "rejected bad_signature");

    // The real thing, then the old share again.
    let entry = owner.put(&mut s, 10, b"hello", &[]);
    let removal = entry.removals.into_values().next();
    let mut elsewhere = out(removal.clone());
    elsewhere.group_id = to_uuid(&WORK.0);
    assert_eq!(name(&bob.take_removal(&elsewhere)), "rejected record_mismatch");
    let mut broken = out(removal.clone());
    broken.removal = broken.removal.as_deref().map(flip);
    assert_eq!(name(&bob.take_removal(&broken)), "rejected bad_signature");
    assert_eq!(name(&bob.take_removal(&out(removal.clone()))), "removed");
    bob.restart();
    assert_eq!(bob.try_row(&shared), "rejected not_shared");
    // A device that sees the removal first refuses the share as well.
    carol.meet(&s, &[user(1)]);
    let mut late = Device::new(&mut s, 2);
    late.read_chain(&s, HOME);
    late.take_removal(&out(removal.clone()));
    assert_eq!(late.try_row(&shared), "rejected not_shared");
    // An old removal does not undo a newer share.
    owner.put(&mut s, 10, b"again", &[HOME]);
    bob.sync(&s);
    let mut fresh = Device::new(&mut s, 2);
    s.removals.clear();
    fresh.sync(&s);
    assert_eq!(name(&fresh.take_removal(&out(removal))), "skipped local_newer");
    assert_eq!(fresh.sees(10), Some(&b"again"[..]));
}

#[test]
fn a_group_that_vanishes_from_an_item_without_a_removal_is_reported() {
    let (s, mut owner, _) = pair();
    let mut row = s.row(user(1), user(1), &text_id(10));
    row.group_ids.clear();
    row.shares.clear();
    let Outcome::Groups { groups, lost_groups, .. } = owner.take(&row) else { panic!() };
    assert_eq!((groups, lost_groups), (vec![], vec![HOME]));
}

// -- People who left ---------------------------------------------------------

#[test]
fn a_former_member_cannot_add_or_change_items() {
    let (mut s, mut owner, mut bob, mut carol) = trio(OPEN);
    carol.put(&mut s, 30, b"before", &[HOME]);
    bob.sync(&s);
    // She prepares these with the key she has, and the server helps her later.
    let mut helped = s.clone();
    carol.put(&mut helped, 30, b"changed", &[HOME]);
    carol.put(&mut helped, 31, b"new", &[HOME]);
    let changed = helped.row(user(2), user(3), &text_id(30));
    let new = helped.row(user(2), user(3), &text_id(31));

    s.leave(HOME, user(3));
    owner.reconcile(&mut s, HOME);
    bob.sync(&s);
    assert_eq!(bob.sees(30), Some(&b"before"[..]), "what she shared stays");
    bob.restart();
    assert_eq!(bob.try_row(&changed), "rejected former_member");
    assert_eq!(bob.try_row(&new), "rejected former_member");
    let old = s.row(user(2), user(3), &text_id(30));
    assert_eq!(bob.try_row(&old), "skipped already_have");

    // A new device cannot tell, and says so.
    let mut fresh = Device::new(&mut s, 2);
    fresh.sync(&s);
    fresh.cursor = 0;
    let mut newest = Device::new(&mut s, 2);
    newest.read_chain(&s, HOME);
    newest.meet(&s, &[user(3)]);
    let Outcome::Applied(item) = newest.take(&new) else { panic!() };
    assert!(item.author_left);
    // It can once it has caught up, and until the owner opens the history.
    assert_eq!(fresh.try_row(&new), "rejected former_member");
    fresh.vault.history_opened(HOME);
    assert_eq!(fresh.try_row(&new), "applied");
    // Her deletion of her own item is still hers to make.
    let gone = carol.delete(&mut helped, 30);
    assert!(gone.shares.is_empty());
    assert_eq!(bob.try_row(&helped.row(user(2), user(3), &text_id(30))), "deleted");
}

#[test]
fn a_departure_during_a_pull_is_not_settled_by_it() {
    let (mut s, mut owner, mut bob, mut carol) = trio(OPEN);
    let token = bob.vault.pull_started();
    carol.put(&mut s, 30, b"just in time", &[HOME]);
    s.leave(HOME, user(3));
    owner.reconcile(&mut s, HOME);
    bob.read_chain(&s, HOME);
    bob.meet(&s, &[user(3)]);
    bob.vault.pull_finished(token);
    assert_eq!(bob.try_row(&s.row(user(2), user(3), &text_id(30))), "applied");
}

#[test]
fn a_share_under_a_key_the_former_member_never_had_is_refused() {
    let (mut s, mut owner, _, carol) = trio(OPEN);
    s.leave(HOME, user(3));
    owner.reconcile(&mut s, HOME);
    // Someone gave her key 2 afterwards.
    let ring = owner.vault.groups[&HOME].ring.as_ref().unwrap().starting_at(1).unwrap();
    let mut state = None;
    for list in &s.groups[&HOME].lists {
        state = Some(from_base64(list).unwrap());
    }
    let state = GroupState::open(&state.unwrap(), HOME, owner.vault.keys.identity()).unwrap();
    let key = ContentKey::generate().unwrap();
    // The library refuses to make it, so the check on reading is what is tested
    // with a list of her own that names the same key.
    let made = share_to_group(&carol.vault.keys, &state, &ring, clip(32), &key, 1);
    assert_eq!(made, Err(Error::NotMember));
    let hers = GroupSettings { ..OPEN };
    let first = sign_first_list(&carol.vault.keys, hers, &[], &KeyRing::generate(HOME).unwrap());
    let mut her_state =
        GroupState::open(&first.unwrap(), HOME, carol.vault.keys.identity()).unwrap();
    let next = sign_next_list(&carol.vault.keys, &her_state, hers, &[], &ring).unwrap();
    her_state.advance(&next, carol.vault.keys.identity()).unwrap();
    let share = share_to_group(&carol.vault.keys, &her_state, &ring, clip(32), &key, 1).unwrap();
    let draft = ItemDraft {
        item: clip(32),
        kind: ItemKind::Text,
        created_at_ms: NOW,
        updated_at_ms: NOW,
        base_version: 0,
        pinned: false,
        blob: None,
    };
    let sealed = seal_item(&carol.vault.keys, &key, &draft, b"x", b"").unwrap();
    let row = SyncEntryOut {
        client_id: text_id(32),
        user_id: text_id(3),
        entry_type: "clipboard".into(),
        kind: Some("text".into()),
        encrypted_content: to_base64(&sealed.content),
        encrypted_metadata: Some(to_base64(&sealed.metadata)),
        created_at: NOW,
        updated_at: NOW,
        server_ts: 1,
        deleted_at: None,
        pinned: false,
        group_ids: vec![to_uuid(&HOME.0)],
        wrapped_keys: "{}".into(),
        blob_key: None,
        blob_size: None,
        trace_id: None,
        format: 3,
        version: 1,
        record: Some(to_base64(&sealed.record)),
        shares: [(to_uuid(&HOME.0), to_base64(&share))].into(),
    };
    let mut fresh = Device::new(&mut s, 2);
    fresh.read_chain(&s, HOME);
    fresh.meet(&s, &[user(3)]);
    assert_eq!(fresh.try_row(&row), "rejected former_member");
}

#[test]
fn an_item_by_someone_never_listed_is_not_shown() {
    let (mut s, mut owner, mut bob) = pair();
    let mut dave = Device::new(&mut s, 4);
    owner.meet(&s, &[user(4)]);
    let admission = owner.vault.admit(HOME, user(4), NOW).unwrap();
    let mut helped = s.clone();
    helped.join(HOME, user(1), user(4), &admission).unwrap();
    dave.sync(&helped);
    dave.put(&mut helped, 33, b"x", &[HOME]);
    // Bob is not shown the approval.
    let row = helped.row(user(2), user(4), &text_id(33));
    assert_eq!(bob.try_row(&row), "waiting unknown_author");
    bob.meet(&s, &[user(4)]);
    assert_eq!(bob.try_row(&row), "waiting not_a_member");
    bob.sync(&helped);
    assert_eq!(bob.sees(33), Some(&b"x"[..]));
}

// -- Comments ----------------------------------------------------------------

#[test]
fn comments_cannot_be_moved_forged_or_added_after_leaving() {
    let (mut s, mut owner, mut bob, mut carol) = trio(OPEN);
    owner.put(&mut s, 11, b"other", &[HOME]);
    for d in [&mut bob, &mut carol] {
        d.sync(&s);
    }
    let id = CommentId([7; 16]);
    let body = carol.vault.seal_comment(HOME, user(1), clip(10), id, NOW, b"hm").unwrap();
    s.comment(HOME, user(3), &body).unwrap();
    let good = s.comments[0].clone();
    let code = |c: &CommentOut| bob.vault.open_comment(c).err().map(Reason::code);
    assert_eq!(code(&good), Some("unknown_author"));
    bob.meet(&s, &[user(3)]);
    let code = |b: &Device, c: &CommentOut| b.vault.open_comment(c).err().map(Reason::code);
    assert_eq!(code(&bob, &good), None);
    let cases = [
        ("item", CommentOut { client_id: text_id(11), ..good.clone() }, "record_mismatch"),
        ("id", CommentOut { id: text_id(8), ..good.clone() }, "record_mismatch"),
        ("author", CommentOut { author_id: text_id(1), ..good.clone() }, "bad_signature"),
        ("body", CommentOut { encrypted_body: flip(&good.encrypted_body), ..good.clone() }, "bad_signature"),
        ("format", CommentOut { format: 2, ..good.clone() }, "old_format"),
        ("unknown item", CommentOut { client_id: text_id(77), ..good.clone() }, "not_shared"),
    ];
    for (what, c, expected) in cases {
        assert_eq!(code(&bob, &c), Some(expected), "{what}");
    }
    s.leave(HOME, user(3));
    owner.reconcile(&mut s, HOME);
    bob.sync(&s);
    assert!(bob.vault.open_comment(&good).unwrap().author_left);
}

// -- Going back to v2 --------------------------------------------------------

#[test]
fn format_2_is_refused_for_a_moved_account_and_a_moved_item() {
    let (mut s, mut owner, mut bob) = pair();
    let mut row = s.row(user(1), user(1), &text_id(10));
    (row.format, row.record, row.version) = (2, None, 0);
    row.shares.clear();
    assert_eq!(owner.try_row(&row), "rejected old_format");
    assert_eq!(bob.try_row(&row), "rejected old_format");
    row.client_id = text_id(40);
    assert_eq!(owner.try_row(&row), "format2");
    let marker = owner.vault.marker(NOW).unwrap();
    s.put_marker(user(1), marker);
    assert!(owner.vault.check_account(&s.account(user(1))).unwrap().moved);
    owner.save();
    owner.restart();
    assert_eq!(owner.try_row(&row), "rejected old_format");
    // Hiding the marker is noticed, a changed one is not believed.
    let mut account = s.account(user(1));
    let real = account.marker.take().unwrap();
    assert_eq!(owner.vault.check_account(&account).unwrap_err().code(), "downgrade");
    account.marker = Some(flip(&real));
    assert_eq!(owner.vault.check_account(&account).unwrap_err().code(), "decrypt_failed");
    assert_eq!(bob.try_row(&row), "format2", "nothing is known about her other items");
}

// -- One more for each check that another check could hide -------------------

/// A group of `keys`' own making, under HOME's id, whose ring the real members
/// do not have.
fn own_group(keys: &AccountKeys) -> (GroupState, KeyRing) {
    let ring = KeyRing::generate(HOME).unwrap();
    let list = sign_first_list(keys, OPEN, &[], &ring).unwrap();
    (GroupState::open(&list, HOME, keys.identity()).unwrap(), ring)
}

fn held_item(d: &Device, author: u8, n: u8) -> VerifiedItem {
    let held = &d.vault.items[&(clip(n), user(author))];
    let author = AccountKeys::derive(&[author; 32], user(author)).unwrap();
    VerifiedItem::verify(&held.record, author.identity()).unwrap()
}

#[test]
fn a_share_of_another_item_does_not_count_as_this_ones() {
    let (mut s, mut owner, _) = pair();
    owner.put(&mut s, 11, b"other", &[HOME]);
    let mut mine = s.row(user(1), user(1), &text_id(10));
    mine.shares = s.row(user(1), user(1), &text_id(11)).shares;
    assert_eq!(Device::new(&mut s, 1).try_row(&mine), "rejected record_mismatch");
}

#[test]
fn things_signed_by_a_new_identity_wait_for_the_user() {
    let (mut s, mut owner, _) = pair();
    let fake = swap_identity(&mut s, 2);
    let mut row = s.row(user(1), user(1), &text_id(10));
    let draft = ItemDraft {
        item: clip(50),
        kind: ItemKind::Text,
        created_at_ms: NOW,
        updated_at_ms: NOW,
        base_version: 0,
        pinned: false,
        blob: None,
    };
    let sealed = seal_item(&fake, &ContentKey::generate().unwrap(), &draft, b"x", b"").unwrap();
    (row.client_id, row.user_id) = (text_id(50), text_id(2));
    row.record = Some(to_base64(&sealed.record));
    assert_eq!(owner.try_row(&row), "waiting identity_changed");

    let (state, ring) = own_group(&fake);
    let on = held_item(&owner, 1, 10);
    let id = CommentId([1; 16]);
    let body = seal_comment(&fake, &state, &ring, &on, id, NOW, b"hi").unwrap();
    let comment = comment_out(&body, id, 2);
    assert_eq!(owner.vault.open_comment(&comment).err().map(Reason::code), Some("identity_changed"));
}

fn comment_out(body: &[u8], id: CommentId, author: u8) -> CommentOut {
    CommentOut {
        id: to_uuid(&id.0),
        group_id: to_uuid(&HOME.0),
        client_id: text_id(10),
        entry_type: "clipboard".into(),
        author_id: text_id(author),
        encrypted_body: to_base64(body),
        format: 3,
        created_at: 1,
    }
}

/// Accepting the owner's new identity does not let the server start the group
/// over with a list of its own.
#[test]
fn a_group_does_not_start_again_under_a_new_owner_identity() {
    let (mut s, _, mut bob) = pair();
    let fake = swap_identity(&mut s, 1);
    bob.meet(&s, &[user(1)]);
    let view = bob.vault.person(user(1));
    bob.vault.accept_change(user(1), view.pinned.unwrap(), view.offered.unwrap(), NOW).unwrap();
    bob.save();
    let ring = KeyRing::generate(HOME).unwrap();
    let list = sign_first_list(&fake, OPEN, &[Member::new(&s.identity(user(2)))], &ring).unwrap();
    let chain = ChainOut {
        lists: vec![to_base64(&list)],
        next_after: None,
        ring_wrap: None,
        approvals: vec![],
        waiting: vec![],
    };
    for _ in 0..2 {
        let report = bob.vault.apply_chain(HOME, user(1), &chain).unwrap();
        assert!(matches!(report.key, KeyStatus::Rejected(_)), "{report:?}");
        assert!(!report.list_changed);
        bob.restart();
    }
}

#[test]
fn only_those_who_may_act_on_a_group_try_to() {
    let (mut s, _, mut bob) = pair();
    let mut dave = Device::new(&mut s, 4);
    bob.meet(&s, &[user(4)]);
    let admission = bob.vault.admit(HOME, user(4), NOW).unwrap();
    s.join(HOME, user(2), user(4), &admission).unwrap();
    dave.sync(&s);
    dave.meet(&s, &[user(2)]);
    // Let in, but not listed: the server would refuse his wraps.
    assert_eq!(dave.vault.fill_gaps(HOME, &[user(2)]).unwrap().body, None);
    let facts = GroupFacts { members: vec![user(1), user(2)], ..Default::default() };
    assert_eq!(bob.vault.plan_list(HOME, &facts).err().unwrap().code(), "not_owner");
}

#[test]
fn settings_that_vanish_are_noticed() {
    let mut s = Server::default();
    let mut a = Device::new(&mut s, 1);
    let sealed = a.vault.seal_settings(b"{}").unwrap();
    a.vault.open_settings(&SettingsOut { settings: Some(sealed.settings), revision: 1 }).unwrap();
    let gone = SettingsOut { settings: None, revision: 0 };
    assert_eq!(a.vault.open_settings(&gone).unwrap_err().code(), "rollback");
}

#[test]
fn a_comment_needs_a_member_and_an_item_that_is_there() {
    let (mut s, mut owner, mut bob, carol) = trio(OPEN);
    owner.start_group(&mut s, WORK, &[2], OPEN);
    bob.sync(&s);
    let id = CommentId([7; 16]);
    let code = |b: &Device, c: &CommentOut| b.vault.open_comment(c).err().map(Reason::code);

    // By someone let in, whose approval this device was not shown.
    let mut dave = Device::new(&mut s, 4);
    owner.meet(&s, &[user(4)]);
    let admission = owner.vault.admit(HOME, user(4), NOW).unwrap();
    let mut helped = s.clone();
    helped.join(HOME, user(1), user(4), &admission).unwrap();
    dave.sync(&helped);
    let body = dave.vault.seal_comment(HOME, user(1), clip(10), id, NOW, b"hi").unwrap();
    bob.meet(&s, &[user(3), user(4)]);
    let by_dave = comment_out(&from_base64(&body.encrypted_body).unwrap(), id, 4);
    assert_eq!(code(&bob, &by_dave), Some("not_a_member"));

    // By someone who left, under the key that came after.
    let on = held_item(&bob, 1, 10);
    s.leave(HOME, user(3));
    owner.reconcile(&mut s, HOME);
    bob.sync(&s);
    let ring = owner.vault.groups[&HOME].ring.as_ref().unwrap().starting_at(1).unwrap();
    let (mut state, _) = own_group(&carol.vault.keys);
    let next = sign_next_list(&carol.vault.keys, &state, OPEN, &[], &ring).unwrap();
    state.advance(&next, carol.vault.keys.identity()).unwrap();
    let body = seal_comment(&carol.vault.keys, &state, &ring, &on, id, NOW, b"hi").unwrap();
    assert_eq!(code(&bob, &comment_out(&body, id, 3)), Some("former_member"));

    // On an item that is not in that group, and on a deleted one.
    let body = owner.vault.seal_comment(HOME, user(1), clip(10), id, NOW, b"hi").unwrap();
    let good = comment_out(&from_base64(&body.encrypted_body).unwrap(), id, 1);
    assert_eq!(code(&bob, &good), None);
    let moved = CommentOut { group_id: to_uuid(&WORK.0), ..good.clone() };
    assert_eq!(code(&bob, &moved), Some("not_shared"));
    owner.delete(&mut s, 10);
    bob.sync(&s);
    assert_eq!(code(&bob, &good), Some("not_shared"));
}
