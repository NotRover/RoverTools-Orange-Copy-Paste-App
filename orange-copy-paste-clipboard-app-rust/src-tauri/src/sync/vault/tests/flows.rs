//! What has to work when everyone is honest.

use super::*;

#[test]
fn an_item_reaches_a_member_and_survives_a_restart() {
    let (mut s, mut owner, mut bob) = pair();
    // Offline after a restart: the saved, sealed wrap gives the Group Key back.
    bob.restart();
    owner.restart();
    assert_eq!(bob.vault.group_ready(HOME), Ok(()));
    owner.put(&mut s, 11, b"later", &[HOME]);
    bob.sync(&s);
    assert_eq!(bob.sees(11), Some(&b"later"[..]));
    // Nothing new: nothing to do.
    let row = s.row(user(2), user(1), &text_id(11));
    assert_eq!(bob.try_row(&row), "skipped already_have");
}

#[test]
fn one_item_changes_one_saved_row() {
    let (_, mut owner, _) = pair();
    let entry = owner.seal(12, b"x", &[HOME]).entry;
    owner.vault.pushed(&entry).unwrap();
    let keys: Vec<_> = owner.vault.take_changes().unwrap().into_iter().map(|c| c.key).collect();
    assert_eq!(keys, [format!("item/clipboard/{}/{}", text_id(12), text_id(1))]);
    assert_eq!(owner.vault.take_changes().unwrap(), []);
    let all = serde_json::to_string(&owner.saved).unwrap();
    assert!(!all.contains(&to_base64(b"hello")) && !all.contains("hello"));
}

#[test]
fn damaged_or_foreign_state_is_an_error_and_not_a_fresh_start() {
    let (_, owner, _) = pair();
    let open = |umk: u8, saved: &SavedState| Vault::open(&[umk; 32], user(1), saved).err();
    assert_eq!(open(1, &owner.saved), None);
    // The master key was reset: another identity.
    assert_eq!(open(9, &owner.saved), Some(VaultError::OtherAccount));
    for key in owner.saved.0.keys() {
        let mut broken = owner.saved.clone();
        broken.0.insert(key.clone(), "{}".into());
        assert_eq!(open(1, &broken), Some(VaultError::BadState), "{key}");
    }
    let mut lost = owner.saved.clone();
    lost.0.remove("meta");
    assert_eq!(open(1, &lost), Some(VaultError::BadState));
    let mut newer = owner.saved.clone();
    let meta = newer.0["meta"].replace("\"version\":1", "\"version\":2");
    newer.0.insert("meta".into(), meta);
    assert_eq!(open(1, &newer), Some(VaultError::NewerState));
}

#[test]
fn a_lost_answer_is_retried_with_the_same_entry() {
    let (mut s, mut owner, _) = pair();
    let entry = owner.seal(10, b"edited", &[HOME]).entry;
    // The outbox keeps it as text, over a restart.
    let kept = serde_json::to_string(&entry).unwrap();
    assert_eq!(s.push(user(1), &entry), Ok(Pushed::Accepted));
    owner.restart();
    let again: PushEntry = serde_json::from_str(&kept).unwrap();
    assert_eq!(s.push(user(1), &again), Ok(Pushed::Accepted));
    owner.accepted(&again);
    owner.accepted(&again);
    let newer = owner.put(&mut s, 10, b"and on", &[HOME]);
    // An answer that comes very late does not undo what followed.
    owner.accepted(&again);
    assert_eq!(owner.try_row(&s.row(user(1), user(1), &text_id(10))), "skipped already_have");
    assert_eq!(newer.record, s.row(user(1), user(1), &text_id(10)).record);
    assert_eq!(s.row(user(1), user(1), &text_id(10)).version, 3);
}

