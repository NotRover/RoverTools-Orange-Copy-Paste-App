//! Handing an item's content key to its author's own devices and to spaces, and
//! taking an item out of a space again.

use super::{
    encoding::{kind, Reader, Writer},
    identity::{open_signed, SIGNATURE_LEN},
    item::item_context,
    labels,
    primitives::{derive_key, open, os_random, seal, Fill, SEAL_OVERHEAD},
    AccountKeys, ContentKey, EntryType, Error, IdentityCode, ItemId, ItemRef, KeyRing, SpaceId,
    SpaceState, TrustedIdentity, UserId, VerifiedItem,
};

const SEALED_KEY_LEN: usize = 32 + SEAL_OVERHEAD;
const PERSONAL_LEN: usize = 2 + SEALED_KEY_LEN;
const SHARE_CONTEXT_LEN: usize = 2 + 48 + 16 + 4 + 17 + 32 + 8;
const SHARE_LEN: usize = SHARE_CONTEXT_LEN + SEALED_KEY_LEN + SIGNATURE_LEN;
const REMOVAL_LEN: usize = 2 + 48 + 16 + 48 + 17 + 8 + 8 + SIGNATURE_LEN;

/// Wrap a content key for the author's own devices.
///
/// Needs no signature: only this account can derive the wrapping key, and the
/// signed item record names the content key it has to match.
pub fn wrap_personal(author: &AccountKeys, item: ItemRef, key: &ContentKey) -> Result<Vec<u8>, Error> {
    wrap_personal_with(author, item, key, &mut os_random)
}

pub(super) fn wrap_personal_with(
    author: &AccountKeys,
    item: ItemRef,
    key: &ContentKey,
    random: &mut Fill,
) -> Result<Vec<u8>, Error> {
    let context = personal_context(author, item, &key.commitment());
    let wrapping = derive_key(&author.personal, labels::KDF_PERSONAL_ITEM, &context);
    let sealed = seal(&wrapping, labels::AAD_PERSONAL, &context, key.0.as_ref(), random)?;
    let mut w = Writer::object(kind::PERSONAL_WRAP);
    w.bytes(&sealed);
    Ok(w.into_vec())
}

/// Open the personal wrap of one of this account's own items.
pub fn unwrap_personal(
    me: &AccountKeys,
    item: &VerifiedItem,
    bytes: &[u8],
) -> Result<ContentKey, Error> {
    let header = item.header();
    if header.deleted {
        return Err(Error::Deleted);
    }
    if (header.author, header.author_code) != (me.user(), me.code()) {
        return Err(Error::WrongSigner);
    }
    let mut r = Reader::object(bytes, kind::PERSONAL_WRAP, PERSONAL_LEN)?;
    let sealed = r.take(SEALED_KEY_LEN)?;
    r.finish()?;
    let context = personal_context(me, header.item, &item.key_commitment);
    let wrapping = derive_key(&me.personal, labels::KDF_PERSONAL_ITEM, &context);
    open_content_key(&wrapping, labels::AAD_PERSONAL, &context, sealed, &item.key_commitment)
}

fn personal_context(author: &AccountKeys, item: ItemRef, commitment: &[u8; 32]) -> Vec<u8> {
    let mut w = Writer::object(kind::PERSONAL_WRAP);
    w.bytes(&item_context(author.user(), author.code(), item)).bytes(commitment);
    w.into_vec()
}

fn open_content_key(
    wrapping: &[u8; 32],
    label: &str,
    context: &[u8],
    sealed: &[u8],
    commitment: &[u8; 32],
) -> Result<ContentKey, Error> {
    let plain = open(wrapping, label, context, sealed)?;
    let key = ContentKey(zeroize::Zeroizing::new(Reader::new(&plain).array()?));
    key.check(commitment)?;
    Ok(key)
}

/// Share an item into a space, under its newest key. Refused unless the ring
/// holds the key the owner's list names, so nothing is ever encrypted under a
/// planted key or one already replaced.
///
/// The result names only this space, so its members learn nothing about others.
/// `share_seq` counts shares and removals of this item in this space, from 1;
/// give each new one the highest number known plus one.
pub fn share_to_space(
    author: &AccountKeys,
    state: &SpaceState,
    ring: &KeyRing,
    item: ItemRef,
    key: &ContentKey,
    share_seq: u64,
) -> Result<Vec<u8>, Error> {
    share_to_space_with(author, state, ring, item, key, share_seq, &mut os_random)
}

