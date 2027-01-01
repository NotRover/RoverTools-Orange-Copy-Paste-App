//! Cryptography of sync protocol v3.
//!
//! Pure functions and types: no network, no disk, no logging, no globals. The
//! byte layouts are written down in FORMAT.md.
//!
//! The server is treated as hostile. Two rules follow, and the types enforce
//! both:
//!
//! - Nothing is verified against a key the server supplied. Every function that
//!   checks a signature or wraps a key takes a [`TrustedIdentity`], which comes
//!   only from the account's own keys or from the user's pins.
//! - Nothing is read out of a signed object before its signature is checked.
//!   The one exception, [`peek_signer`], says which identity to look up and is
//!   checked again during verification.

mod comment;
mod encoding;
mod error;
mod identity;
mod item;
mod labels;
mod marker;
mod pins;
mod primitives;
mod ring;
mod settings;
mod share;
mod group;
mod xwing;

#[cfg(test)]
mod tests;

#[cfg(test)]
pub(crate) use primitives::repeatable_random;

pub use comment::{open_comment, seal_comment, CommentId, OpenedComment, MAX_COMMENT_LEN};
pub use error::Error;
pub use identity::{
    comparison_code, peek_signer, AccountKeys, IdentityCode, GroupId, TrustedIdentity, UserId,
    VerifiedBundle, BUNDLE_LEN,
};
pub use item::{
    peek_updated_at, seal_blob, seal_item, seal_tombstone, BlobRef, ContentKey, EntryType, Freshness, ItemDraft,
    ItemHeader, ItemId, ItemKind, ItemMark, ItemRef, OpenedItem, SealedItem, TombstoneDraft,
    VerifiedItem, MAX_BLOB_LEN, MAX_CONTENT_LEN, MAX_METADATA_LEN,
};
pub use marker::{account_marker, check_account_marker, AccountVersion};
pub use pins::{Pin, PinStatus, PinStore, MAX_PINS};
pub use ring::{unwrap_ring, wrap_ring, KeyRing, MAX_RING_KEYS};
pub use settings::{open_settings, seal_settings, OpenedSettings, MAX_SETTINGS_LEN};
pub use share::{
    open_group_share, share_is_live, share_to_group, sign_own_removal, sign_group_removal,
    unwrap_personal, wrap_personal, OpenedShare, VerifiedRemoval, VerifiedShare,
};
pub use group::{
    sign_approval, sign_first_list, sign_next_list, Advance, ApprovalPolicy, Member, Role,
    GroupSettings, GroupState, MAX_MEMBERS,
};
