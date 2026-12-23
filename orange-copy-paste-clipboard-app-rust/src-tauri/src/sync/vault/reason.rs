//! Why something was not done. Codes are stable and carry no data, so they can
//! go into a log, a receipt or the event catalogue as they are.

use std::fmt;

use super::super::signed_objects::{Error, SpaceId};

/// Why a pulled row, a live event or a comment was not applied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    AlreadyHave,
    BadSignature,
    DecryptFailed,
    HiddenHere,
    KeyMissing,
    LocalNewer,
    UnknownAuthor,
    UnsupportedFormat,
    // Not in the catalogue yet.
    /// Another account's copy of this id is held. One of the two is not genuine.
    AuthorConflict,
    /// Written after the author left the space, as far as that can be known.
    FormerMember,
    /// The signer's identity is not the one the user pinned.
    IdentityChanged,
    /// The author was never on the space's member list.
    NotAMember,
    /// The author or the owner took this item out of the space.
    NotShared,
    /// Format 2 data for an account or an item known to have moved to format 3.
    OldFormat,
    /// The plain fields or a share say something else than the signed record.
    RecordMismatch,
    /// Removed from a space without the signature that needs.
    UnsignedRemoval,
    /// The author signed two different records for one version.
    VersionConflict,
}

impl Reason {
    pub const ALL: [Self; 17] = [
        Self::AlreadyHave,
        Self::BadSignature,
        Self::DecryptFailed,
        Self::HiddenHere,
        Self::KeyMissing,
        Self::LocalNewer,
        Self::UnknownAuthor,
        Self::UnsupportedFormat,
        Self::AuthorConflict,
        Self::FormerMember,
        Self::IdentityChanged,
        Self::NotAMember,
        Self::NotShared,
        Self::OldFormat,
        Self::RecordMismatch,
        Self::UnsignedRemoval,
        Self::VersionConflict,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Self::AlreadyHave => "already_have",
            Self::BadSignature => "bad_signature",
            Self::DecryptFailed => "decrypt_failed",
            Self::HiddenHere => "hidden_here",
            Self::KeyMissing => "key_missing",
            Self::LocalNewer => "local_newer",
            Self::UnknownAuthor => "unknown_author",
            Self::UnsupportedFormat => "unsupported_format",
            Self::AuthorConflict => "author_conflict",
            Self::FormerMember => "former_member",
            Self::IdentityChanged => "identity_changed",
            Self::NotAMember => "not_a_member",
            Self::NotShared => "not_shared",
            Self::OldFormat => "old_format",
            Self::RecordMismatch => "record_mismatch",
            Self::UnsignedRemoval => "unsigned_removal",
            Self::VersionConflict => "version_conflict",
        }
    }
}

impl From<Error> for Reason {
    fn from(e: Error) -> Self {
        match e {
            Error::UnsupportedVersion => Self::UnsupportedFormat,
            Error::NotPinned => Self::UnknownAuthor,
            Error::IdentityChanged => Self::IdentityChanged,
            Error::MissingKey | Error::WrongKeyNumber => Self::KeyMissing,
            Error::NotMember => Self::NotAMember,
            Error::DecryptFailed | Error::TooLarge => Self::DecryptFailed,
            Error::WrongItem | Error::WrongSpace | Error::KeyMismatch | Error::ContentMismatch => {
                Self::RecordMismatch
            }
            _ => Self::BadSignature,
        }
    }
}

/// Why the vault could not do what the app asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VaultError {
    Crypto(Error),
    /// Text from the server or the app that is not an id, base64 or JSON of the
    /// expected shape.
    BadText,
    /// The saved state is damaged. Do not start over silently: it holds what
    /// this device refuses to forget.
    BadState,
    /// Saved by a newer app.
    NewerState,
    /// The saved state belongs to another account, or to this account before
    /// its master key was reset.
    OtherAccount,
    UnknownItem,
    /// The id belongs to an item somebody else wrote.
    NotYourItem,
    UnknownSpace,
    /// The item is in these spaces already, and their current key is not here.
    /// Leave the item queued, or the push would take it out of them.
    SpaceNotReady(Vec<SpaceId>),
    /// The file has to be sealed and uploaded again under a new key.
    NeedsFile,
    /// More than 32 spaces on one item.
    TooManySpaces,
}

impl VaultError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Crypto(e) => e.code(),
            Self::BadText => "bad_text",
            Self::BadState => "bad_state",
            Self::NewerState => "newer_state",
            Self::OtherAccount => "other_account",
            Self::UnknownItem => "unknown_item",
            Self::NotYourItem => "not_your_item",
            Self::UnknownSpace => "unknown_space",
            Self::SpaceNotReady(_) => "space_not_ready",
            Self::NeedsFile => "needs_file",
            Self::TooManySpaces => "too_many_spaces",
        }
    }
}

impl From<Error> for VaultError {
    fn from(e: Error) -> Self {
        Self::Crypto(e)
    }
}

impl fmt::Display for VaultError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

impl std::error::Error for VaultError {}
