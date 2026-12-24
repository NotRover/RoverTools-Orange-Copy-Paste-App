use std::fmt;

macro_rules! errors {
    ($($(#[$doc:meta])* $name:ident => $code:literal,)*) => {
        /// Why an operation was refused.
        ///
        /// Carries no data, so it can be logged or reported without leaking
        /// anything. [`Error::code`] is stable; the variant names are not.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Error { $($(#[$doc])* $name,)* }

        impl Error {
            /// Stable reason code for the event catalogue.
            pub fn code(self) -> &'static str {
                match self { $(Self::$name => $code,)* }
            }

            #[cfg(test)]
            pub(super) const ALL: &'static [Error] = &[$(Self::$name,)*];
        }
    };
}

errors! {
    /// Bytes ended early, had extra bytes, or held a value outside its range.
    Malformed => "malformed",
    /// Larger than this app will process.
    TooLarge => "too_large",
    /// Format version this app does not know.
    UnsupportedVersion => "unsupported_version",
    /// A valid object of another type.
    WrongType => "wrong_type",
    /// A public key that is not canonical, or is a low-order point.
    InvalidPublicKey => "invalid_public_key",
    BadSignature => "bad_signature",
    /// The object names a signer other than the identity it was checked against.
    WrongSigner => "wrong_signer",
    /// Decryption failed: wrong key, wrong context or changed bytes.
    DecryptFailed => "decrypt_failed",
    /// The operating system gave no random bytes.
    Rng => "rng_failed",
    /// This user has no pin yet.
    NotPinned => "not_pinned",
    /// The identity differs from the pinned one.
    IdentityChanged => "identity_changed",
    /// A server-supplied bundle claims to be this account.
    OwnIdentity => "own_identity",
    /// An older copy of something this device already holds newer.
    Rollback => "rollback",
    /// Two different signed versions claim the same position.
    Fork => "fork",
    /// Versions in between are missing; fetch them first.
    Gap => "gap",
    /// The previous-list hash does not match.
    BrokenChain => "broken_chain",
    /// The object belongs to another group.
    WrongGroup => "wrong_group",
    /// The object belongs to another item.
    WrongItem => "wrong_item",
    /// The object is for another account.
    WrongRecipient => "wrong_recipient",
    /// The key number is not the one expected here.
    WrongKeyNumber => "wrong_key_number",
    /// The key number moved without a new key, or the key without the number.
    KeyNumberMismatch => "key_number_mismatch",
    /// Someone was removed, but the Group Key stayed the same.
    RemovalNeedsNewKey => "removal_needs_new_key",
    /// The key is not the one the signed data commits to.
    KeyMismatch => "key_mismatch",
    NotOwner => "not_owner",
    NotMember => "not_member",
    /// This member may not admit people.
    NotAllowedToApprove => "not_allowed_to_approve",
    /// The Group Key for that number is not in the ring.
    MissingKey => "missing_key",
    /// Ciphertext differs from the one the author signed.
    ContentMismatch => "content_mismatch",
    /// The item is a deletion and has nothing to open.
    Deleted => "deleted",
    /// This account is known to be v3, but the server says otherwise.
    Downgrade => "downgrade",
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

impl std::error::Error for Error {}
