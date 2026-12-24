//! Everything a compromised server, or a member working with it, can try.

use super::super::encoding::kind;
use super::super::labels;
use super::*;

/// A flipped bit in any byte, a truncation and an extra byte must all be
/// refused by `check`.
fn survives_no_change(name: &str, bytes: &[u8], check: impl Fn(&[u8]) -> bool) {
    assert!(check(bytes), "{name}: the original must be accepted");
    let mut copy = bytes.to_vec();
    for i in 0..copy.len() {
        copy[i] ^= 1 << (i % 8);
        assert!(!check(&copy), "{name}: accepted a flip in byte {i}");
        copy[i] = bytes[i];
    }
    // Every short length near the ends, and a sample of the middle.
    for len in (0..bytes.len()).filter(|n| *n < 64 || bytes.len() - n < 80 || n % 17 == 0) {
        assert!(!check(&bytes[..len]), "{name}: accepted {len} bytes");
    }
    copy.push(0);
    assert!(!check(&copy), "{name}: accepted a trailing byte");
}

#[test]
fn no_encoded_object_survives_a_change() {
    let s = Group::new(OPEN);
    let me = &s.alice;
    let key = ContentKey::generate().unwrap();
    let (blob, blob_ref) = seal_blob(me, &key, item(9), b"file").unwrap();
    let d = ItemDraft { blob: Some(blob_ref), ..draft(9) };
    let sealed = seal_item(me, &key, &d, b"content", b"meta").unwrap();
    let v = VerifiedItem::verify(&sealed.record, me.identity()).unwrap();

    survives_no_change("bundle", me.bundle(), |b| VerifiedBundle::parse(b).is_ok());
    survives_no_change("list", s.state.list_bytes(), |b| {
        GroupState::open(b, GROUP, s.owner.identity()).is_ok()
    });
    let approval = sign_approval(me, &s.state, account(4).identity(), 1).unwrap();
    survives_no_change("approval", &approval, |b| {
        s.fresh_state().admit(b, me.identity()).is_ok()
    });
    let wrap = wrap_ring(&s.owner, &s.state, &s.ring, me.identity()).unwrap();
    survives_no_change("ring wrap", &wrap, |b| {
        unwrap_ring(b, me, s.owner.identity(), &s.state).is_ok()
    });
    survives_no_change("item", &sealed.record, |b| VerifiedItem::verify(b, me.identity()).is_ok());
    survives_no_change("content", &sealed.content, |b| v.open(&key, b, &sealed.metadata).is_ok());
    survives_no_change("metadata", &sealed.metadata, |b| v.open(&key, &sealed.content, b).is_ok());
    survives_no_change("blob", &blob, |b| v.open_blob(&key, b).is_ok());
    let tomb = seal_tombstone(me, &tombstone(9)).unwrap();
    survives_no_change("tombstone", &tomb, |b| VerifiedItem::verify(b, me.identity()).is_ok());
    let personal = wrap_personal(me, d.item, &key).unwrap();
    survives_no_change("personal wrap", &personal, |b| unwrap_personal(me, &v, b).is_ok());
    let share = share_to_group(me, &s.state, &s.ring, d.item, &key, 1).unwrap();
    survives_no_change("share", &share, |b| {
        open_group_share(b, me.identity(), &v, &s.state, &s.ring).is_ok()
    });
    let removal =
        sign_group_removal(me, &s.state, (me.user(), me.code()), d.item, 2, 5).unwrap();
    survives_no_change("removal", &removal, |b| {
        VerifiedRemoval::verify(b, me.identity(), &s.state).is_ok()
    });
    let mut pins = PinStore::new(me.user());
    pins.pin_first(&VerifiedBundle::parse(s.bob.bundle()).unwrap(), 1).unwrap();
    survives_no_change("pins", &pins.seal(me).unwrap(), |b| PinStore::open(me, b, 0).is_ok());
    let comment = seal_comment(me, &s.state, &s.ring, &v, CommentId([1; 16]), 1, b"hi").unwrap();
    survives_no_change("comment", &comment, |b| {
        open_comment(b, me.identity(), &v, &s.state, &s.ring).is_ok()
    });
    let settings = seal_settings(me, 1, b"{}").unwrap();
    survives_no_change("settings", &settings, |b| open_settings(me, b, 0).is_ok());
    let marker = account_marker(me, 1).unwrap();
    survives_no_change("marker", &marker, |b| check_account_marker(me, Some(b), false).is_ok());
}

/// The signature stops outsiders from changing a wrap. This checks the AEAD
/// layers hold on their own, by signing the changed bytes again.
#[test]
fn encryption_context_holds_even_when_resigned() {
    let s = Group::new(CLOSED);
    let wrap = wrap_ring(&s.alice, &s.state, &s.ring, s.bob.identity()).unwrap();
    let body = wrap.len() - 64;
    // From the KEM ciphertext on, so the header still names the right parties.
    for i in (118..body).step_by(7) {
        let mut w = s.alice.begin(kind::RING_WRAP);
        let mut changed = wrap[50..body].to_vec();
        changed[i - 50] ^= 1;
        w.bytes(&changed);
        let forged = s.alice.finish(labels::SIG_RING, w);
        assert_eq!(
            err(unwrap_ring(&forged, &s.bob, s.alice.identity(), &s.state)),
            Error::DecryptFailed
        );
    }
}

#[test]
fn oversized_input_is_refused_before_any_work() {
    let s = Group::new(CLOSED);
    let huge = |k: u8| {
        let mut v = vec![0u8; 2 * 1024 * 1024];
        v[..2].copy_from_slice(&[3, k]);
        v
    };
    assert_eq!(err(VerifiedBundle::parse(&huge(kind::BUNDLE))), Error::TooLarge);
    assert_eq!(
        err(GroupState::open(&huge(kind::MEMBER_LIST), GROUP, s.owner.identity())),
        Error::TooLarge
    );
    assert_eq!(
        err(unwrap_ring(&huge(kind::RING_WRAP), &s.alice, s.owner.identity(), &s.state)),
        Error::TooLarge
    );
    assert_eq!(
        err(VerifiedItem::verify(&huge(kind::ITEM), s.owner.identity())),
        Error::TooLarge
    );
    assert_eq!(err(PinStore::open(&s.alice, &huge(kind::PIN_STORE), 0)), Error::TooLarge);

    let key = ContentKey::generate().unwrap();
    let big = vec![0u8; MAX_CONTENT_LEN + 1];
    assert_eq!(err(seal_item(&s.alice, &key, &draft(1), &big, b"")), Error::TooLarge);
    let sealed = seal_item(&s.alice, &key, &draft(1), b"", b"").unwrap();
    let v = VerifiedItem::verify(&sealed.record, s.alice.identity()).unwrap();
    let big = vec![0u8; MAX_CONTENT_LEN + 29];
    assert_eq!(err(v.open(&key, &big, &sealed.metadata)), Error::TooLarge);
}

