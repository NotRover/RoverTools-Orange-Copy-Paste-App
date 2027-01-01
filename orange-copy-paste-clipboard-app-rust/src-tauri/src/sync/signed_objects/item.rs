//! Items: a header, content, metadata and an optional file, all encrypted under
//! keys derived from one random content key and signed by the author.

use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

use super::{
    encoding::{kind, Reader, Writer, MAX_COUNTER},
    identity::{open_signed, SIGNATURE_LEN},
    labels,
    primitives::{derive_key, hash, open, os_random, seal, Fill, Key32, SEAL_OVERHEAD},
    AccountKeys, Error, IdentityCode, TrustedIdentity, UserId,
};

/// Largest plaintext content. Bigger data goes in a blob.
pub const MAX_CONTENT_LEN: usize = 4 * 1024 * 1024;
/// Largest plaintext metadata.
pub const MAX_METADATA_LEN: usize = 256 * 1024;
/// Largest plaintext file.
pub const MAX_BLOB_LEN: usize = 1024 * 1024 * 1024;

const HEADER_LEN: usize = 2 + 48 + 16 + 1 + 1 + 8 + 8 + 8 + 1 + 1 + 32 + 8;
const RECORD_LEN: usize = HEADER_LEN + 3 * 32 + SIGNATURE_LEN;
const NONE: [u8; 32] = [0; 32];

/// An item id: the 16 bytes of its UUID.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ItemId(pub [u8; 16]);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EntryType {
    Clipboard,
    Note,
}

impl EntryType {
    pub(super) fn to_byte(self) -> u8 {
        match self {
            Self::Clipboard => 1,
            Self::Note => 2,
        }
    }

    pub(super) fn from_byte(b: u8) -> Result<Self, Error> {
        match b {
            1 => Ok(Self::Clipboard),
            2 => Ok(Self::Note),
            _ => Err(Error::Malformed),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ItemKind {
    Text,
    Image,
    Html,
    File,
    Note,
}

impl ItemKind {
    fn to_byte(self) -> u8 {
        match self {
            Self::Text => 1,
            Self::Image => 2,
            Self::Html => 3,
            Self::File => 4,
            Self::Note => 5,
        }
    }

    fn from_byte(b: u8) -> Result<Self, Error> {
        match b {
            1 => Ok(Self::Text),
            2 => Ok(Self::Image),
            3 => Ok(Self::Html),
            4 => Ok(Self::File),
            5 => Ok(Self::Note),
            _ => Err(Error::Malformed),
        }
    }
}

/// Which item, within its author's items. With the author, this is the part of
/// the header that never changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ItemRef {
    pub id: ItemId,
    pub entry_type: EntryType,
}

/// `author || code || item id || entry type`: what wraps and files are bound to,
/// so a pin change does not mean making them again.
pub(super) fn item_context(author: UserId, code: IdentityCode, item: ItemRef) -> [u8; 65] {
    let mut out = [0u8; 65];
    out[..16].copy_from_slice(&author.0);
    out[16..48].copy_from_slice(&code.0);
    out[48..64].copy_from_slice(&item.id.0);
    out[64] = item.entry_type.to_byte();
    out
}

/// The random key of one item. No `Debug` on purpose.
///
/// Make a new one whenever the content changes. Keep the same one for a change
/// of header only, such as a pin: the file and every wrap stay valid then.
pub struct ContentKey(pub(super) Key32);

impl ContentKey {
    pub fn generate() -> Result<Self, Error> {
        Self::generate_with(&mut os_random)
    }

    pub(super) fn generate_with(random: &mut Fill) -> Result<Self, Error> {
        let mut key = Zeroizing::new([0u8; 32]);
        random(key.as_mut())?;
        Ok(Self(key))
    }

    /// A public value that fixes this key. AES-GCM alone does not: one
    /// ciphertext can be built to open under two keys, which would let an author
    /// show two groups different content for the same item.
    pub(super) fn commitment(&self) -> [u8; 32] {
        *derive_key(&self.0, labels::KDF_CONTENT_KEY_COMMIT, &[])
    }

    pub(super) fn check(&self, commitment: &[u8; 32]) -> Result<(), Error> {
        if bool::from(self.commitment().ct_eq(commitment)) {
            Ok(())
        } else {
            Err(Error::KeyMismatch)
        }
    }

    fn subkey(&self, label: &str) -> Key32 {
        derive_key(&self.0, label, &[])
    }
}

/// An encrypted file, as the header names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlobRef {
    /// Hash of the encrypted bytes. Labelled, so it is not the plain SHA-256
    /// the upload contract uses.
    pub hash: [u8; 32],
    /// Size of the encrypted bytes.
    pub size: u64,
}

impl BlobRef {
    fn of(ciphertext: &[u8]) -> Self {
        Self { hash: hash(labels::HASH_BLOB, ciphertext), size: ciphertext.len() as u64 }
    }
}

/// What the author says about an item. The author fields come from the keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemDraft {
    pub item: ItemRef,
    pub kind: ItemKind,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    /// The version this edit was made from; 0 for a new item. The result is
    /// version `base_version + 1`.
    pub base_version: u64,
    pub pinned: bool,
    pub blob: Option<BlobRef>,
}

