//! The key agreement as a ring wrap uses it. Most tests sign the changed wrap
//! again as its real sender, so only the layers under the signature are left to
//! refuse it.

use zeroize::Zeroizing;

use super::super::{
    encoding::kind,
    labels,
    primitives::{aead_encrypt, derive_key, derive_nonce, labelled},
    ring::wrap_ring_with,
};
use super::xwing_draft::{unhex, LOW_ORDER};
use super::*;

/// The sender's X25519 key inside the X-Wing ciphertext.
const EPHEMERAL: std::ops::Range<usize> = 1206..1238;

fn resigned(s: &Group, wrap: &[u8], change: impl Fn(&mut [u8])) -> Vec<u8> {
    let mut bytes = wrap.to_vec();
    change(&mut bytes);
    let mut w = s.alice.begin(kind::RING_WRAP);
    w.bytes(&bytes[50..bytes.len() - 64]);
    s.alice.finish(labels::SIG_RING, w)
}

fn open(s: &Group, wrap: &[u8], me: &AccountKeys) -> Error {
    err(unwrap_ring(wrap, me, s.alice.identity(), &s.state))
}

fn for_bob(s: &Group) -> Vec<u8> {
    wrap_ring(&s.alice, &s.state, &s.ring, s.bob.identity()).unwrap()
}

#[test]
fn sizes_are_the_documented_ones() {
    let s = Group::new(CLOSED);
    assert_eq!((BUNDLE_LEN, s.bob.bundle().len()), (1330, 1330));
    assert_eq!(for_bob(&s).len(), 1354 + 32);
}

#[test]
fn every_wrap_has_a_new_ephemeral_key() {
    let s = Group::new(CLOSED);
    let (a, b) = (for_bob(&s), for_bob(&s));
    assert_ne!(a[EPHEMERAL], b[EPHEMERAL]);
    assert_ne!(a[118..1206], b[118..1206]);
}

#[test]
fn a_swapped_ephemeral_key_is_refused() {
    let s = Group::new(CLOSED);
    let (wrap, other) = (for_bob(&s), for_bob(&s));
    let mut unsigned = wrap.clone();
    unsigned[EPHEMERAL].copy_from_slice(&other[EPHEMERAL]);
    assert_eq!(open(&s, &unsigned, &s.bob), Error::BadSignature);
    let swapped = resigned(&s, &wrap, |b| b[EPHEMERAL].copy_from_slice(&other[EPHEMERAL]));
    assert_eq!(open(&s, &swapped, &s.bob), Error::DecryptFailed);
    // The ML-KEM half alone, from another wrap for the same person.
    let swapped = resigned(&s, &wrap, |b| b[118..1206].copy_from_slice(&other[118..1206]));
    assert_eq!(open(&s, &swapped, &s.bob), Error::DecryptFailed);
    // Another spelling of the same point. X25519 gives the same result, so only
    // the combiner, which hashes the key as sent, tells them apart.
    let respelled = resigned(&s, &wrap, |b| b[1237] ^= 0x80);
    assert_eq!(open(&s, &respelled, &s.bob), Error::DecryptFailed);
}

#[test]
fn a_low_order_ephemeral_key_is_refused() {
    let s = Group::new(CLOSED);
    let wrap = for_bob(&s);
    for point in LOW_ORDER.map(unhex) {
        let forged = resigned(&s, &wrap, |b| b[EPHEMERAL].copy_from_slice(&point));
        assert_eq!(open(&s, &forged, &s.bob), Error::DecryptFailed);
    }
}

#[test]
fn the_wrong_recipient_cannot_open_a_wrap() {
    let s = Group::new(CLOSED);
    let wrap = for_bob(&s);
    assert_eq!(open(&s, &wrap, &s.owner), Error::WrongRecipient);
    // Readdressed to the owner by the sender's own signature.
    let readdressed = resigned(&s, &wrap, |b| {
        b[70..86].copy_from_slice(&s.owner.user().0);
        b[86..118].copy_from_slice(&s.owner.code().0);
    });
    assert_eq!(open(&s, &readdressed, &s.owner), Error::DecryptFailed);
    assert_eq!(open(&s, &readdressed, &s.bob), Error::WrongRecipient);
}

/// Built by hand from FORMAT.md, so the header cannot fall out of the key, the
/// nonce or the additional data unnoticed.
#[test]
fn the_wrap_key_binds_the_header() {
    let s = Group::new(CLOSED);
    let fixed = &mut |out: &mut [u8]| {
        out.fill(9);
        Ok(())
    };
    let wrap = wrap_ring_with(&s.alice, &s.state, &s.ring, s.bob.identity(), fixed).unwrap();
    let (ct, ss) = s.bob.identity().0.kem.encapsulate(&[9; 64]);
    let ss: Zeroizing<[u8; 32]> = ss;
    let header = &wrap[..118];
    let payload = [&1u32.to_be_bytes()[..], &[0; 32], s.ring.key(1).unwrap().as_ref()].concat();
    let sealed = aead_encrypt(
        &derive_key(&ss, labels::KDF_RING_KEY, header),
        &derive_nonce(&ss, labels::KDF_RING_NONCE, header),
        &labelled(labels::AAD_RING, header),
        &payload,
    )
    .unwrap();
    assert_eq!(wrap[118..1238], ct[..]);
    assert_eq!(wrap[1238..wrap.len() - 64], sealed[..]);
}