/// T1: the server swaps a member's keys for its own.
#[test]
fn swapped_public_keys_get_nothing() {
    let s = Group::new(CLOSED);
    let mut pins = PinStore::new(s.owner.user());
    pins.pin_first(&VerifiedBundle::parse(s.alice.bundle()).unwrap(), 1).unwrap();
    let fake = AccountKeys::derive(&[0xee; 32], s.alice.user()).unwrap();
    let fake_bundle = VerifiedBundle::parse(fake.bundle()).unwrap();
    assert_eq!(err(pins.trust(&fake_bundle)), Error::IdentityChanged);

    // Even an app that pinned the false key first is stopped by the owner's list.
    assert_eq!(
        err(wrap_ring(&s.bob, &s.state, &s.ring, fake.identity())),
        Error::NotMember
    );

    // Keys spliced into the real bundle break its signature.
    let mut spliced = s.alice.bundle().to_vec();
    spliced[50..BUNDLE_LEN - 64].copy_from_slice(&fake.bundle()[50..BUNDLE_LEN - 64]);
    assert_eq!(err(VerifiedBundle::parse(&spliced)), Error::BadSignature);
}

#[test]
fn weak_signing_keys_are_refused() {
    let good = account(2);
    // The identity point, and the same point with its sign bit set.
    for (first, last) in [(1u8, 0u8), (1, 0x80)] {
        let mut b = good.bundle().to_vec();
        b[18..50].fill(0);
        b[18] = first;
        b[49] = last;
        assert_eq!(err(VerifiedBundle::parse(&b)), Error::InvalidPublicKey);
    }
}

/// T3: the server sends this account's "own" key.
#[test]
fn a_bundle_for_ourselves_is_never_accepted() {
    let me = account(1);
    let mut pins = PinStore::new(me.user());
    for keys in [account(1), AccountKeys::derive(&[0xee; 32], me.user()).unwrap()] {
        let bundle = VerifiedBundle::parse(keys.bundle()).unwrap();
        assert_eq!(err(pins.pin_first(&bundle, 1)), Error::OwnIdentity);
        assert_eq!(err(pins.trust(&bundle)), Error::OwnIdentity);
        assert!(pins.accept_change(&bundle, me.code(), 1).is_err());
    }
}

#[test]
fn an_invented_member_gets_no_key() {
    let mut s = Group::new(CLOSED);
    let spy = account(66);
    assert_eq!(err(wrap_ring(&s.alice, &s.state, &s.ring, spy.identity())), Error::NotMember);
    // Nor can they hand one out, or sign themselves in.
    let mut own = Group::new(CLOSED);
    own.owner = account(66);
    assert_eq!(
        err(s.state.advance(own.state.list_bytes(), spy.identity())),
        Error::WrongSigner
    );
    let ring = KeyRing::generate(GROUP).unwrap();
    let list = sign_first_list(&spy, CLOSED, &[Member::new(s.alice.identity())], &ring).unwrap();
    assert_eq!(err(s.state.advance(&list, s.owner.identity())), Error::WrongSigner);
    let theirs = GroupState::open(&list, GROUP, spy.identity()).unwrap();
    let wrap = wrap_ring(&spy, &theirs, &ring, s.alice.identity()).unwrap();
    assert_eq!(err(unwrap_ring(&wrap, &s.alice, spy.identity(), &s.state)), Error::NotMember);
}

/// T2: a real member hands over a key that is not the group's.
#[test]
fn a_planted_group_key_is_refused() {
    let s = Group::new(CLOSED);
    let planted = KeyRing::generate(GROUP).unwrap();
    assert_eq!(
        err(wrap_ring(&s.alice, &s.state, &planted, s.bob.identity())),
        Error::KeyMismatch
    );
    // A modified app that skips that check and signs it anyway: build a list
    // naming the planted key, wrap under it, and show the result to Bob.
    let false_list =
        sign_first_list(&s.owner, CLOSED, &[Member::new(s.alice.identity()), Member::new(s.bob.identity())], &planted).unwrap();
    let false_state = GroupState::open(&false_list, GROUP, s.owner.identity()).unwrap();
    let wrap = wrap_ring(&s.alice, &false_state, &planted, s.bob.identity()).unwrap();
    assert_eq!(
        err(unwrap_ring(&wrap, &s.bob, s.alice.identity(), &s.state)),
        Error::KeyMismatch
    );
    // And nothing is ever shared under it.
    let key = ContentKey::generate().unwrap();
    assert_eq!(
        err(share_to_group(&s.bob, &s.state, &planted, item(1), &key, 1)),
        Error::KeyMismatch
    );
}

#[test]
fn an_older_or_skipped_list_is_refused() {
    let mut s = Group::new(CLOSED);
    let first = s.state.list_bytes().to_vec();
    let ring2 = s.ring.rotate().unwrap();
    let second = s.next_list(&[&s.alice], &ring2).unwrap();
    s.state.advance(&second, s.owner.identity()).unwrap();
    assert_eq!(err(s.state.advance(&first, s.owner.identity())), Error::Rollback);

    let third = s.next_list(&[&s.alice, &s.bob], &ring2).unwrap();
    let mut behind = GroupState::open(&first, GROUP, s.owner.identity()).unwrap();
    assert_eq!(err(behind.advance(&third, s.owner.identity())), Error::Gap);
    // A refusal changes nothing, so the right list still works afterwards.
    assert_eq!(behind.list_bytes(), first);
    behind.advance(&second, s.owner.identity()).unwrap();
    behind.advance(&third, s.owner.identity()).unwrap();
}

