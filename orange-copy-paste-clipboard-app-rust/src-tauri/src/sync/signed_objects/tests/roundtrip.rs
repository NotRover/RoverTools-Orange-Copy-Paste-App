use super::*;
use std::collections::HashSet;

#[test]
fn labels_and_error_codes_are_unique() {
    let labels: HashSet<_> = super::super::labels::ALL.iter().collect();
    assert_eq!(labels.len(), super::super::labels::ALL.len());
    assert!(labels.iter().all(|l| l.is_ascii() && l.len() < 256));
    let codes: HashSet<_> = Error::ALL.iter().map(|e| e.code()).collect();
    assert_eq!(codes.len(), Error::ALL.len());
}

#[test]
fn every_device_derives_the_same_identity() {
    let (a, b) = (account(1), account(1));
    assert_eq!(a.bundle(), b.bundle());
    assert_eq!(a.bundle().len(), BUNDLE_LEN);
    let parsed = VerifiedBundle::parse(a.bundle()).unwrap();
    assert_eq!((parsed.user(), parsed.code()), (a.user(), a.code()));
    assert_ne!(a.code(), account(2).code());
}

#[test]
fn comparison_code_is_the_same_on_both_screens() {
    let (a, b, c) = (account(1).code(), account(2).code(), account(3).code());
    let code = comparison_code(&a, &b);
    assert_eq!(code, comparison_code(&b, &a));
    assert_ne!(code, comparison_code(&a, &c));
    let groups: Vec<_> = code.split(' ').collect();
    assert_eq!(groups.len(), 12);
    assert!(groups.iter().all(|g| g.len() == 5 && g.bytes().all(|b| b.is_ascii_digit())));
}

#[test]
fn ring_reaches_a_member_and_the_owners_other_device() {
    let s = Group::new(CLOSED);
    for me in [&s.alice, &s.owner] {
        let wrap = wrap_ring(&s.owner, &s.state, &s.ring, me.identity()).unwrap();
        assert_eq!(peek_signer(&wrap).unwrap(), (s.owner.user(), s.owner.code()));
        let ring = unwrap_ring(&wrap, me, s.owner.identity(), &s.state).unwrap();
        assert!(ring.matches(&s.state));
        assert_eq!(**ring.key(1).unwrap(), **s.ring.key(1).unwrap());
    }
    // A member can pass the key on, not only the owner.
    let wrap = wrap_ring(&s.alice, &s.state, &s.ring, s.bob.identity()).unwrap();
    assert!(unwrap_ring(&wrap, &s.bob, s.alice.identity(), &s.state).is_ok());
}

#[test]
fn rotation_keeps_history_and_history_can_be_withheld() {
    let mut s = Group::new(CLOSED);
    let ring2 = s.ring.rotate().unwrap();
    let list = s.next_list(&[&s.alice], &ring2).unwrap();
    assert_eq!(
        s.state.advance(&list, s.owner.identity()).unwrap(),
        Advance::Advanced { new_key: true }
    );
    assert_eq!(s.state.advance(&list, s.owner.identity()).unwrap(), Advance::Unchanged);
    assert_eq!((s.state.revision(), s.state.key_number()), (2, 2));
    assert!(!s.state.is_member(s.bob.identity()));

    let wrap = wrap_ring(&s.owner, &s.state, &ring2, s.alice.identity()).unwrap();
    let full = unwrap_ring(&wrap, &s.alice, s.owner.identity(), &s.state).unwrap();
    assert!(full.has(1) && full.has(2) && !full.has(3) && !full.has(0));

    let recent = ring2.starting_at(2).unwrap();
    let wrap = wrap_ring(&s.owner, &s.state, &recent, s.alice.identity()).unwrap();
    let recent = unwrap_ring(&wrap, &s.alice, s.owner.identity(), &s.state).unwrap();
    assert!(!recent.has(1) && recent.has(2));
    assert_eq!(recent.first_number(), 2);
    // A partial ring still rotates into one the full ring agrees with.
    assert!(recent.starting_at(1).is_err() && recent.starting_at(3).is_err());
    assert_eq!(recent.commitment(), full.commitment());
}