pub(super) fn share_to_space_with(
    author: &AccountKeys,
    state: &SpaceState,
    ring: &KeyRing,
    item: ItemRef,
    key: &ContentKey,
    share_seq: u64,
    random: &mut Fill,
) -> Result<Vec<u8>, Error> {
    if !state.is_member(author.identity()) {
        return Err(Error::NotMember);
    }
    if !ring.matches(state) {
        return Err(Error::KeyMismatch);
    }
    let mut w = author.begin(kind::SPACE_SHARE);
    w.bytes(&ring.space().0)
        .u32(ring.number())
        .bytes(&item.id.0)
        .u8(item.entry_type.to_byte())
        .bytes(&key.commitment())
        .counter(positive(share_seq)?)?;
    let wrapping = derive_key(ring.key(ring.number())?, labels::KDF_SHARE, w.as_slice());
    let sealed = seal(&wrapping, labels::AAD_SHARE, w.as_slice(), key.0.as_ref(), random)?;
    w.bytes(&sealed);
    Ok(author.finish(labels::SIG_SHARE, w))
}

/// A share that was checked and opened.
pub struct OpenedShare {
    pub key: ContentKey,
    pub key_number: u32,
    pub share_seq: u64,
    /// Whether the author is a member now. A former member still knows the old
    /// Space Keys, so with the server's help they could add items after leaving.
    /// Show an item from a former member only if this device already had it.
    pub author_is_member: bool,
}

/// What a share says, once its signature has been checked. Reading it takes no
/// Space Key, so the author's other devices can follow where an item is shared
/// while they wait for one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VerifiedShare {
    pub space: SpaceId,
    pub key_number: u32,
    pub item: ItemRef,
    pub share_seq: u64,
    commitment: [u8; 32],
}

impl VerifiedShare {
    pub fn verify(bytes: &[u8], author: &TrustedIdentity) -> Result<Self, Error> {
        Ok(read_share(bytes, author)?.0)
    }

    /// Whether this shares the version `item`, and not an older one whose
    /// content key has been replaced.
    pub fn is_for(&self, item: &VerifiedItem) -> bool {
        self.item == item.header().item && self.commitment == item.key_commitment
    }
}

/// The share, the bytes its key is sealed under, and the sealed key.
fn read_share<'a>(
    bytes: &'a [u8],
    author: &TrustedIdentity,
) -> Result<(VerifiedShare, &'a [u8], &'a [u8]), Error> {
    let (body, mut r) =
        open_signed(bytes, kind::SPACE_SHARE, labels::SIG_SHARE, SHARE_LEN, author)?;
    let share = VerifiedShare {
        space: SpaceId(r.array()?),
        key_number: r.u32()?,
        item: ItemRef { id: ItemId(r.array()?), entry_type: EntryType::from_byte(r.u8()?)? },
        commitment: r.array()?,
        share_seq: positive(r.counter()?)?,
    };
    let sealed = r.take(SEALED_KEY_LEN)?;
    r.finish()?;
    Ok((share, &body[..SHARE_CONTEXT_LEN], sealed))
}

/// Open an item's share in one space.
pub fn open_space_share(
    bytes: &[u8],
    author: &TrustedIdentity,
    item: &VerifiedItem,
    state: &SpaceState,
    ring: &KeyRing,
) -> Result<OpenedShare, Error> {
    let (share, context, sealed) = read_share(bytes, author)?;
    let VerifiedShare { space, key_number, item: item_ref, share_seq, commitment } = share;
    if space != state.space() || space != ring.space() {
        return Err(Error::WrongSpace);
    }
    let header = item.header();
    if header.deleted {
        return Err(Error::Deleted);
    }
    if (header.author, header.author_code, header.item) != (author.user(), author.code(), item_ref) {
        return Err(Error::WrongItem);
    }
    // The share of an older version of the item, whose key has been replaced.
    if commitment != item.key_commitment {
        return Err(Error::KeyMismatch);
    }
    if key_number > state.key_number() {
        return Err(Error::WrongKeyNumber);
    }
    let wrapping = derive_key(ring.key(key_number)?, labels::KDF_SHARE, context);
    Ok(OpenedShare {
        key: open_content_key(&wrapping, labels::AAD_SHARE, context, sealed, &commitment)?,
        key_number,
        share_seq,
        author_is_member: state.is_member(author),
    })
}