/// What stays of an item after deletion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TombstoneDraft {
    pub item: ItemRef,
    pub kind: ItemKind,
    pub created_at_ms: u64,
    pub deleted_at_ms: u64,
    pub base_version: u64,
}

/// A header whose signature has been checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemHeader {
    pub author: UserId,
    pub author_code: IdentityCode,
    pub item: ItemRef,
    pub kind: ItemKind,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    pub base_version: u64,
    pub pinned: bool,
    pub deleted: bool,
    pub blob: Option<BlobRef>,
}

/// An item ready to send. The three parts are stored side by side.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SealedItem {
    /// Signed header, key commitment and ciphertext hashes: 294 bytes.
    pub record: Vec<u8>,
    pub content: Vec<u8>,
    pub metadata: Vec<u8>,
}

/// Decrypted parts, cleared on drop.
pub struct OpenedItem {
    pub content: Zeroizing<Vec<u8>>,
    pub metadata: Zeroizing<Vec<u8>>,
}

fn write_header(author: &AccountKeys, d: &ItemDraft, deleted: bool) -> Result<Writer, Error> {
    if !kind_fits(d.item.entry_type, d.kind) || d.base_version >= MAX_COUNTER {
        return Err(Error::Malformed);
    }
    let mut w = author.begin(if deleted { kind::TOMBSTONE } else { kind::ITEM });
    w.bytes(&d.item.id.0)
        .u8(d.item.entry_type.to_byte())
        .u8(d.kind.to_byte())
        .counter(d.created_at_ms)?
        .counter(d.updated_at_ms)?
        .counter(d.base_version)?
        .u8(d.pinned.into())
        .u8(deleted.into())
        .bytes(&d.blob.map_or(NONE, |b| b.hash))
        .counter(d.blob.map_or(0, |b| b.size))?;
    Ok(w)
}

fn kind_fits(entry_type: EntryType, kind: ItemKind) -> bool {
    (entry_type == EntryType::Note) == (kind == ItemKind::Note)
}

/// Encrypt and sign an item. For an item with a file, call [`seal_blob`] first
/// with the same key and put the result in `draft.blob`.
pub fn seal_item(
    author: &AccountKeys,
    key: &ContentKey,
    draft: &ItemDraft,
    content: &[u8],
    metadata: &[u8],
) -> Result<SealedItem, Error> {
    seal_item_with(author, key, draft, content, metadata, &mut os_random)
}

pub(super) fn seal_item_with(
    author: &AccountKeys,
    key: &ContentKey,
    draft: &ItemDraft,
    content: &[u8],
    metadata: &[u8],
    random: &mut Fill,
) -> Result<SealedItem, Error> {
    if content.len() > MAX_CONTENT_LEN || metadata.len() > MAX_METADATA_LEN {
        return Err(Error::TooLarge);
    }
    if draft.blob.is_some_and(|b| !blob_size_ok(b.size)) {
        return Err(Error::Malformed);
    }
    let mut w = write_header(author, draft, false)?;
    let header = w.as_slice();
    let content = seal(&key.subkey(labels::KDF_CONTENT), labels::AAD_CONTENT, header, content, random)?;
    let metadata =
        seal(&key.subkey(labels::KDF_METADATA), labels::AAD_METADATA, header, metadata, random)?;
    w.bytes(&key.commitment())
        .bytes(&hash(labels::HASH_CONTENT, &content))
        .bytes(&hash(labels::HASH_METADATA, &metadata));
    Ok(SealedItem { record: author.finish(labels::SIG_ITEM, w), content, metadata })
}