/// S4: two owner devices change the key at once.
#[test]
fn two_updates_with_the_same_key_number() {
    let s = Group::new(CLOSED);
    let (ring_a, ring_b) = (s.ring.rotate().unwrap(), s.ring.rotate().unwrap());
    let a = s.next_list(&[&s.alice], &ring_a).unwrap();
    let b = s.next_list(&[&s.alice], &ring_b).unwrap();
    let mut state = s.fresh_state();
    state.advance(&a, s.owner.identity()).unwrap();
    assert_eq!(err(state.advance(&b, s.owner.identity())), Error::Fork);
    assert!(ring_a.matches(&state) && !ring_b.matches(&state));
    // A list built on the losing one does not attach either.
    let mut other = s.fresh_state();
    other.advance(&b, s.owner.identity()).unwrap();
    let c = sign_next_list(&s.owner, &other, CLOSED, &[Member::new(s.alice.identity())], &ring_b)
        .unwrap();
    assert_eq!(err(state.advance(&c, s.owner.identity())), Error::BrokenChain);
}

#[test]
fn removing_someone_takes_a_new_key() {
    let mut s = Group::new(OPEN);
    assert_eq!(err(s.next_list(&[&s.alice], &s.ring)), Error::RemovalNeedsNewKey);
    // The same person with new keys is a new person.
    let reset = AccountKeys::derive(&[0xee; 32], s.bob.user()).unwrap();
    assert_eq!(err(s.next_list(&[&s.alice, &reset], &s.ring)), Error::RemovalNeedsNewKey);
    // Turning away someone already admitted by approval, too.
    let carol = account(4);
    let approval = sign_approval(&s.alice, &s.state, carol.identity(), 1).unwrap();
    s.state.admit(&approval, s.alice.identity()).unwrap();
    assert_eq!(err(s.next_list(&[&s.alice, &s.bob], &s.ring)), Error::RemovalNeedsNewKey);
    // Skipping a number is refused.
    let list = s.next_list(&[&s.alice, &s.bob, &carol], &s.ring).unwrap();
    s.state.advance(&list, s.owner.identity()).unwrap();
    let ring3 = s.ring.rotate().unwrap().rotate().unwrap();
    assert_eq!(err(s.next_list(&[&s.alice], &ring3)), Error::KeyNumberMismatch);
}

/// Lists the owner's own (modified) app signed with impossible contents.
#[test]
fn a_signed_list_still_has_to_make_sense() {
    let s = Group::new(CLOSED);
    let build = |members: &[(&AccountKeys, u8)], key: u32, revision: u64, approval: u8| {
        let mut w = s.owner.begin(kind::MEMBER_LIST);
        w.bytes(&GROUP.0).u32(key).counter(revision).unwrap().u8(approval).u8(1);
        w.bytes(&[1; 32]).bytes(&[0; 32]).u16(members.len() as u16);
        for (m, role) in members {
            w.bytes(&m.user().0).bytes(&m.code().0).u8(*role);
        }
        let bytes = s.owner.finish(labels::SIG_LIST, w);
        GroupState::open(&bytes, GROUP, s.owner.identity()).map(|_| ())
    };
    let (o, a, b) = (&s.owner, &s.alice, &s.bob);
    assert_eq!(build(&[(o, 1), (a, 2), (b, 2)], 1, 1, 1), Ok(()));
    let refused = [
        build(&[(a, 2), (b, 2)], 1, 1, 1),         // no owner
        build(&[(o, 1), (a, 1)], 1, 1, 1),         // two owners
        build(&[(a, 1)], 1, 1, 1),                 // someone else as owner
        build(&[(o, 1), (b, 2), (a, 2)], 1, 1, 1), // unsorted
        build(&[(o, 1), (a, 2), (a, 2)], 1, 1, 1), // repeated
        build(&[(o, 1), (a, 3)], 1, 1, 1),         // unknown role
        build(&[(o, 1)], 0, 1, 1),                 // key numbers start at 1
        build(&[(o, 1)], 2, 1, 1),                 // and cannot outrun revisions
        build(&[(o, 1)], 1, 0, 1),                 // revisions start at 1
        build(&[(o, 1)], 1, 2, 1),                 // only the first has no previous
        build(&[(o, 1)], 1, 1, 9),                 // unknown policy
    ];
    assert!(refused.iter().all(|r| *r == Err(Error::Malformed)), "{refused:?}");
}

#[test]
fn a_list_is_bound_to_its_group() {
    let s = Group::new(CLOSED);
    let other = GroupId([0x52; 16]);
    assert_eq!(
        err(GroupState::open(s.state.list_bytes(), other, s.owner.identity())),
        Error::WrongGroup
    );
    let ring = KeyRing::generate(other).unwrap();
    let list = sign_first_list(&s.owner, CLOSED, &[], &ring).unwrap();
    assert_eq!(err(s.fresh_state().advance(&list, s.owner.identity())), Error::WrongGroup);
}

#[test]
fn approvals_are_bound_and_expire_with_the_key() {
    let mut s = Group::new(OPEN);
    let carol = account(4);
    let approval = sign_approval(&s.alice, &s.state, carol.identity(), 1).unwrap();
    // Claimed to be from someone else.
    assert_eq!(err(s.fresh_state().admit(&approval, s.bob.identity())), Error::WrongSigner);

    // Under "owner only", a member's approval is worth nothing.
    let mut closed = Group::new(CLOSED);
    assert_eq!(
        err(sign_approval(&closed.alice, &closed.state, carol.identity(), 1)),
        Error::NotAllowedToApprove
    );
    assert_eq!(
        err(closed.state.admit(&approval, closed.alice.identity())),
        Error::NotAllowedToApprove
    );
    let by_owner = sign_approval(&closed.owner, &closed.state, carol.identity(), 1).unwrap();
    assert!(closed.state.admit(&by_owner, closed.owner.identity()).is_ok());

    // Carol joins, is removed, and the server replays her approval.
    s.state.admit(&approval, s.alice.identity()).unwrap();
    let ring2 = s.ring.rotate().unwrap();
    let list = s.next_list(&[&s.alice, &s.bob], &ring2).unwrap();
    s.state.advance(&list, s.owner.identity()).unwrap();
    assert!(!s.state.is_member(carol.identity()));
    assert_eq!(err(s.state.admit(&approval, s.alice.identity())), Error::WrongKeyNumber);
}