#[test]
fn the_second_of_two_edits_is_told_and_can_merge() {
    let (mut s, mut laptop, _) = pair();
    let mut phone = Device::new(&mut s, 1);
    phone.sync(&s);
    laptop.put(&mut s, 10, b"from laptop", &[HOME]);
    let entry = phone.seal(10, b"from phone", &[HOME]).entry;
    let Pushed::Refused("newer_version", Some(current)) = s.push(user(1), &entry).unwrap() else {
        panic!()
    };
    assert_eq!(phone.try_row(&current), "applied");
    assert_eq!(phone.sees(10), Some(&b"from laptop"[..]));
    phone.put(&mut s, 10, b"merged", &[HOME]);
    laptop.sync(&s);
    assert_eq!(laptop.sees(10), Some(&b"merged"[..]));
}

#[test]
fn an_item_taken_out_of_a_group_is_unreadable_there_when_edited() {
    let (mut s, mut owner, mut bob) = pair();
    let old = s.row(user(2), user(1), &text_id(10));
    let entry = owner.put(&mut s, 10, b"hello", &[]);
    assert_eq!(entry.removals.len(), 1);
    owner.put(&mut s, 10, b"private now", &[]);
    let out: Vec<_> = bob.sync(&s).iter().map(name).collect();
    assert_eq!(out, ["removed"]);
    assert_eq!(bob.sees(10), None);
    // Even with the server's help and the share he used to have.
    let mut row = s.row(user(1), user(1), &text_id(10));
    row.shares = old.shares;
    row.group_ids = old.group_ids;
    assert_eq!(bob.try_row(&row), "rejected record_mismatch");
    // Shared again, he gets the current version.
    owner.put(&mut s, 10, b"back", &[HOME]);
    bob.sync(&s);
    assert_eq!(bob.sees(10), Some(&b"back"[..]));
}

#[test]
fn a_new_device_of_the_author_can_share_past_a_removal_it_never_saw() {
    let (mut s, mut owner, mut bob) = pair();
    owner.put(&mut s, 10, b"hello", &[]);
    bob.sync(&s);
    s.removals.clear(); // 90 days later
    let mut phone = Device::new(&mut s, 1);
    phone.now = owner.now;
    phone.sync(&s);
    phone.put(&mut s, 10, b"again", &[HOME]);
    bob.sync(&s);
    assert_eq!(bob.sees(10), Some(&b"again"[..]));
}

/// When `n` was shared into the group, as the device tells the app.
fn shared_at(d: &Device, n: u8) -> u64 {
    d.vault.share_times()[&(clip(n), HOME)]
}

#[test]
fn an_edit_keeps_the_time_an_item_was_shared_and_sharing_again_does_not() {
    let (mut s, mut owner, mut bob) = pair();
    let first = owner.now;
    assert_eq!((shared_at(&owner, 10), shared_at(&bob, 10)), (first, first));

    owner.put(&mut s, 10, b"edited", &[HOME]);
    bob.sync(&s);
    assert_eq!((shared_at(&owner, 10), shared_at(&bob, 10)), (first, first));
    bob.restart();
    assert_eq!(shared_at(&bob, 10), first);

    // Taken out, its place is still known, for the line that says so.
    owner.put(&mut s, 10, b"edited", &[]);
    bob.sync(&s);
    assert_eq!((shared_at(&owner, 10), shared_at(&bob, 10)), (first, first));

    owner.put(&mut s, 10, b"edited", &[HOME]);
    bob.sync(&s);
    assert!(owner.now > first);
    assert_eq!((shared_at(&owner, 10), shared_at(&bob, 10)), (owner.now, owner.now));
}

#[test]
fn an_item_sealed_again_by_the_move_keeps_its_old_time() {
    let (mut s, mut owner, mut bob) = pair();
    let mut draft = owner.draft(11, b"old", &[HOME]);
    (draft.created_at_ms, draft.updated_at_ms) = (1_000, 5_000);
    let entry = owner.vault.seal(&draft, NOW).unwrap().entry;
    assert_eq!(s.push(user(1), &entry), Ok(Pushed::Accepted));
    owner.accepted(&entry);
    bob.sync(&s);
    assert_eq!((shared_at(&owner, 11), shared_at(&bob, 11)), (5_000, 5_000));
}