/// A checked removal of one item from one space.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VerifiedRemoval {
    pub space: SpaceId,
    pub author: UserId,
    pub author_code: IdentityCode,
    pub item: ItemRef,
    pub share_seq: u64,
    pub removed_at_ms: u64,
    /// Taken down by the space's owner and not by the item's author.
    pub by_owner: bool,
}

/// Take an item out of a space: the author's own, or anyone's if `signer` owns
/// the space. `share_seq` is the highest number known for the item there, plus
/// one.
pub fn sign_space_removal(
    signer: &AccountKeys,
    state: &SpaceState,
    author: (UserId, IdentityCode),
    item: ItemRef,
    share_seq: u64,
    now_ms: u64,
) -> Result<Vec<u8>, Error> {
    if author != (signer.user(), signer.code()) && !state.is_owner(signer.identity()) {
        return Err(Error::NotOwner);
    }
    sign_removal(signer, state.space(), author, item, share_seq, now_ms)
}

/// Take one's own item out of a space. Needs no member list, because an author
/// may do this after leaving the space or after it was deleted.
pub fn sign_own_removal(
    author: &AccountKeys,
    space: SpaceId,
    item: ItemRef,
    share_seq: u64,
    now_ms: u64,
) -> Result<Vec<u8>, Error> {
    sign_removal(author, space, (author.user(), author.code()), item, share_seq, now_ms)
}

fn sign_removal(
    signer: &AccountKeys,
    space: SpaceId,
    author: (UserId, IdentityCode),
    item: ItemRef,
    share_seq: u64,
    now_ms: u64,
) -> Result<Vec<u8>, Error> {
    let mut w = signer.begin(kind::SPACE_REMOVAL);
    w.bytes(&space.0)
        .bytes(&item_context(author.0, author.1, item))
        .counter(positive(share_seq)?)?
        .counter(now_ms)?;
    Ok(signer.finish(labels::SIG_REMOVAL, w))
}

impl VerifiedRemoval {
    /// Check a removal: signed by the item's author or by the space's owner.
    pub fn verify(bytes: &[u8], signer: &TrustedIdentity, state: &SpaceState) -> Result<Self, Error> {
        let removal = Self::read(bytes, signer)?;
        if removal.space != state.space() {
            return Err(Error::WrongSpace);
        }
        if removal.by_owner && !state.is_owner(signer) {
            return Err(Error::NotOwner);
        }
        Ok(removal)
    }

    /// Check an author's removal of their own item. Takes no member list, so it
    /// also works for a space this device can no longer read.
    pub fn verify_by_author(bytes: &[u8], author: &TrustedIdentity) -> Result<Self, Error> {
        let removal = Self::read(bytes, author)?;
        if removal.by_owner {
            return Err(Error::NotOwner);
        }
        Ok(removal)
    }

    fn read(bytes: &[u8], signer: &TrustedIdentity) -> Result<Self, Error> {
        let (_, mut r) =
            open_signed(bytes, kind::SPACE_REMOVAL, labels::SIG_REMOVAL, REMOVAL_LEN, signer)?;
        let space = SpaceId(r.array()?);
        let author = UserId(r.array()?);
        let author_code = IdentityCode(r.array()?);
        let item = ItemRef { id: ItemId(r.array()?), entry_type: EntryType::from_byte(r.u8()?)? };
        let share_seq = positive(r.counter()?)?;
        let removed_at_ms = r.counter()?;
        r.finish()?;
        let by_author = (author, author_code) == (signer.user(), signer.code());
        Ok(Self { space, author, author_code, item, share_seq, removed_at_ms, by_owner: !by_author })
    }
}

/// Whether a share still stands, given the highest-numbered removal known for
/// the same author, item and space. Keep that removal: it is what stops the
/// server from bringing the old share back. On a tie, the removal wins.
pub fn share_is_live(share_seq: u64, removal: Option<&VerifiedRemoval>) -> bool {
    removal.is_none_or(|r| share_seq > r.share_seq)
}

fn positive(seq: u64) -> Result<u64, Error> {
    if seq == 0 {
        Err(Error::Malformed)
    } else {
        Ok(seq)
    }
}