#[test]
fn a_ring_wrap_cannot_be_moved() {
    let mut s = Group::new(CLOSED);
    let wrap = wrap_ring(&s.owner, &s.state, &s.ring, s.alice.identity()).unwrap();
    // To another recipient.
    assert_eq!(
        err(unwrap_ring(&wrap, &s.bob, s.owner.identity(), &s.state)),
        Error::WrongRecipient
    );
    // To another sender.
    assert_eq!(
        err(unwrap_ring(&wrap, &s.alice, s.bob.identity(), &s.state)),
        Error::WrongSigner
    );
    // To another group with the same people.
    let other = GroupId([0x52; 16]);
    let ring = KeyRing::generate(other).unwrap();
    let list = sign_first_list(&s.owner, CLOSED, &[Member::new(s.alice.identity())], &ring).unwrap();
    let state = GroupState::open(&list, other, s.owner.identity()).unwrap();
    assert_eq!(
        err(unwrap_ring(&wrap, &s.alice, s.owner.identity(), &state)),
        Error::WrongGroup
    );
    // To another key number.
    let ring2 = s.ring.rotate().unwrap();
    let list = s.next_list(&[&s.alice, &s.bob], &ring2).unwrap();
    s.state.advance(&list, s.owner.identity()).unwrap();
    assert_eq!(
        err(unwrap_ring(&wrap, &s.alice, s.owner.identity(), &s.state)),
        Error::WrongKeyNumber
    );
    // A removed member can neither send nor receive the next key.
    let list = s.next_list(&[&s.alice], &ring2.rotate().unwrap()).unwrap();
    s.state.advance(&list, s.owner.identity()).unwrap();
    assert!(!s.state.is_member(s.bob.identity()));
}

/// T6: parts of an item swapped with each other or with another item's.
#[test]
fn item_parts_cannot_be_swapped() {
    let a = account(2);
    let key = ContentKey::generate().unwrap();
    let one = seal_item(&a, &key, &draft(1), b"one", b"meta").unwrap();
    let two = seal_item(&a, &key, &draft(2), b"two", b"meta").unwrap();
    let v = VerifiedItem::verify(&one.record, a.identity()).unwrap();
    assert_eq!(err(v.open(&key, &one.metadata, &one.content)), Error::ContentMismatch);
    assert_eq!(err(v.open(&key, &two.content, &one.metadata)), Error::ContentMismatch);
    assert_eq!(err(v.open(&key, &one.content, &two.metadata)), Error::ContentMismatch);
    let other = ContentKey::generate().unwrap();
    assert_eq!(err(v.open(&other, &one.content, &one.metadata)), Error::KeyMismatch);
    // A file with no place in the header.
    let (blob, _) = seal_blob(&a, &key, item(1), b"x").unwrap();
    assert_eq!(err(v.open_blob(&key, &blob)), Error::ContentMismatch);
}

/// T6: header fields the v2 server could change freely. Offsets as in FORMAT.md.
#[test]
fn header_fields_cannot_be_changed() {
    let a = account(2);
    let key = ContentKey::generate().unwrap();
    let sealed = seal_item(&a, &key, &draft(1), b"x", b"y").unwrap();
    let fields = [
        ("entry type", 66, 2),
        ("kind", 67, 3),
        ("created", 75, 1),
        ("updated", 83, 1),
        ("base version", 91, 5),
        ("pinned", 92, 1),
        ("deleted", 93, 1),
        ("file hash", 94, 1),
        ("file size", 133, 40),
    ];
    for (name, offset, value) in fields {
        let mut r = sealed.record.clone();
        assert_ne!(r[offset], value, "{name}");
        r[offset] = value;
        assert_eq!(err(VerifiedItem::verify(&r, a.identity())), Error::BadSignature, "{name}");
    }
}

/// The header is bound into the ciphertext as well as signed, so even the
/// author's own signature on a changed header does not fit the old content.
#[test]
fn a_resigned_header_does_not_fit_the_old_content() {
    let a = account(2);
    let key = ContentKey::generate().unwrap();
    let sealed = seal_item(&a, &key, &draft(1), b"x", b"y").unwrap();
    let mut body = sealed.record[50..230].to_vec();
    body[92 - 50] = 1;
    let mut w = a.begin(kind::ITEM);
    w.bytes(&body);
    let v = VerifiedItem::verify(&a.finish(labels::SIG_ITEM, w), a.identity()).unwrap();
    assert!(v.header().pinned);
    assert_eq!(err(v.open(&key, &sealed.content, &sealed.metadata)), Error::DecryptFailed);
}

/// T4: the server says who wrote an item.
#[test]
fn an_item_cannot_be_given_to_another_author() {
    let (a, b) = (account(2), account(3));
    let key = ContentKey::generate().unwrap();
    let sealed = seal_item(&a, &key, &draft(1), b"x", b"y").unwrap();
    assert_eq!(err(VerifiedItem::verify(&sealed.record, b.identity())), Error::WrongSigner);
    // With the author fields rewritten to match.
    let mut r = sealed.record.clone();
    r[2..18].copy_from_slice(&b.user().0);
    r[18..50].copy_from_slice(&b.code().0);
    assert_eq!(err(VerifiedItem::verify(&r, b.identity())), Error::BadSignature);
    // An item of Alice's is not "ours" on Bob's device, nor are its wraps.
    let v = VerifiedItem::verify(&sealed.record, a.identity()).unwrap();
    let wrap = wrap_personal(&a, item(1), &key).unwrap();
    assert_eq!(err(unwrap_personal(&b, &v, &wrap)), Error::WrongSigner);
}

#[test]
fn a_deletion_cannot_be_forged() {
    let (a, b) = (account(2), account(3));
    let forged = seal_tombstone(&b, &tombstone(1)).unwrap();
    assert_eq!(err(VerifiedItem::verify(&forged, a.identity())), Error::WrongSigner);

    // A live record relabelled as a deletion, and the reverse.
    let key = ContentKey::generate().unwrap();
    let mut live = seal_item(&a, &key, &draft(1), b"x", b"y").unwrap().record;
    live[1] = kind::TOMBSTONE;
    live[93] = 1;
    assert_eq!(err(VerifiedItem::verify(&live, a.identity())), Error::BadSignature);
    let real = seal_tombstone(&a, &tombstone(1)).unwrap();
    let mut undone = real.clone();
    undone[1] = kind::ITEM;
    undone[93] = 0;
    assert_eq!(err(VerifiedItem::verify(&undone, a.identity())), Error::BadSignature);

    let v = VerifiedItem::verify(&real, a.identity()).unwrap();
    assert!(v.header().deleted);
    assert_eq!(err(v.open(&key, &[], &[])), Error::Deleted);
}