#[test]
fn rows_saved_before_the_time_was_kept_get_it_from_the_record() {
    let (_, _, mut bob) = pair();
    let at = shared_at(&bob, 10);
    let field = format!("\"shared_at\":{at},");
    let with: Vec<_> = bob.saved.0.values_mut().filter(|row| row.contains(&field)).collect();
    assert_eq!(with.len(), 1);
    for row in with {
        *row = row.replace(&field, "");
    }
    bob.restart();
    assert_eq!(shared_at(&bob, 10), at);
}

#[test]
fn a_departure_brings_a_new_key_and_old_items_stay_readable() {
    let (mut s, mut owner, mut bob, mut carol) = trio(OPEN);
    s.leave(HOME, user(3));
    assert!(owner.reconcile(&mut s, HOME));
    assert_eq!(s.groups[&HOME].state.as_ref().unwrap().key_number(), 2);
    owner.put(&mut s, 11, b"without carol", &[HOME]);
    bob.sync(&s);
    assert_eq!(bob.sees(11), Some(&b"without carol"[..]));
    // Bob's next run has only what the server kept for him, old keys included.
    bob.restart();
    let mut fresh_bob = Device::new(&mut s, 2);
    fresh_bob.sync(&s);
    assert_eq!(fresh_bob.sees(10), Some(&b"hello"[..]));
    // Carol gets the row from a helpful server, and has no key for it.
    let row = s.row(user(2), user(1), &text_id(11));
    assert_eq!(carol.try_row(&row), "waiting key_missing");
    // Settled: the request does not cause another key.
    assert!(!owner.reconcile(&mut s, HOME));
}

#[test]
fn nothing_is_shared_under_a_key_that_is_being_replaced() {
    let (mut s, mut owner, _, _) = trio(OPEN);
    s.leave(HOME, user(3));
    let ListPlan::Publish(p) = owner.plan(&s, HOME, None) else { panic!() };
    assert!(p.new_key);
    // Before the server took the list, and after a restart too.
    for _ in 0..2 {
        assert_eq!(owner.vault.group_ready(HOME), Err(Error::RemovalNeedsNewKey));
        let push = owner.seal(20, b"x", &[HOME]);
        assert_eq!(push.waiting, [(HOME, Error::RemovalNeedsNewKey)]);
        assert!(push.entry.shares.is_empty());
        // An item that is in the group already stays queued, and in the group.
        let draft = owner.draft(10, b"edit", &[HOME]);
        let refused = owner.vault.seal(&draft, NOW).unwrap_err();
        assert_eq!(refused, VaultError::GroupNotReady(vec![HOME]));
        owner.restart();
    }
    owner.reconcile(&mut s, HOME);
    let share = owner.seal(20, b"x", &[HOME]).entry.shares.into_values().next().unwrap();
    assert_eq!(from_base64(&share).unwrap()[66..70], [0, 0, 0, 2]);
}

#[test]
fn a_departure_nobody_listed_still_brings_a_new_key() {
    // Dave was let in by Bob and left again before the owner's app ever ran.
    let (mut s, mut owner, mut bob) = pair();
    Device::new(&mut s, 4);
    bob.meet(&s, &[user(4)]);
    let admission = bob.vault.admit(HOME, user(4), NOW).unwrap();
    s.join(HOME, user(2), user(4), &admission).unwrap();
    s.leave(HOME, user(4));
    assert!(owner.reconcile(&mut s, HOME));
    assert_eq!(s.groups[&HOME].state.as_ref().unwrap().key_number(), 2);
    assert!(!owner.reconcile(&mut s, HOME), "one request, one key");
}

