//! Group Keys and how they travel between members.
//!
//! A group's keys are numbered from 1. The signed member list holds one
//! 32-byte commitment, and the commitments form a chain:
//!
//! ```text
//! C(0) = 32 zero bytes
//! C(n) = hash(group || n || key n || C(n-1))
//! ```
//!
//! Checking the newest commitment therefore checks every older key handed over
//! with it, and the list stays the same size however often the key changes.

use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

use super::{
    encoding::{kind, Reader},
    identity::{open_signed, SIGNATURE_LEN},
    labels,
    primitives::{
        aead_decrypt, aead_encrypt, derive_key, derive_nonce, hash, labelled, os_random, Fill,
        Key32, TAG_LEN,
    },
    xwing::CIPHERTEXT_LEN,
    AccountKeys, Error, IdentityCode, GroupId, GroupState, TrustedIdentity, UserId,
};

/// Most keys one ring can hold.
pub const MAX_RING_KEYS: usize = 4096;
const CONTEXT_LEN: usize = 2 + 48 + 16 + 4 + 48;
const PAYLOAD_FIXED_LEN: usize = 4 + 32;
const MAX_WRAP_LEN: usize =
    CONTEXT_LEN + CIPHERTEXT_LEN + PAYLOAD_FIXED_LEN + MAX_RING_KEYS * 32 + TAG_LEN + SIGNATURE_LEN;

/// The Group Keys this account holds for one group, oldest first and without
/// gaps. No `Debug` on purpose.
pub struct KeyRing {
    group: GroupId,
    first: u32,
    /// Commitment of the key before `first`; zeros when `first` is 1.
    base: [u8; 32],
    keys: Vec<Key32>,
}

impl KeyRing {
    /// Key number 1 of a new group.
    pub fn generate(group: GroupId) -> Result<Self, Error> {
        Self::generate_with(group, &mut os_random)
    }

    pub(super) fn generate_with(group: GroupId, random: &mut Fill) -> Result<Self, Error> {
        Ok(Self { group, first: 1, base: [0; 32], keys: vec![random_key(random)?] })
    }

    /// The same ring with one new key added. Sign and send a list with it
    /// before using it: until the server accepts that list, it is a proposal.
    pub fn rotate(&self) -> Result<Self, Error> {
        self.rotate_with(&mut os_random)
    }

    pub(super) fn rotate_with(&self, random: &mut Fill) -> Result<Self, Error> {
        if self.keys.len() >= MAX_RING_KEYS || self.number() == u32::MAX {
            return Err(Error::TooLarge);
        }
        let mut next = self.starting_at(self.first)?;
        next.keys.push(random_key(random)?);
        Ok(next)
    }

    /// The ring without the keys before `first`, for a member who should not
    /// read older items.
    pub fn starting_at(&self, first: u32) -> Result<Self, Error> {
        let skip = first.checked_sub(self.first).ok_or(Error::MissingKey)? as usize;
        if skip >= self.keys.len() {
            return Err(Error::MissingKey);
        }
        let (dropped, kept) = self.keys.split_at(skip);
        Ok(Self {
            group: self.group,
            first,
            base: extend(self.group, self.first, self.base, dropped),
            keys: kept.to_vec(),
        })
    }

    pub fn group(&self) -> GroupId {
        self.group
    }

    /// Number of the oldest key held.
    pub fn first_number(&self) -> u32 {
        self.first
    }

    /// Number of the newest key.
    pub fn number(&self) -> u32 {
        // The ring is never empty and never longer than MAX_RING_KEYS.
        self.first + (self.keys.len() as u32 - 1)
    }

    /// Whether the ring holds the key items were shared under at `number`.
    pub fn has(&self, number: u32) -> bool {
        self.key(number).is_ok()
    }

    pub(super) fn key(&self, number: u32) -> Result<&Key32, Error> {
        number
            .checked_sub(self.first)
            .and_then(|i| self.keys.get(i as usize))
            .ok_or(Error::MissingKey)
    }

    pub(super) fn commitment(&self) -> [u8; 32] {
        extend(self.group, self.first, self.base, &self.keys)
    }

    /// Whether the newest key is the one the owner's list names.
    pub fn matches(&self, state: &GroupState) -> bool {
        self.group == state.group()
            && self.number() == state.key_number()
            && bool::from(self.commitment().ct_eq(state.commitment()))
    }
}

fn random_key(random: &mut Fill) -> Result<Key32, Error> {
    let mut key = Zeroizing::new([0u8; 32]);
    random(key.as_mut())?;
    Ok(key)
}