#[test]
fn an_older_version_is_recognised() {
    let a = account(2);
    let key = ContentKey::generate().unwrap();
    let verify = |record: &[u8]| VerifiedItem::verify(record, a.identity()).unwrap();
    let v1 = verify(&seal_item(&a, &key, &draft(1), b"1", b"").unwrap().record);
    let next = ItemDraft { base_version: 1, ..draft(1) };
    let v2 = verify(&seal_item(&a, &key, &next, b"2", b"").unwrap().record);
    let rival = verify(&seal_item(&a, &key, &next, b"3", b"").unwrap().record);
    let gone = verify(&seal_tombstone(&a, &TombstoneDraft { base_version: 2, ..tombstone(1) }).unwrap());
    assert_eq!((v1.mark().version, v2.mark().version), (1, 2));
    assert_eq!(v2.freshness(&v1.mark()), Freshness::Newer);
    assert_eq!(v1.freshness(&v2.mark()), Freshness::Older);
    assert_eq!(v2.freshness(&v2.mark()), Freshness::Same);
    assert_eq!(rival.freshness(&v2.mark()), Freshness::Conflict);
    // Nothing comes back from the dead.
    assert_eq!(v2.freshness(&gone.mark()), Freshness::Older);
}

#[test]
fn a_share_cannot_be_moved() {
    let s = Group::new(CLOSED);
    let key = ContentKey::generate().unwrap();
    let share = share_to_group(&s.alice, &s.state, &s.ring, item(1), &key, 1).unwrap();
    let verify = |keys: &AccountKeys, record: &[u8]| VerifiedItem::verify(record, keys.identity()).unwrap();
    let one = verify(&s.alice, &seal_item(&s.alice, &key, &draft(1), b"", b"").unwrap().record);
    let two = verify(&s.alice, &seal_item(&s.alice, &key, &draft(2), b"", b"").unwrap().record);
    let open = |author: &AccountKeys, item: &VerifiedItem, state: &GroupState, ring: &KeyRing| {
        open_group_share(&share, author.identity(), item, state, ring).map(|_| ())
    };
    assert_eq!(open(&s.alice, &one, &s.state, &s.ring), Ok(()));
    assert_eq!(open(&s.alice, &two, &s.state, &s.ring), Err(Error::WrongItem));
    assert_eq!(open(&s.bob, &one, &s.state, &s.ring), Err(Error::WrongSigner));

    // To another group, even one that has the same key bytes.
    let other = Group::new(CLOSED);
    assert_eq!(open(&s.alice, &one, &s.state, &other.ring), Err(Error::DecryptFailed));
    let id = GroupId([0x52; 16]);
    let ring = KeyRing::generate(id).unwrap();
    let list = sign_first_list(&s.owner, CLOSED, &[], &ring).unwrap();
    let state = GroupState::open(&list, id, s.owner.identity()).unwrap();
    assert_eq!(open(&s.alice, &one, &state, &ring), Err(Error::WrongGroup));

    // To a version of the item that has a new content key.
    let new_key = ContentKey::generate().unwrap();
    let edited = seal_item(&s.alice, &new_key, &draft(1), b"", b"").unwrap();
    let edited = verify(&s.alice, &edited.record);
    assert_eq!(open(&s.alice, &edited, &s.state, &s.ring), Err(Error::KeyMismatch));
    // A personal wrap likewise.
    let personal = wrap_personal(&s.alice, item(1), &key).unwrap();
    assert_eq!(err(unwrap_personal(&s.alice, &edited, &personal)), Error::DecryptFailed);
}

#[test]
fn a_former_member_is_reported_as_one() {
    let mut s = Group::new(CLOSED);
    let key = ContentKey::generate().unwrap();
    let share = share_to_group(&s.bob, &s.state, &s.ring, item(1), &key, 1).unwrap();
    let record = seal_item(&s.bob, &key, &draft(1), b"", b"").unwrap().record;
    let v = VerifiedItem::verify(&record, s.bob.identity()).unwrap();
    let ring2 = s.ring.rotate().unwrap();
    let list = s.next_list(&[&s.alice], &ring2).unwrap();
    s.state.advance(&list, s.owner.identity()).unwrap();
    let opened = open_group_share(&share, s.bob.identity(), &v, &s.state, &ring2).unwrap();
    assert!(!opened.author_is_member);
    assert_eq!(opened.key_number, 1);
    // They can no longer make a new one, and the replaced key is not used.
    assert_eq!(
        err(share_to_group(&s.bob, &s.state, &ring2, item(1), &key, 2)),
        Error::NotMember
    );
    assert_eq!(
        err(share_to_group(&s.alice, &s.state, &s.ring, item(1), &key, 2)),
        Error::KeyMismatch
    );
}

#[test]
fn removal_from_a_group() {
    let s = Group::new(CLOSED);
    let alice = (s.alice.user(), s.alice.code());
    let verify = |b: &[u8], k: &AccountKeys| VerifiedRemoval::verify(b, k.identity(), &s.state);

    let own = sign_group_removal(&s.alice, &s.state, alice, item(1), 2, 5).unwrap();
    let own = verify(&own, &s.alice).unwrap();
    assert!(!own.by_owner);
    let by_owner = sign_group_removal(&s.owner, &s.state, alice, item(1), 2, 5).unwrap();
    assert!(verify(&by_owner, &s.owner).unwrap().by_owner);

    // Another member cannot, not even with a modified app.
    assert_eq!(
        err(sign_group_removal(&s.bob, &s.state, alice, item(1), 2, 5)),
        Error::NotOwner
    );
    let theirs = GroupState::open(
        &sign_first_list(&s.bob, CLOSED, &[], &s.ring).unwrap(),
        GROUP,
        s.bob.identity(),
    )
    .unwrap();
    let forged = sign_group_removal(&s.bob, &theirs, alice, item(1), 2, 5).unwrap();
    assert_eq!(err(verify(&forged, &s.bob)), Error::NotOwner);

    // Replaying the old share does not undo it; sharing again does.
    assert!(share_is_live(1, None));
    assert!(!share_is_live(1, Some(&own)));
    assert!(!share_is_live(2, Some(&own)));
    assert!(share_is_live(3, Some(&own)));
}