#[test]
fn a_member_lets_someone_in_and_the_owner_lists_them_later() {
    let (mut s, mut owner, mut bob) = pair();
    let mut dave = Device::new(&mut s, 4);
    bob.meet(&s, &[user(4)]);
    let admission = bob.vault.admit(HOME, user(4), NOW).unwrap();
    s.join(HOME, user(2), user(4), &admission).unwrap();
    dave.sync(&s);
    assert_eq!(dave.sees(10), Some(&b"hello"[..]));
    dave.put(&mut s, 13, b"hi", &[HOME]);
    bob.sync(&s);
    assert_eq!(bob.sees(13), Some(&b"hi"[..]));
    assert!(owner.reconcile(&mut s, HOME));
    let state = s.groups[&HOME].state.as_ref().unwrap();
    assert_eq!((state.key_number(), state.revision(), state.members().count()), (1, 2, 3));
    assert!(!owner.reconcile(&mut s, HOME));
    dave.sync(&s);
    assert_eq!(dave.vault.group_ready(HOME), Ok(()));
    // Nothing is kept of approvals once their key is gone.
    s.join(HOME, user(2), user(4), &admission).unwrap();
    bob.sync(&s);
    s.leave(HOME, user(4));
    owner.reconcile(&mut s, HOME);
    bob.sync(&s);
    assert!(bob.vault.groups[&HOME].approvals.is_empty());
}

#[test]
fn an_invite_answered_after_a_key_change_still_counts() {
    let (mut s, mut owner, _, _) = trio(OPEN);
    let mut dave = Device::new(&mut s, 4);
    owner.meet(&s, &[user(4)]);
    owner.vault.admit(HOME, user(4), NOW).unwrap();
    owner.save();
    s.leave(HOME, user(3));
    owner.reconcile(&mut s, HOME);
    // The server drops an admission for the old key, and Dave is just a member.
    s.groups.get_mut(&HOME).unwrap().members.insert(user(4), Default::default());
    owner.restart();
    assert!(owner.reconcile(&mut s, HOME));
    dave.sync(&s);
    assert_eq!(dave.vault.group_ready(HOME), Ok(()));
}

#[test]
fn history_is_withheld_from_newcomers_only() {
    let (mut s, mut owner, mut bob, _) = trio(NO_HISTORY);
    s.leave(HOME, user(3));
    owner.reconcile(&mut s, HOME);
    owner.put(&mut s, 11, b"second key", &[HOME]);
    let mut dave = Device::new(&mut s, 4);
    bob.sync(&s);
    bob.meet(&s, &[user(4)]);
    let admission = bob.vault.admit(HOME, user(4), NOW).unwrap();
    s.join(HOME, user(2), user(4), &admission).unwrap();
    let out: Vec<_> = dave.sync(&s).iter().map(name).collect();
    assert_eq!(out, ["rejected key_missing", "applied"]);
    // The next key: Bob keeps his history, Dave gets no more than he had.
    owner.reconcile(&mut s, HOME);
    s.leave(HOME, user(4));
    owner.reconcile(&mut s, HOME);
    let mut fresh_bob = Device::new(&mut s, 2);
    fresh_bob.sync(&s);
    assert_eq!(fresh_bob.sees(10), Some(&b"hello"[..]));
}

#[test]
fn a_member_who_got_no_wrap_is_helped_by_another() {
    let (mut s, _, mut bob, _) = trio(OPEN);
    let m = s.groups.get_mut(&HOME).unwrap().members.get_mut(&user(3)).unwrap();
    (m.ring_wrap, m.ring_key) = (None, 0);
    let mut carol = Device::new(&mut s, 3);
    let report = carol.read_chain(&s, HOME);
    assert_eq!((report.key, report.waiting), (KeyStatus::Waiting, vec![user(3)]));
    bob.reconcile(&mut s, HOME);
    assert_eq!(carol.read_chain(&s, HOME).key, KeyStatus::Arrived);
}