#[test]
fn approval_admits_until_the_owner_lists_the_person() {
    let mut s = Group::new(OPEN);
    let carol = account(4);
    let approval = sign_approval(&s.alice, &s.state, carol.identity(), 5).unwrap();
    s.state.admit(&approval, s.alice.identity()).unwrap();
    s.state.admit(&approval, s.alice.identity()).unwrap();
    assert_eq!(s.state.members().count(), 4);

    let wrap = wrap_ring(&s.alice, &s.state, &s.ring, carol.identity()).unwrap();
    assert!(unwrap_ring(&wrap, &carol, s.alice.identity(), &s.state).is_ok());

    // Not on the owner's list yet, so not able to pass the key or admit others.
    assert_eq!(
        err(wrap_ring(&carol, &s.state, &s.ring, s.bob.identity())),
        Error::NotMember
    );
    assert_eq!(
        err(sign_approval(&carol, &s.state, account(5).identity(), 5)),
        Error::NotAllowedToApprove
    );

    let list = s.next_list(&[&s.alice, &s.bob, &carol], &s.ring).unwrap();
    s.state.advance(&list, s.owner.identity()).unwrap();
    assert_eq!(s.state.members().count(), 4);
    // The approval still holds for the same key and changes nothing.
    s.state.admit(&approval, s.alice.identity()).unwrap();
    assert_eq!(s.state.members().count(), 4);
}

#[test]
fn item_reaches_own_devices_and_a_group() {
    let s = Group::new(CLOSED);
    let key = ContentKey::generate().unwrap();
    let (blob, blob_ref) = seal_blob(&s.alice, &key, item(9), b"file bytes").unwrap();
    let d = ItemDraft { blob: Some(blob_ref), ..draft(9) };
    let sealed = seal_item(&s.alice, &key, &d, b"hello", b"{}").unwrap();
    let personal = wrap_personal(&s.alice, d.item, &key).unwrap();
    let share = share_to_group(&s.alice, &s.state, &s.ring, d.item, &key, 1).unwrap();

    let v = VerifiedItem::verify(&sealed.record, s.alice.identity()).unwrap();
    assert_eq!(v.header().blob, Some(blob_ref));
    let own = unwrap_personal(&s.alice, &v, &personal).unwrap();
    let theirs = open_group_share(&share, s.alice.identity(), &v, &s.state, &s.ring).unwrap();
    assert!(theirs.author_is_member);
    assert_eq!((theirs.share_seq, theirs.key_number), (1, 1));
    for key in [own, theirs.key] {
        let opened = v.open(&key, &sealed.content, &sealed.metadata).unwrap();
        assert_eq!(opened.content.as_slice(), b"hello");
        assert_eq!(opened.metadata.as_slice(), b"{}");
        assert_eq!(v.open_blob(&key, &blob).unwrap().as_slice(), b"file bytes");
    }
}

#[test]
fn a_pin_change_keeps_the_file_and_every_wrap() {
    let s = Group::new(CLOSED);
    let key = ContentKey::generate().unwrap();
    let (blob, blob_ref) = seal_blob(&s.alice, &key, item(9), b"file").unwrap();
    let d = ItemDraft { blob: Some(blob_ref), ..draft(9) };
    let first = seal_item(&s.alice, &key, &d, b"x", b"y").unwrap();
    let personal = wrap_personal(&s.alice, d.item, &key).unwrap();
    let share = share_to_group(&s.alice, &s.state, &s.ring, d.item, &key, 1).unwrap();

    let d2 = ItemDraft { pinned: true, base_version: 1, ..d };
    let second = seal_item(&s.alice, &key, &d2, b"x", b"y").unwrap();
    let v1 = VerifiedItem::verify(&first.record, s.alice.identity()).unwrap();
    let v2 = VerifiedItem::verify(&second.record, s.alice.identity()).unwrap();
    assert_eq!(v2.freshness(&v1.mark()), Freshness::Newer);
    let key = unwrap_personal(&s.alice, &v2, &personal).unwrap();
    assert!(v2.open_blob(&key, &blob).is_ok());
    assert!(open_group_share(&share, s.alice.identity(), &v2, &s.state, &s.ring).is_ok());
    // The old ciphertext belongs to the old header.
    assert_eq!(err(v2.open(&key, &first.content, &first.metadata)), Error::ContentMismatch);
}

#[test]
fn empty_content_is_allowed() {
    let a = account(2);
    let key = ContentKey::generate().unwrap();
    let sealed = seal_item(&a, &key, &draft(1), b"", b"").unwrap();
    let v = VerifiedItem::verify(&sealed.record, a.identity()).unwrap();
    assert!(v.open(&key, &sealed.content, &sealed.metadata).unwrap().content.is_empty());
}