#[test]
fn an_older_pin_store_is_refused() {
    let me = account(1);
    let mut pins = PinStore::new(me.user());
    pins.pin_first(&VerifiedBundle::parse(account(2).bundle()).unwrap(), 1).unwrap();
    let old = pins.seal(&me).unwrap();
    pins.pin_first(&VerifiedBundle::parse(account(3).bundle()).unwrap(), 2).unwrap();
    assert_eq!(err(PinStore::open(&me, &old, pins.revision())), Error::Rollback);
    assert_eq!(err(PinStore::open(&account(2), &old, 0)), Error::WrongRecipient);
}

#[test]
fn the_account_marker_cannot_be_dropped_or_forged() {
    let a = account(1);
    assert_eq!(err(check_account_marker(&a, None, true)), Error::Downgrade);
    // Another account's marker, and one made under another master key.
    let other = account_marker(&account(2), 1).unwrap();
    assert_eq!(err(check_account_marker(&a, Some(&other), false)), Error::DecryptFailed);
    let forged = AccountKeys::derive(&[0xee; 32], a.user()).unwrap();
    let forged = account_marker(&forged, 1).unwrap();
    assert_eq!(err(check_account_marker(&a, Some(&forged), false)), Error::DecryptFailed);
}

/// One object offered where another belongs, signed by the right person.
#[test]
fn object_types_do_not_mix() {
    let s = Group::new(OPEN);
    let me = s.owner.identity();
    let key = ContentKey::generate().unwrap();
    let mut objects = [
        s.state.list_bytes().to_vec(),
        sign_approval(&s.owner, &s.state, account(4).identity(), 1).unwrap(),
        wrap_ring(&s.owner, &s.state, &s.ring, me).unwrap(),
        seal_item(&s.owner, &key, &draft(1), b"", b"").unwrap().record,
        share_to_group(&s.owner, &s.state, &s.ring, item(1), &key, 1).unwrap(),
        sign_group_removal(&s.owner, &s.state, (me.user(), me.code()), item(1), 1, 1).unwrap(),
    ]
    .to_vec();
    let item = VerifiedItem::verify(&objects[3], me).unwrap();
    let comment = seal_comment(&s.owner, &s.state, &s.ring, &item, CommentId([1; 16]), 1, b"");
    objects.push(comment.unwrap());
    for (i, o) in objects.iter().enumerate() {
        let accepted = [
            GroupState::open(o, GROUP, me).is_ok(),
            s.fresh_state().admit(o, me).is_ok(),
            unwrap_ring(o, &s.owner, me, &s.state).is_ok(),
            VerifiedItem::verify(o, me).is_ok(),
            open_group_share(o, me, &item, &s.state, &s.ring).is_ok(),
            VerifiedRemoval::verify(o, me, &s.state).is_ok(),
            open_comment(o, me, &item, &s.state, &s.ring).is_ok(),
        ];
        for (j, ok) in accepted.into_iter().enumerate() {
            assert_eq!(ok, i == j, "object {i} in place of {j}");
        }
        // Relabelling the type byte does not help: the signature covers a label.
        if i != 3 {
            let mut relabelled = o.clone();
            relabelled[1] = kind::ITEM;
            assert!(VerifiedItem::verify(&relabelled, me).is_err());
        }
    }
}

/// Signed by the right person, but with contents no honest app writes.
fn resign(keys: &AccountKeys, kind: u8, label: &str, body: &[u8]) -> Vec<u8> {
    let mut w = keys.begin(kind);
    w.bytes(body);
    keys.finish(label, w)
}

#[test]
fn a_key_and_its_number_move_together() {
    let s = Group::new(CLOSED);
    let next = |key_number: u32, commitment: &[u8]| {
        // The current list with revision 2, its hash, and the given key fields.
        let now = s.state.list_bytes();
        let body = &now[..now.len() - 64];
        let mut b = body[50..].to_vec();
        b[16..20].copy_from_slice(&key_number.to_be_bytes());
        b[20..28].copy_from_slice(&2u64.to_be_bytes());
        b[30..62].copy_from_slice(commitment);
        let previous = super::super::primitives::hash(labels::HASH_LIST, body);
        b[62..94].copy_from_slice(&previous);
        let list = resign(&s.owner, kind::MEMBER_LIST, labels::SIG_LIST, &b);
        s.fresh_state().advance(&list, s.owner.identity())
    };
    let same = s.state.commitment().to_vec();
    assert_eq!(next(1, &same), Ok(Advance::Advanced { new_key: false }));
    assert_eq!(next(2, &[7; 32]), Ok(Advance::Advanced { new_key: true }));
    assert_eq!(next(1, &[7; 32]), Err(Error::KeyNumberMismatch));
    assert_eq!(next(2, &same), Err(Error::KeyNumberMismatch));
}

#[test]
fn an_approval_from_a_list_we_have_not_seen_waits() {
    let mut s = Group::new(OPEN);
    let mut behind = s.fresh_state();
    let list = s.next_list(&[&s.alice, &s.bob], &s.ring).unwrap();
    s.state.advance(&list, s.owner.identity()).unwrap();
    let approval = sign_approval(&s.alice, &s.state, account(4).identity(), 1).unwrap();
    assert_eq!(err(behind.admit(&approval, s.alice.identity())), Error::Gap);
    behind.advance(&list, s.owner.identity()).unwrap();
    assert!(behind.admit(&approval, s.alice.identity()).is_ok());
}