#[test]
fn a_member_with_less_history_does_not_fill_a_gap() {
    let (mut s, mut owner, mut bob, _) = trio(NO_HISTORY);
    s.leave(HOME, user(3));
    owner.reconcile(&mut s, HOME);
    let mut dave = Device::new(&mut s, 4);
    owner.meet(&s, &[user(4)]);
    let admission = owner.vault.admit(HOME, user(4), NOW).unwrap();
    s.join(HOME, user(1), user(4), &admission).unwrap();
    owner.reconcile(&mut s, HOME);
    dave.sync(&s);
    let bob_row = s.groups.get_mut(&HOME).unwrap().members.get_mut(&user(2)).unwrap();
    bob_row.ring_key = 1;
    dave.reconcile(&mut s, HOME);
    assert_eq!(s.groups[&HOME].members[&user(2)].ring_key, 1, "Dave's ring starts at key 2");
    owner.reconcile(&mut s, HOME);
    assert_eq!(s.groups[&HOME].members[&user(2)].ring_key, 2);
    bob.sync(&s);
    bob.restart();
    assert_eq!(bob.vault.group_ready(HOME), Ok(()));
}

#[test]
fn two_owner_devices_change_the_key_at_once() {
    let (mut s, mut laptop, _, _) = trio(OPEN);
    let mut phone = Device::new(&mut s, 1);
    phone.sync(&s);
    s.leave(HOME, user(3));
    let ListPlan::Publish(a) = laptop.plan(&s, HOME, None) else { panic!() };
    let ListPlan::Publish(b) = phone.plan(&s, HOME, None) else { panic!() };
    assert_eq!(s.publish(HOME, user(1), &a.body), Ok(()));
    assert_eq!(s.publish(HOME, user(1), &b.body), Err("list_changed"));
    // The laptop's answer got lost: it reads its own list back.
    drop(a);
    laptop.restart();
    for d in [&mut laptop, &mut phone] {
        assert_eq!(d.read_chain(&s, HOME).key, KeyStatus::Arrived);
        assert_eq!(d.vault.group_ready(HOME), Ok(()));
    }
    // Neither makes a key of its own on top, except once for a request it cannot
    // tell has been answered.
    let ListPlan::Publish(p) = phone.plan(&s, HOME, None) else { panic!() };
    assert!(p.new_key);
    s.publish(HOME, user(1), &p.body).unwrap();
    phone.vault.list_published(*p).unwrap();
    assert!(matches!(phone.plan(&s, HOME, None), ListPlan::UpToDate { .. }));
}

#[test]
fn changed_settings_make_a_list_but_no_key() {
    let (mut s, mut owner, mut bob) = pair();
    let closed = GroupSettings { approval: ApprovalPolicy::OwnerOnly, share_history: false };
    assert!(owner.reconcile_with(&mut s, HOME, Some(closed)));
    bob.sync(&s);
    assert_eq!(bob.vault.group_settings(HOME), Some(closed));
    assert_eq!(s.groups[&HOME].state.as_ref().unwrap().key_number(), 1);
    Device::new(&mut s, 4);
    bob.meet(&s, &[user(4)]);
    let refused = bob.vault.admit(HOME, user(4), NOW).unwrap_err();
    assert_eq!(refused.code(), "not_allowed_to_approve");
}

#[test]
fn a_wanted_group_without_a_key_waits_and_does_not_hold_the_item_up() {
    let (mut s, mut owner, mut bob) = pair();
    s.new_group(WORK, user(1), &[user(2)]);
    let push = bob.seal(14, b"both", &[HOME, WORK]);
    assert_eq!(push.waiting, [(WORK, Error::MissingKey)]);
    s.push(user(2), &push.entry).unwrap();
    bob.accepted(&push.entry);
    owner.vault.allow_member(WORK, user(2));
    assert!(owner.reconcile_with(&mut s, WORK, Some(OPEN)));
    assert_eq!(bob.read_chain(&s, WORK).key, KeyStatus::Arrived);
    let entry = bob.put(&mut s, 14, b"both", &[HOME, WORK]);
    assert_eq!(entry.shares.len(), 2);
}