/// Sign a deletion. It has the layout of an item record with nothing in it.
pub fn seal_tombstone(author: &AccountKeys, draft: &TombstoneDraft) -> Result<Vec<u8>, Error> {
    let mut w = write_header(
        author,
        &ItemDraft {
            item: draft.item,
            kind: draft.kind,
            created_at_ms: draft.created_at_ms,
            updated_at_ms: draft.deleted_at_ms,
            base_version: draft.base_version,
            pinned: false,
            blob: None,
        },
        true,
    )?;
    w.bytes(&[0; 3 * 32]);
    Ok(author.finish(labels::SIG_TOMBSTONE, w))
}

/// Encrypt a file for `item`. Bound to the item and not to the header, which
/// holds this ciphertext's hash and may change without a new upload.
pub fn seal_blob(
    author: &AccountKeys,
    key: &ContentKey,
    item: ItemRef,
    plaintext: &[u8],
) -> Result<(Vec<u8>, BlobRef), Error> {
    seal_blob_with(author, key, item, plaintext, &mut os_random)
}

pub(super) fn seal_blob_with(
    author: &AccountKeys,
    key: &ContentKey,
    item: ItemRef,
    plaintext: &[u8],
    random: &mut Fill,
) -> Result<(Vec<u8>, BlobRef), Error> {
    if plaintext.len() > MAX_BLOB_LEN {
        return Err(Error::TooLarge);
    }
    let context = item_context(author.user(), author.code(), item);
    let sealed = seal(&key.subkey(labels::KDF_BLOB), labels::AAD_BLOB, &context, plaintext, random)?;
    let blob = BlobRef::of(&sealed);
    Ok((sealed, blob))
}

fn blob_size_ok(size: u64) -> bool {
    (SEAL_OVERHEAD as u64..=(MAX_BLOB_LEN + SEAL_OVERHEAD) as u64).contains(&size)
}

/// The newest version of an item this device has accepted. Keep one for every
/// item, deleted ones included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemMark {
    pub version: u64,
    pub record_hash: [u8; 32],
}

/// How a verified record compares with the one held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Freshness {
    Newer,
    Same,
    /// The server sent an older version. Ignore it.
    Older,
    /// The author signed two records for the same version. The server should
    /// have refused one; keep the one held and report it.
    Conflict,
}

/// An item record or deletion whose signature has been checked.
#[derive(Clone, Debug)]
pub struct VerifiedItem {
    header: ItemHeader,
    header_bytes: [u8; HEADER_LEN],
    pub(super) key_commitment: [u8; 32],
    content_hash: [u8; 32],
    metadata_hash: [u8; 32],
    record_hash: [u8; 32],
}

/// When the author last changed the item, from a record that was checked before it
/// was stored.
pub fn peek_updated_at(record: &[u8]) -> Result<u64, Error> {
    let mut r = Reader::new(record.get(76..).ok_or(Error::Malformed)?);
    r.counter()
}