#[test]
fn signed_records_still_have_to_make_sense() {
    let a = account(2);
    let key = ContentKey::generate().unwrap();
    let live = seal_item(&a, &key, &draft(1), b"", b"").unwrap().record[50..230].to_vec();
    let dead = seal_tombstone(&a, &tombstone(1)).unwrap()[50..230].to_vec();
    let check = |dead_type: bool, body: &[u8]| {
        let bytes = if dead_type {
            resign(&a, kind::TOMBSTONE, labels::SIG_TOMBSTONE, body)
        } else {
            resign(&a, kind::ITEM, labels::SIG_ITEM, body)
        };
        VerifiedItem::verify(&bytes, a.identity()).map(|_| ())
    };
    let with = |body: &[u8], offset: usize, value: u8| {
        let mut b = body.to_vec();
        b[offset - 50] = value;
        b
    };
    assert_eq!(check(false, &live), Ok(()));
    assert_eq!(check(true, &dead), Ok(()));
    let refused = [
        check(false, &with(&live, 93, 1)),   // a live record that says deleted
        check(true, &with(&dead, 93, 0)),    // a deletion that says live
        check(true, &with(&dead, 92, 1)),    // a pinned deletion
        check(true, &with(&dead, 134, 1)),   // a deletion with a content key
        check(true, &with(&dead, 166, 1)),   // a deletion with content
        check(false, &with(&live, 67, 5)),   // a clipboard entry of kind note
        check(false, &with(&live, 92, 2)),   // a boolean of 2
        check(false, &with(&live, 94, 1)),   // a file hash without a file
        check(false, &with(&live, 133, 1)),  // a file too small to be one
        check(false, &with(&live, 68, 0x20)), // a time above 2^53
        check(false, &live[..179]),
    ];
    assert!(refused.iter().all(|r| *r == Err(Error::Malformed)), "{refused:?}");
}

#[test]
fn signed_objects_with_extra_bytes_are_refused() {
    let s = Group::new(OPEN);
    let now = s.state.list_bytes();
    let mut body = now[50..now.len() - 64].to_vec();
    body.push(0);
    let list = resign(&s.owner, kind::MEMBER_LIST, labels::SIG_LIST, &body);
    assert_eq!(err(GroupState::open(&list, GROUP, s.owner.identity())), Error::Malformed);
}

/// Payloads sealed by someone who does hold the keys.
#[test]
fn sealed_payloads_still_have_to_make_sense() {
    use super::super::primitives::{aead_encrypt, derive_key, derive_nonce, labelled, os_random, seal};
    let s = Group::new(CLOSED);
    let real = wrap_ring(&s.alice, &s.state, &s.ring, s.bob.identity()).unwrap();
    let context = &real[..118];
    let ring = |first: u32, base: [u8; 32], keys: &[u8]| {
        let (ct, ss) = s.bob.identity().0.kem.encapsulate(&[5; 64]);
        let payload = [&first.to_be_bytes()[..], &base, keys].concat();
        let sealed = aead_encrypt(
            &derive_key(&ss, labels::KDF_RING_KEY, context),
            &derive_nonce(&ss, labels::KDF_RING_NONCE, context),
            &labelled(labels::AAD_RING, context),
            &payload,
        )
        .unwrap();
        let body = [&context[50..], &ct, &sealed].concat();
        let wrap = resign(&s.alice, kind::RING_WRAP, labels::SIG_RING, &body);
        unwrap_ring(&wrap, &s.bob, s.alice.identity(), &s.state).map(|_| ())
    };
    let key = s.ring.key(1).unwrap().to_vec();
    assert_eq!(ring(1, [0; 32], &key), Ok(()));
    assert_eq!(ring(1, [1; 32], &key), Err(Error::Malformed)); // key 1 follows nothing
    assert_eq!(ring(2, [0; 32], &key), Err(Error::Malformed)); // newer than the wrap says
    assert_eq!(ring(0, [0; 32], &[&key[..], &key].concat()), Err(Error::Malformed)); // no key 0
    assert_eq!(ring(1, [0; 32], &[]), Err(Error::Malformed));
    assert_eq!(ring(1, [0; 32], &[&key[..], &[0]].concat()), Err(Error::Malformed));

    let me = account(1);
    let empty = PinStore::new(me.user()).seal(&me).unwrap();
    let pin = |user: u8| [&[user; 16][..], &[9; 32], &1u64.to_be_bytes(), &[0; 40]].concat();
    let pins = |list: &[u8]| {
        let sealed = seal(&me.pins, labels::AAD_PINS, &empty[..26], list, &mut os_random).unwrap();
        PinStore::open(&me, &[&empty[..26], &sealed].concat(), 0).map(|_| ())
    };
    assert_eq!(pins(&[pin(2), pin(3)].concat()), Ok(()));
    assert_eq!(pins(&[pin(3), pin(2)].concat()), Err(Error::Malformed)); // unsorted
    assert_eq!(pins(&[pin(2), pin(2)].concat()), Err(Error::Malformed)); // repeated
    assert_eq!(pins(&pin(1)), Err(Error::Malformed)); // a pin for ourselves
    assert_eq!(pins(&pin(2)[..95]), Err(Error::Malformed));
}

#[test]
fn a_share_under_a_future_key_number_is_refused() {
    let mut s = Group::new(CLOSED);
    let key = ContentKey::generate().unwrap();
    let old_state = s.fresh_state();
    let ring2 = s.ring.rotate().unwrap();
    let list = s.next_list(&[&s.alice, &s.bob], &ring2).unwrap();
    s.state.advance(&list, s.owner.identity()).unwrap();
    let share = share_to_group(&s.alice, &s.state, &ring2, item(1), &key, 1).unwrap();
    let record = seal_item(&s.alice, &key, &draft(1), b"", b"").unwrap().record;
    let v = VerifiedItem::verify(&record, s.alice.identity()).unwrap();
    // The device holds the new ring but has not taken the list that names it.
    assert_eq!(
        err(open_group_share(&share, s.alice.identity(), &v, &old_state, &ring2)),
        Error::WrongKeyNumber
    );
}