#[test]
fn a_file_is_sealed_once_and_again_only_when_it_must_be() {
    let (mut s, mut owner, mut bob) = pair();
    let file = owner.vault.seal_file(clip(15), b"picture").unwrap();
    let mut draft = owner.draft(15, b"", &[HOME]);
    draft.kind = ItemKind::Image;
    draft.file = FilePart::New { file: &file, blob_key: "k1" };
    let send = |d: &mut Device, s: &mut Server, draft: &Draft| {
        let entry = d.vault.seal(draft, d.now).unwrap().entry;
        assert_eq!(s.push(user(1), &entry), Ok(Pushed::Accepted));
        d.accepted(&entry);
        entry
    };
    let first = send(&mut owner, &mut s, &draft);
    // This device made the key and nobody lost it: new metadata may go under it.
    draft.file = FilePart::Keep;
    draft.metadata = b"new label";
    let second = send(&mut owner, &mut s, &draft);
    assert_eq!((&second.blob_key, &second.shares), (&first.blob_key, &first.shares));
    bob.sync(&s);
    bob.restart();
    assert_eq!(*bob.vault.open_file(clip(15), user(1), file.bytes()).unwrap(), b"picture");
    assert_eq!(*owner.vault.open_file(clip(15), user(1), file.bytes()).unwrap(), b"picture");
    let wrong = bob.vault.open_file(clip(15), user(1), b"something else").unwrap_err();
    assert_eq!(wrong.code(), "content_mismatch");

    // Leaving a group and changing the metadata at once: Bob still has the key.
    let elsewhere = Draft { groups: &[], metadata: b"secret", file: FilePart::Keep, ..draft };
    assert_eq!(owner.vault.seal(&elsewhere, NOW).unwrap_err(), VaultError::NeedsFile);
    // A file is bound to its item.
    let other = Draft { item: clip(19), file: FilePart::New { file: &file, blob_key: "k" }, ..draft };
    assert_eq!(owner.vault.seal(&other, NOW).unwrap_err().code(), "wrong_item");

    // Another device cannot know who has had the key. A pin is fine, no more.
    let mut phone = Device::new(&mut s, 1);
    phone.sync(&s);
    phone.now = owner.now;
    draft.pinned = true;
    assert_eq!(phone.vault.seal(&draft, NOW).unwrap_err(), VaultError::NeedsFile);
    draft.only_pin_or_groups = true;
    assert_eq!(send(&mut phone, &mut s, &draft).shares, first.shares);

    // Once the group is gone, Bob knows the key: metadata needs a new one.
    owner.sync(&s);
    draft.groups = &[];
    let gone = send(&mut owner, &mut s, &draft);
    assert_eq!(gone.blob_key, first.blob_key);
    draft.only_pin_or_groups = false;
    draft.metadata = b"secret label";
    assert_eq!(owner.vault.seal(&draft, NOW).unwrap_err(), VaultError::NeedsFile);
    let file = owner.vault.seal_file(clip(15), b"picture").unwrap();
    draft.file = FilePart::New { file: &file, blob_key: "k2" };
    send(&mut owner, &mut s, &draft);
}

#[test]
fn a_departure_ends_the_reuse_of_a_file_key() {
    let (mut s, mut owner, _, _) = trio(OPEN);
    let file = owner.vault.seal_file(clip(15), b"picture").unwrap();
    let mut draft = owner.draft(15, b"", &[HOME]);
    draft.kind = ItemKind::Image;
    draft.file = FilePart::New { file: &file, blob_key: "k1" };
    let entry = owner.vault.seal(&draft, NOW).unwrap().entry;
    s.push(user(1), &entry).unwrap();
    owner.accepted(&entry);
    draft.file = FilePart::Keep;
    assert!(owner.vault.seal(&draft, NOW).is_ok());
    s.leave(HOME, user(3));
    owner.reconcile(&mut s, HOME);
    assert_eq!(owner.vault.seal(&draft, NOW).unwrap_err(), VaultError::NeedsFile);
}