/// Run the commitment chain over `keys`. A commitment is a hash over 32 random
/// bytes, so publishing it says nothing about the key.
fn extend(group: GroupId, first: u32, base: [u8; 32], keys: &[Key32]) -> [u8; 32] {
    let mut commitment = base;
    for (number, key) in (first..).zip(keys) {
        let mut data = Zeroizing::new([0u8; 16 + 4 + 32 + 32]);
        data[..16].copy_from_slice(&group.0);
        data[16..20].copy_from_slice(&number.to_be_bytes());
        data[20..52].copy_from_slice(key.as_ref());
        data[52..].copy_from_slice(&commitment);
        commitment = hash(labels::HASH_GROUP_KEY, data.as_ref());
    }
    commitment
}

/// Wrap a ring for one member. Refuses anyone who is not on the owner's list or
/// admitted by a valid approval, whatever the server says.
pub fn wrap_ring(
    sender: &AccountKeys,
    state: &GroupState,
    ring: &KeyRing,
    recipient: &TrustedIdentity,
) -> Result<Vec<u8>, Error> {
    wrap_ring_with(sender, state, ring, recipient, &mut os_random)
}

pub(super) fn wrap_ring_with(
    sender: &AccountKeys,
    state: &GroupState,
    ring: &KeyRing,
    recipient: &TrustedIdentity,
    random: &mut Fill,
) -> Result<Vec<u8>, Error> {
    if !state.is_listed(sender.identity()) || !state.is_member(recipient) {
        return Err(Error::NotMember);
    }
    if !ring.matches(state) {
        return Err(Error::KeyMismatch);
    }
    let mut payload = Zeroizing::new(Vec::with_capacity(PAYLOAD_FIXED_LEN + ring.keys.len() * 32));
    payload.extend_from_slice(&ring.first.to_be_bytes());
    payload.extend_from_slice(&ring.base);
    for key in &ring.keys {
        payload.extend_from_slice(key.as_ref());
    }

    let mut w = sender.begin(kind::RING_WRAP);
    w.bytes(&ring.group.0)
        .u32(ring.number())
        .bytes(&recipient.user().0)
        .bytes(&recipient.code().0);
    let mut seed = Zeroizing::new([0u8; 64]);
    random(seed.as_mut())?;
    let (kem_ct, secret) = recipient.0.kem.encapsulate(&seed);
    let sealed = {
        let (key, nonce) = wrap_key(&secret, w.as_slice());
        aead_encrypt(&key, &nonce, &labelled(labels::AAD_RING, w.as_slice()), &payload)?
    };
    w.bytes(&kem_ct).bytes(&sealed);
    Ok(sender.finish(labels::SIG_RING, w))
}

/// Open a wrap meant for this account.
///
/// Checks, in order: signature, group, recipient, key number, that sender and
/// recipient are members, decryption, and that the keys are the ones the
/// owner's list commits to.
pub fn unwrap_ring(
    bytes: &[u8],
    me: &AccountKeys,
    sender: &TrustedIdentity,
    state: &GroupState,
) -> Result<KeyRing, Error> {
    let (body, mut r) =
        open_signed(bytes, kind::RING_WRAP, labels::SIG_RING, MAX_WRAP_LEN, sender)?;
    let group = GroupId(r.array()?);
    let number = r.u32()?;
    let recipient = (UserId(r.array()?), IdentityCode(r.array()?));
    let kem_ct = r.array::<CIPHERTEXT_LEN>()?;
    let sealed = r.take(r.remaining())?;

    if group != state.group() {
        return Err(Error::WrongGroup);
    }
    if recipient != (me.user(), me.code()) {
        return Err(Error::WrongRecipient);
    }
    if number != state.key_number() {
        return Err(Error::WrongKeyNumber);
    }
    if !state.is_listed(sender) || !state.is_member(me.identity()) {
        return Err(Error::NotMember);
    }

    let context = &body[..CONTEXT_LEN];
    let (key, nonce) = wrap_key(&*me.kem.decapsulate(&kem_ct)?, context);
    let payload = aead_decrypt(&key, &nonce, &labelled(labels::AAD_RING, context), sealed)?;

    let mut r = Reader::new(&payload);
    let first = r.u32()?;
    let base = r.array()?;
    let count = number
        .checked_sub(first)
        .and_then(|n| n.checked_add(1))
        .ok_or(Error::Malformed)? as usize;
    if first == 0 || (first == 1) != (base == [0; 32]) || count > MAX_RING_KEYS {
        return Err(Error::Malformed);
    }
    let mut keys = Vec::with_capacity(count);
    for _ in 0..count {
        keys.push(Zeroizing::new(r.array()?));
    }
    r.finish()?;
    let ring = KeyRing { group, first, base, keys };
    if !ring.matches(state) {
        return Err(Error::KeyMismatch);
    }
    Ok(ring)
}

/// Each encapsulation gives a new secret that seals exactly one message, so the
/// nonce is derived with the key and does not need to be sent.
fn wrap_key(secret: &[u8; 32], context: &[u8]) -> (Key32, [u8; 12]) {
    (
        derive_key(secret, labels::KDF_RING_KEY, context),
        derive_nonce(secret, labels::KDF_RING_NONCE, context),
    )
}
