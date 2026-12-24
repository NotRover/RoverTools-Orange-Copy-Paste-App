//! Every domain-separation label, in one place so none is used twice.
//!
//! A label is always fed in with a length byte in front, so no label can run
//! into the data after it.

macro_rules! labels {
    ($($name:ident = $value:literal;)*) => {
        $(pub(super) const $name: &str = concat!("orange-copy-paste/v3/", $value);)*
        #[cfg(test)]
        pub(super) const ALL: &[&str] = &[$($name,)*];
    };
}

labels! {
    // HKDF from the User Master Key
    KDF_SIGNING = "kdf/identity-signing";
    KDF_KEM = "kdf/identity-kem";
    KDF_PERSONAL = "kdf/personal-wrap";
    KDF_PINS = "kdf/pin-store";
    KDF_MARKER = "kdf/account-marker";
    KDF_SETTINGS = "kdf/settings";
    // HKDF from other keys
    KDF_PERSONAL_ITEM = "kdf/personal-wrap-item";
    KDF_CONTENT = "kdf/item-content";
    KDF_METADATA = "kdf/item-metadata";
    KDF_BLOB = "kdf/item-blob";
    KDF_CONTENT_KEY_COMMIT = "kdf/content-key-commitment";
    KDF_SHARE = "kdf/space-share";
    KDF_COMMENT = "kdf/space-comment";
    KDF_RING_KEY = "kdf/ring-wrap-key";
    KDF_RING_NONCE = "kdf/ring-wrap-nonce";
    // Signatures
    SIG_BUNDLE = "sig/identity-bundle";
    SIG_LIST = "sig/member-list";
    SIG_APPROVAL = "sig/approval";
    SIG_RING = "sig/ring-wrap";
    SIG_ITEM = "sig/item";
    SIG_TOMBSTONE = "sig/tombstone";
    SIG_SHARE = "sig/space-share";
    SIG_REMOVAL = "sig/space-removal";
    SIG_COMMENT = "sig/space-comment";
    // Hashes
    HASH_IDENTITY = "hash/identity-code";
    HASH_COMPARISON = "hash/comparison-code";
    HASH_LIST = "hash/member-list";
    HASH_RECORD = "hash/item-record";
    HASH_GROUP_KEY = "hash/space-key-commitment";
    HASH_CONTENT = "hash/content-ciphertext";
    HASH_METADATA = "hash/metadata-ciphertext";
    HASH_BLOB = "hash/blob-ciphertext";
    // Additional authenticated data
    AAD_CONTENT = "aad/item-content";
    AAD_METADATA = "aad/item-metadata";
    AAD_BLOB = "aad/item-blob";
    AAD_PERSONAL = "aad/personal-wrap";
    AAD_SHARE = "aad/space-share";
    AAD_RING = "aad/ring-wrap";
    AAD_PINS = "aad/pin-store";
    AAD_COMMENT = "aad/space-comment";
    AAD_SETTINGS = "aad/settings";
}