#[test]
fn a_deletion_reaches_members_and_the_id_can_be_used_again() {
    let (mut s, mut owner, mut bob) = pair();
    let entry = owner.delete(&mut s, 10);
    assert_eq!(entry.group_ids.len(), 1);
    bob.sync(&s);
    assert_eq!(bob.sees(10), None);
    owner.put(&mut s, 10, b"revived", &[HOME]);
    bob.sync(&s);
    assert_eq!(bob.sees(10), Some(&b"revived"[..]));
}

#[test]
fn hiding_someone_elses_item_stays_on_ones_own_devices() {
    let (mut s, mut owner, mut bob) = pair();
    let mut phone = Device::new(&mut s, 2);
    phone.sync(&s);
    let taken = bob.draft(10, b"mine", &[]);
    assert_eq!(bob.vault.seal(&taken, NOW).unwrap_err(), VaultError::NotYourItem);
    let entry = bob.delete(&mut s, 10);
    assert!(entry.group_ids.is_empty());
    let out: Vec<_> = phone.sync(&s).iter().map(name).collect();
    assert_eq!(out, ["hidden"]);
    assert_eq!(phone.sees(10), None);
    owner.put(&mut s, 10, b"edited", &[HOME]);
    for d in [&mut phone, &mut bob, &mut Device::new(&mut s, 2)] {
        d.sync(&s);
        assert_eq!(d.sees(10), None);
        let row = s.row(user(2), user(1), &text_id(10));
        assert_eq!(d.try_row(&row), "skipped hidden_here");
    }
    owner.sync(&s);
    assert_eq!(owner.sees(10), Some(&b"edited"[..]));
}

#[test]
fn the_owner_takes_an_item_down_and_the_author_may_share_it_again() {
    let (mut s, mut owner, mut bob) = pair();
    bob.put(&mut s, 16, b"spam", &[HOME]);
    owner.sync(&s);
    let removal = owner.vault.remove_from_group(HOME, user(2), clip(16), NOW).unwrap();
    s.remove(HOME, user(1), user(2), &text_id(16), &removal);
    assert_eq!(name(&owner.vault.removal_sent(HOME, &removal).unwrap()), "removed");
    let out: Vec<_> = bob.sync(&s).iter().map(name).collect();
    assert_eq!(out, ["removed", "skipped already_have"]);
    assert_eq!(bob.sees(16), Some(&b"spam"[..]), "the author keeps the item");
    bob.put(&mut s, 16, b"sorry", &[HOME]);
    owner.sync(&s);
    assert_eq!(owner.sees(16), Some(&b"sorry"[..]));
    let nerve = bob.vault.remove_from_group(HOME, user(1), clip(10), NOW).unwrap_err();
    assert_eq!(nerve.code(), "not_owner");
}

#[test]
fn an_author_who_left_can_still_take_their_items_out() {
    let (mut s, _, mut bob) = pair();
    bob.put(&mut s, 17, b"mine", &[HOME]);
    s.leave(HOME, user(2));
    let entry = bob.put(&mut s, 17, b"mine", &[]);
    assert_eq!(entry.removals.len(), 1);
}

#[test]
fn comments_are_read_by_members() {
    let (mut s, owner, bob) = pair();
    let id = CommentId([7; 16]);
    let body = bob.vault.seal_comment(HOME, user(1), clip(10), id, NOW, b"nice").unwrap();
    assert_eq!(s.comment(HOME, user(2), &body), Ok(()));
    assert_eq!(s.comment(HOME, user(2), &body), Err("comment_exists"));
    let read = owner.vault.open_comment(&s.comments[0]).unwrap();
    assert_eq!((read.author, read.id, &**read.body), (user(2), id, &b"nice"[..]));
    assert!(!read.author_left);
    let none = bob.vault.seal_comment(HOME, user(1), clip(99), id, NOW, b"x").unwrap_err();
    assert_eq!(none, VaultError::UnknownItem);
}

