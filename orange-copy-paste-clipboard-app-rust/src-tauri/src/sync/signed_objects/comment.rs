//! Comments that members of a group write on the items in it.

use zeroize::Zeroizing;

use super::{
    encoding::kind,
    identity::{open_signed, SIGNATURE_LEN},
    labels,
    primitives::{derive_key, open, os_random, seal, Fill, SEAL_OVERHEAD},
    AccountKeys, Error, KeyRing, GroupId, GroupState, TrustedIdentity, UserId, VerifiedItem,
};

/// Largest plaintext comment.
pub const MAX_COMMENT_LEN: usize = 8 * 1024;
const CONTEXT_LEN: usize = 2 + 48 + 16 + 4 + 16 + 65 + 8;
const MAX_LEN: usize = CONTEXT_LEN + MAX_COMMENT_LEN + SEAL_OVERHEAD + SIGNATURE_LEN;

/// A comment id: the 16 bytes of a UUID chosen by the author's app.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CommentId(pub [u8; 16]);

/// A comment that was checked and opened.
pub struct OpenedComment {
    /// Unique only together with `author`: treat a second comment with the same
    /// pair as a replay.
    pub id: CommentId,
    pub author: UserId,
    pub created_at_ms: u64,
    pub key_number: u32,
    pub body: Zeroizing<Vec<u8>>,
    /// Whether the author is a member now. As with a share, a former member
    /// still knows the old Group Keys: show their comment only if this device
    /// already had it.
    pub author_is_member: bool,
}

/// Write a comment on an item in a group, under the group's newest key.
pub fn seal_comment(
    author: &AccountKeys,
    state: &GroupState,
    ring: &KeyRing,
    on: &VerifiedItem,
    id: CommentId,
    created_at_ms: u64,
    body: &[u8],
) -> Result<Vec<u8>, Error> {
    seal_comment_with(author, state, ring, on, id, created_at_ms, body, &mut os_random)
}

#[allow(clippy::too_many_arguments)] // the public function plus the random source
pub(super) fn seal_comment_with(
    author: &AccountKeys,
    state: &GroupState,
    ring: &KeyRing,
    on: &VerifiedItem,
    id: CommentId,
    created_at_ms: u64,
    body: &[u8],
    random: &mut Fill,
) -> Result<Vec<u8>, Error> {
    if body.len() > MAX_COMMENT_LEN {
        return Err(Error::TooLarge);
    }
    if on.header().deleted {
        return Err(Error::Deleted);
    }
    if !state.is_member(author.identity()) {
        return Err(Error::NotMember);
    }
    if !ring.matches(state) {
        return Err(Error::KeyMismatch);
    }
    let mut w = author.begin(kind::GROUP_COMMENT);
    w.bytes(&state.group().0)
        .u32(ring.number())
        .bytes(&id.0)
        .bytes(&on.context())
        .counter(created_at_ms)?;
    let key = derive_key(ring.key(ring.number())?, labels::KDF_COMMENT, w.as_slice());
    let sealed = seal(&key, labels::AAD_COMMENT, w.as_slice(), body, random)?;
    w.bytes(&sealed);
    Ok(author.finish(labels::SIG_COMMENT, w))
}

/// Open a comment the server returned for the item `on`.
pub fn open_comment(
    bytes: &[u8],
    author: &TrustedIdentity,
    on: &VerifiedItem,
    state: &GroupState,
    ring: &KeyRing,
) -> Result<OpenedComment, Error> {
    let (signed, mut r) =
        open_signed(bytes, kind::GROUP_COMMENT, labels::SIG_COMMENT, MAX_LEN, author)?;
    let group = GroupId(r.array()?);
    let key_number = r.u32()?;
    let id = CommentId(r.array()?);
    let item: [u8; 65] = r.array()?;
    let created_at_ms = r.counter()?;
    let sealed = r.take(r.remaining())?;

    if group != state.group() || group != ring.group() {
        return Err(Error::WrongGroup);
    }
    if item != on.context() {
        return Err(Error::WrongItem);
    }
    if key_number > state.key_number() {
        return Err(Error::WrongKeyNumber);
    }
    let context = &signed[..CONTEXT_LEN];
    let key = derive_key(ring.key(key_number)?, labels::KDF_COMMENT, context);
    Ok(OpenedComment {
        id,
        author: author.user(),
        created_at_ms,
        key_number,
        body: open(&key, labels::AAD_COMMENT, context, sealed)?,
        author_is_member: state.is_member(author),
    })
}