#[test]
fn notes_and_their_kind_go_together() {
    let a = account(2);
    let key = ContentKey::generate().unwrap();
    let note = ItemRef { entry_type: EntryType::Note, ..item(1) };
    let d = ItemDraft { item: note, kind: ItemKind::Note, ..draft(1) };
    assert!(seal_item(&a, &key, &d, b"", b"").is_ok());
    let d = ItemDraft { item: note, kind: ItemKind::Text, ..draft(1) };
    assert_eq!(err(seal_item(&a, &key, &d, b"", b"")), Error::Malformed);
}

#[test]
fn pins_remember_and_report_changes() {
    let me = account(1);
    let bundle = |k: &AccountKeys| VerifiedBundle::parse(k.bundle()).unwrap();
    let alice = bundle(&account(2));
    // Same user id, different master key: a reset account, or a false key.
    let other = AccountKeys::derive(&[0xee; 32], alice.user()).unwrap();
    let other = bundle(&other);

    let mut pins = PinStore::new(me.user());
    assert_eq!(pins.check(alice.user(), alice.code()), PinStatus::FirstSeen);
    assert_eq!(err(pins.trust(&alice)), Error::NotPinned);
    pins.pin_first(&alice, 10).unwrap();
    let trusted = pins.trust(&alice).unwrap();
    pins.mark_verified(&trusted, 11).unwrap();
    assert_eq!(pins.check(alice.user(), alice.code()), PinStatus::Match { verified: true });

    assert_eq!(
        pins.check(other.user(), other.code()),
        PinStatus::Changed { pinned: alice.code() }
    );
    assert_eq!(err(pins.trust(&other)), Error::IdentityChanged);
    assert_eq!(err(pins.pin_first(&other, 12)), Error::IdentityChanged);
    assert_eq!(err(pins.accept_change(&other, other.code(), 12)), Error::IdentityChanged);

    let bytes = pins.seal(&me).unwrap();
    let mut reopened = PinStore::open(&me, &bytes, pins.revision()).unwrap();
    assert_eq!(reopened, pins);
    reopened.accept_change(&other, alice.code(), 13).unwrap();
    assert_eq!(
        reopened.check(other.user(), other.code()),
        PinStatus::Match { verified: false }
    );
    assert_eq!(err(reopened.mark_verified(&trusted, 14)), Error::IdentityChanged);
}

#[test]
fn merging_pins_never_replaces_one_silently() {
    let bundle = |k: &AccountKeys| VerifiedBundle::parse(k.bundle()).unwrap();
    let real = bundle(&account(2));
    let fake = bundle(&AccountKeys::derive(&[0xee; 32], real.user()).unwrap());
    let carol = bundle(&account(4));

    let mut laptop = PinStore::new(account(1).user());
    laptop.pin_first(&real, 10).unwrap();
    // Later, the server shows the desktop a false identity as "first seen".
    let mut desktop = PinStore::new(account(1).user());
    desktop.pin_first(&fake, 20).unwrap();
    desktop.pin_first(&carol, 21).unwrap();

    assert_eq!(laptop.merge(&desktop).unwrap(), vec![real.user()]);
    assert_eq!(laptop.get(real.user()).unwrap().code, real.code());
    assert!(laptop.trust(&carol).is_ok());
    assert_eq!(laptop.revision(), 3);

    // A change the user accepted does carry over, in both directions.
    let mut phone = laptop.clone();
    phone.accept_change(&fake, real.code(), 30).unwrap();
    let before = laptop.clone();
    assert!(laptop.merge(&phone).unwrap().is_empty());
    assert_eq!(laptop, phone);
    assert!(phone.merge(&before).unwrap().is_empty());
    assert_eq!(phone.get(real.user()).unwrap().code, fake.code());
}

#[test]
fn account_marker_round_trip() {
    let a = account(1);
    let marker = account_marker(&a, 77).unwrap();
    assert_eq!(
        check_account_marker(&a, Some(&marker), false).unwrap(),
        AccountVersion::V3 { migrated_at_ms: 77 }
    );
    assert_eq!(check_account_marker(&a, None, false).unwrap(), AccountVersion::Unmarked);
}