#[test]
fn settings_and_pins_move_between_devices() {
    let mut s = Server::default();
    for n in [2, 3, 4] {
        Device::new(&mut s, n);
    }
    let mut a = Device::new(&mut s, 1);
    // Three pins at once are still the server's next revision.
    a.meet(&s, &[user(2), user(3), user(4)]);
    let upload = a.vault.pins_to_send().unwrap().unwrap();
    a.vault.mark_verified(user(2), NOW).unwrap();
    s.put_pins(user(1), &upload.body).unwrap();
    a.vault.pins_sent(&upload);
    // The verification came after the upload was made, so there is more to send.
    let more = a.vault.pins_to_send().unwrap().unwrap();
    s.put_pins(user(1), &more.body).unwrap();
    a.vault.pins_sent(&more);
    assert_eq!(a.vault.pins_to_send().unwrap(), None);

    let mut b = Device::new(&mut s, 1);
    assert_eq!(b.vault.pins_to_send().unwrap(), None);
    b.meet(&s, &[user(2)]);
    assert_eq!(b.vault.person_status(user(2)), PersonStatus::Trusted { verified: true });
    assert_eq!(b.vault.person(user(2)).comparison, a.vault.person(user(2)).comparison);

    let sealed = a.vault.seal_settings(b"{}").unwrap();
    s.put_settings(user(1), &sealed).unwrap();
    assert_eq!(s.put_settings(user(1), &sealed), Err("settings_changed"));
    let stored = s.settings(user(1));
    for d in [&mut a, &mut b] {
        assert_eq!(**d.vault.open_settings(&stored).unwrap().unwrap(), *b"{}");
    }
    let next = SettingsOut { settings: Some(b.vault.seal_settings(b"[]").unwrap().settings), revision: 2 };
    a.vault.open_settings(&next).unwrap();
    a.save();
    a.restart();
    let old = a.vault.open_settings(&stored).unwrap_err();
    assert_eq!(old.code(), "rollback");
}

#[test]
fn two_devices_that_pin_at_once_merge() {
    let mut s = Server::default();
    Device::new(&mut s, 2);
    Device::new(&mut s, 3);
    let (mut a, mut b) = (Device::new(&mut s, 1), Device::new(&mut s, 1));
    a.meet(&s, &[user(2)]);
    b.meet(&s, &[user(3)]);
    let first = a.vault.pins_to_send().unwrap().unwrap();
    s.put_pins(user(1), &first.body).unwrap();
    let second = b.vault.pins_to_send().unwrap().unwrap();
    assert_eq!(s.put_pins(user(1), &second.body), Err("pins_changed"));
    assert_eq!(b.vault.pins_from_server(&s.pins(user(1))).unwrap(), []);
    let merged = b.vault.pins_to_send().unwrap().unwrap();
    s.put_pins(user(1), &merged.body).unwrap();
    // A's answer was lost, and by now there is a newer copy.
    assert_eq!(a.vault.pins_from_server(&s.pins(user(1))).unwrap(), []);
    assert_eq!(a.vault.pins_to_send().unwrap(), None);
    assert_eq!(a.vault.person_status(user(3)), PersonStatus::Unknown, "pinned, not yet looked up");
}

#[test]
fn reason_codes_are_in_the_catalogue_or_listed_as_new() {
    let new: Vec<_> = Reason::ALL.iter().map(|r| r.code()).skip(8).collect();
    assert_eq!(
        new,
        [
            "author_conflict",
            "former_member",
            "identity_changed",
            "not_a_member",
            "not_shared",
            "old_format",
            "record_mismatch",
            "unsigned_removal",
            "version_conflict"
        ]
    );
}

#[test]
fn ids_have_one_spelling() {
    let id = [0xab, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
    let text = to_uuid(&id);
    assert_eq!(text, "ab010203-0405-0607-0809-0a0b0c0d0e0f");
    assert_eq!(from_uuid(&text), Some(id));
    for bad in [text.to_uppercase(), text.replace('-', ""), format!("{text}0"), String::new()] {
        assert_eq!(from_uuid(&bad), None);
    }
}