#[test]
fn a_comment_cannot_be_moved_or_reattributed() {
    let mut s = Group::new(CLOSED);
    let key = ContentKey::generate().unwrap();
    let verified = |keys: &AccountKeys, n: u8| {
        let record = seal_item(keys, &key, &draft(n), b"", b"").unwrap().record;
        VerifiedItem::verify(&record, keys.identity()).unwrap()
    };
    let (one, two) = (verified(&s.alice, 1), verified(&s.alice, 2));
    // The same item id under another author is another item.
    let bobs = verified(&s.bob, 1);
    let id = CommentId([1; 16]);
    let comment = seal_comment(&s.bob, &s.state, &s.ring, &one, id, 7, b"hi").unwrap();
    assert_eq!(peek_signer(&comment).unwrap(), (s.bob.user(), s.bob.code()));
    let open = |author: &AccountKeys, on: &VerifiedItem, state: &GroupState, ring: &KeyRing| {
        open_comment(&comment, author.identity(), on, state, ring).map(|c| c.author_is_member)
    };
    assert_eq!(open(&s.bob, &one, &s.state, &s.ring), Ok(true));
    assert_eq!(open(&s.alice, &one, &s.state, &s.ring), Err(Error::WrongSigner));
    assert_eq!(open(&s.bob, &two, &s.state, &s.ring), Err(Error::WrongItem));
    assert_eq!(open(&s.bob, &bobs, &s.state, &s.ring), Err(Error::WrongItem));

    // To another group, and under a key that is not this group's.
    let other = GroupId([0x52; 16]);
    let ring = KeyRing::generate(other).unwrap();
    let list = sign_first_list(&s.owner, CLOSED, &[], &ring).unwrap();
    let state = GroupState::open(&list, other, s.owner.identity()).unwrap();
    assert_eq!(open(&s.bob, &one, &state, &ring), Err(Error::WrongGroup));
    let planted = KeyRing::generate(GROUP).unwrap();
    assert_eq!(open(&s.bob, &one, &s.state, &planted), Err(Error::DecryptFailed));
    assert_eq!(
        err(seal_comment(&s.bob, &s.state, &planted, &one, id, 7, b"hi")),
        Error::KeyMismatch
    );

    // Signed fields changed: key number, comment id, created-at.
    for offset in [69, 70, 158] {
        let mut changed = comment.clone();
        changed[offset] ^= 1;
        assert_eq!(
            err(open_comment(&changed, s.bob.identity(), &one, &s.state, &s.ring)),
            Error::BadSignature
        );
        // Signed again by the author, the body still does not open. A higher
        // key number is refused before that.
        let body = &changed[50..changed.len() - 64];
        let resigned = resign(&s.bob, kind::GROUP_COMMENT, labels::SIG_COMMENT, body);
        let refused = err(open_comment(&resigned, s.bob.identity(), &one, &s.state, &s.ring));
        let expected = if offset == 69 { Error::MissingKey } else { Error::DecryptFailed };
        assert_eq!(refused, expected);
    }

    // After Bob is removed, his old comment opens but says so.
    let behind = s.fresh_state();
    let ring2 = s.ring.rotate().unwrap();
    let list = s.next_list(&[&s.alice], &ring2).unwrap();
    s.state.advance(&list, s.owner.identity()).unwrap();
    assert_eq!(open(&s.bob, &one, &s.state, &ring2), Ok(false));
    assert_eq!(
        err(seal_comment(&s.bob, &s.state, &ring2, &one, id, 7, b"hi")),
        Error::NotMember
    );
    let newer = seal_comment(&s.alice, &s.state, &ring2, &one, id, 7, b"hi").unwrap();
    assert_eq!(
        err(open_comment(&newer, s.alice.identity(), &one, &behind, &ring2)),
        Error::WrongKeyNumber
    );
}

#[test]
fn comment_limits() {
    let s = Group::new(CLOSED);
    let key = ContentKey::generate().unwrap();
    let record = seal_item(&s.alice, &key, &draft(1), b"", b"").unwrap().record;
    let on = VerifiedItem::verify(&record, s.alice.identity()).unwrap();
    let seal = |on: &VerifiedItem, len: usize| {
        seal_comment(&s.bob, &s.state, &s.ring, on, CommentId([1; 16]), 7, &vec![b'x'; len])
    };
    let largest = seal(&on, MAX_COMMENT_LEN).unwrap();
    let mut opened = Vec::new();
    for bytes in [seal(&on, 0).unwrap(), largest.clone()] {
        let c = open_comment(&bytes, s.bob.identity(), &on, &s.state, &s.ring).unwrap();
        opened.push(c.body.len());
    }
    assert_eq!(opened, [0, MAX_COMMENT_LEN]);
    assert_eq!(err(seal(&on, MAX_COMMENT_LEN + 1)), Error::TooLarge);
    let mut longer = largest;
    longer.push(0);
    assert_eq!(
        err(open_comment(&longer, s.bob.identity(), &on, &s.state, &s.ring)),
        Error::TooLarge
    );
    let gone = seal_tombstone(&s.alice, &tombstone(1)).unwrap();
    let gone = VerifiedItem::verify(&gone, s.alice.identity()).unwrap();
    assert_eq!(err(seal(&gone, 1)), Error::Deleted);
}

#[test]
fn settings_are_bound_to_account_revision_and_purpose() {
    let me = account(1);
    let old = seal_settings(&me, 4, b"old").unwrap();
    let new = seal_settings(&me, 5, b"new").unwrap();
    let opened = open_settings(&me, &new, 5).unwrap();
    assert_eq!((opened.revision, opened.settings.as_slice()), (5, &b"new"[..]));
    assert_eq!(err(open_settings(&me, &old, 5)), Error::Rollback);
    // The old contents presented as the newer revision.
    let mut lifted = old.clone();
    lifted[25] = 6;
    assert_eq!(err(open_settings(&me, &lifted, 5)), Error::DecryptFailed);
    assert_eq!(err(open_settings(&account(2), &new, 0)), Error::WrongRecipient);

    // A pin store relabelled as settings, and the reverse.
    let mut pins = PinStore::new(me.user()).seal(&me).unwrap();
    pins[1] = kind::SETTINGS;
    assert_eq!(err(open_settings(&me, &pins, 0)), Error::DecryptFailed);
    let mut settings = new;
    settings[1] = kind::PIN_STORE;
    assert_eq!(err(PinStore::open(&me, &settings, 0)), Error::DecryptFailed);

    assert!(seal_settings(&me, 1, &vec![0; MAX_SETTINGS_LEN]).is_ok());
    assert_eq!(err(seal_settings(&me, 1, &vec![0; MAX_SETTINGS_LEN + 1])), Error::TooLarge);
    assert_eq!(
        err(open_settings(&me, &[&[3, kind::SETTINGS][..], &vec![0; 70_000]].concat(), 0)),
        Error::TooLarge
    );
}