impl VerifiedItem {
    /// Check a record against its author's pinned identity.
    pub fn verify(record: &[u8], author: &TrustedIdentity) -> Result<Self, Error> {
        let tombstone = record.get(1) == Some(&kind::TOMBSTONE);
        let (object, label) = if tombstone {
            (kind::TOMBSTONE, labels::SIG_TOMBSTONE)
        } else {
            (kind::ITEM, labels::SIG_ITEM)
        };
        let (body, mut r) = open_signed(record, object, label, RECORD_LEN, author)?;
        let item = ItemRef { id: ItemId(r.array()?), entry_type: EntryType::from_byte(r.u8()?)? };
        let kind = ItemKind::from_byte(r.u8()?)?;
        let created_at_ms = r.counter()?;
        let updated_at_ms = r.counter()?;
        let base_version = r.counter()?;
        let pinned = r.bool()?;
        let deleted = r.bool()?;
        let blob_hash = r.array()?;
        let blob_size = r.counter()?;
        let key_commitment = r.array()?;
        let content_hash = r.array()?;
        let metadata_hash = r.array()?;
        r.finish()?;

        let blob_ok = if blob_size == 0 { blob_hash == NONE } else { blob_size_ok(blob_size) };
        let empty = !pinned
            && blob_size == 0
            && [key_commitment, content_hash, metadata_hash] == [NONE; 3];
        if !blob_ok
            || !kind_fits(item.entry_type, kind)
            || base_version >= MAX_COUNTER
            || deleted != tombstone
            || (deleted && !empty)
        {
            return Err(Error::Malformed);
        }
        Ok(Self {
            header: ItemHeader {
                author: author.user(),
                author_code: author.code(),
                item,
                kind,
                created_at_ms,
                updated_at_ms,
                base_version,
                pinned,
                deleted,
                blob: (blob_size > 0).then_some(BlobRef { hash: blob_hash, size: blob_size }),
            },
            header_bytes: Reader::new(body).array()?,
            key_commitment,
            content_hash,
            metadata_hash,
            record_hash: hash(labels::HASH_RECORD, body),
        })
    }

    pub fn header(&self) -> &ItemHeader {
        &self.header
    }

    pub fn mark(&self) -> ItemMark {
        ItemMark { version: self.header.base_version + 1, record_hash: self.record_hash }
    }

    /// Whether both versions are encrypted under one content key.
    pub fn same_key(&self, other: &VerifiedItem) -> bool {
        self.key_commitment == other.key_commitment
    }

    /// Compare with the mark kept for the same author and item. Call this
    /// before applying anything: a signature proves who wrote a version, not
    /// that it is the latest.
    pub fn freshness(&self, held: &ItemMark) -> Freshness {
        let mark = self.mark();
        if mark == *held {
            Freshness::Same
        } else if mark.version > held.version {
            Freshness::Newer
        } else if mark.version < held.version {
            Freshness::Older
        } else {
            Freshness::Conflict
        }
    }

    /// Decrypt content and metadata.
    pub fn open(
        &self,
        key: &ContentKey,
        content: &[u8],
        metadata: &[u8],
    ) -> Result<OpenedItem, Error> {
        self.check_key(key)?;
        if content.len() > MAX_CONTENT_LEN + SEAL_OVERHEAD
            || metadata.len() > MAX_METADATA_LEN + SEAL_OVERHEAD
        {
            return Err(Error::TooLarge);
        }
        if hash(labels::HASH_CONTENT, content) != self.content_hash
            || hash(labels::HASH_METADATA, metadata) != self.metadata_hash
        {
            return Err(Error::ContentMismatch);
        }
        let header = &self.header_bytes;
        Ok(OpenedItem {
            content: open(&key.subkey(labels::KDF_CONTENT), labels::AAD_CONTENT, header, content)?,
            metadata: open(
                &key.subkey(labels::KDF_METADATA),
                labels::AAD_METADATA,
                header,
                metadata,
            )?,
        })
    }

    /// Decrypt the item's file.
    pub fn open_blob(&self, key: &ContentKey, blob: &[u8]) -> Result<Zeroizing<Vec<u8>>, Error> {
        self.check_key(key)?;
        // Compared by size first, so an oversized download is not hashed.
        let expected = self.header.blob.ok_or(Error::ContentMismatch)?;
        if blob.len() as u64 != expected.size || BlobRef::of(blob) != expected {
            return Err(Error::ContentMismatch);
        }
        open(&key.subkey(labels::KDF_BLOB), labels::AAD_BLOB, &self.context(), blob)
    }

    pub(super) fn check_key(&self, key: &ContentKey) -> Result<(), Error> {
        if self.header.deleted {
            return Err(Error::Deleted);
        }
        key.check(&self.key_commitment)
    }

    pub(super) fn context(&self) -> [u8; 65] {
        item_context(self.header.author, self.header.author_code, self.header.item)
    }
}
