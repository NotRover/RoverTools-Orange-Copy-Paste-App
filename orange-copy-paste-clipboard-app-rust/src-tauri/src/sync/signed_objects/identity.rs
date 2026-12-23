//! An account's two keypairs, the signed bundle that publishes them, and the
//! framing every signed object shares.

use curve25519_dalek::edwards::CompressedEdwardsY;
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use sha2::{Digest, Sha512};

use super::{
    encoding::{kind, Reader, Writer, FORMAT_VERSION},
    labels,
    primitives::{derive_key, hash, labelled, Key32},
    xwing::{XWingPublic, XWingSecret, PUBLIC_LEN},
    Error,
};

pub(super) const SIGNATURE_LEN: usize = 64;
const BUNDLE_BODY_LEN: usize = 2 + 16 + 32 + PUBLIC_LEN;
/// Size of an encoded bundle.
pub const BUNDLE_LEN: usize = BUNDLE_BODY_LEN + SIGNATURE_LEN;

/// An account id: the 16 bytes of its UUID.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UserId(pub [u8; 16]);

/// A space id: the 16 bytes of its UUID.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SpaceId(pub [u8; 16]);

/// Hash of an account's id and both public keys. Public, and safe to log.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct IdentityCode(pub [u8; 32]);

/// A bundle whose own signature is valid. That proves only that its maker holds
/// the signing key, not whose it is: see [`TrustedIdentity`].
#[derive(Clone)]
pub struct VerifiedBundle {
    user: UserId,
    code: IdentityCode,
    verifying: VerifyingKey,
    pub(super) kem: XWingPublic,
}

impl VerifiedBundle {
    /// Parse and check a bundle the server supplied.
    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        let mut r = Reader::object(bytes, kind::BUNDLE, BUNDLE_LEN)?;
        let user = UserId(r.array()?);
        let verifying = parse_verifying_key(&r.array()?)?;
        let kem = XWingPublic::parse(&r.array()?)?;
        let signature = r.array()?;
        r.finish()?;
        let body = &bytes[..BUNDLE_BODY_LEN];
        verify(&verifying, labels::SIG_BUNDLE, body, &signature)?;
        Ok(Self { user, code: identity_code(body), verifying, kem })
    }

    pub fn user(&self) -> UserId {
        self.user
    }

    pub fn code(&self) -> IdentityCode {
        self.code
    }
}

/// An identity this account has reason to believe: its own, or one that matches
/// a pin. Made only by [`AccountKeys::identity`] and
/// [`PinStore::trust`](super::PinStore::trust), so a key straight from the
/// server cannot reach a function that needs a trusted one.
#[derive(Clone)]
pub struct TrustedIdentity(pub(super) VerifiedBundle);

impl TrustedIdentity {
    pub fn user(&self) -> UserId {
        self.0.user
    }

    pub fn code(&self) -> IdentityCode {
        self.0.code
    }
}

/// Every key derived from the User Master Key. Secrets clear themselves on
/// drop, and the type has no `Debug` on purpose.
pub struct AccountKeys {
    signing: SigningKey,
    pub(super) kem: XWingSecret,
    pub(super) personal: Key32,
    pub(super) pins: Key32,
    pub(super) marker: Key32,
    pub(super) settings: Key32,
    identity: TrustedIdentity,
    bundle: Vec<u8>,
}

impl AccountKeys {
    /// Derive the account's keys. The same master key gives the same keys on
    /// every device, so nothing private is ever sent anywhere.
    pub fn derive(umk: &[u8; 32], user: UserId) -> Result<Self, Error> {
        let signing = SigningKey::from_bytes(&derive_key(umk, labels::KDF_SIGNING, &[]));
        let (kem, kem_public) = XWingSecret::from_seed(&derive_key(umk, labels::KDF_KEM, &[]));
        let verifying = signing.verifying_key();

        let mut w = Writer::object(kind::BUNDLE);
        w.bytes(&user.0).bytes(verifying.as_bytes()).bytes(kem_public.as_bytes());
        let code = identity_code(w.as_slice());
        let signature = sign(&signing, labels::SIG_BUNDLE, w.as_slice());
        w.bytes(&signature);

        Ok(Self {
            signing,
            kem,
            personal: derive_key(umk, labels::KDF_PERSONAL, &[]),
            pins: derive_key(umk, labels::KDF_PINS, &[]),
            marker: derive_key(umk, labels::KDF_MARKER, &[]),
            settings: derive_key(umk, labels::KDF_SETTINGS, &[]),
            identity: TrustedIdentity(VerifiedBundle { user, code, verifying, kem: kem_public }),
            bundle: w.into_vec(),
        })
    }

    pub fn user(&self) -> UserId {
        self.identity.user()
    }

    pub fn code(&self) -> IdentityCode {
        self.identity.code()
    }

    /// This account's own public identity, computed here and never fetched.
    pub fn identity(&self) -> &TrustedIdentity {
        &self.identity
    }

    /// The signed bundle to publish.
    pub fn bundle(&self) -> &[u8] {
        &self.bundle
    }

    /// Start a signed object: version, type, signer.
    pub(super) fn begin(&self, kind: u8) -> Writer {
        let mut w = Writer::object(kind);
        w.bytes(&self.user().0).bytes(&self.code().0);
        w
    }

    /// Append the signature over everything written so far.
    pub(super) fn finish(&self, label: &str, mut w: Writer) -> Vec<u8> {
        let signature = sign(&self.signing, label, w.as_slice());
        w.bytes(&signature);
        w.into_vec()
    }
}

/// Check a signed object against `signer`. Returns its body, for hashing, and a
/// reader placed after the signer fields.
pub(super) fn open_signed<'a>(
    bytes: &'a [u8],
    kind: u8,
    label: &str,
    max: usize,
    signer: &TrustedIdentity,
) -> Result<(&'a [u8], Reader<'a>), Error> {
    Reader::object(bytes, kind, max)?;
    let (body, signature) = bytes
        .split_last_chunk::<SIGNATURE_LEN>()
        .ok_or(Error::Malformed)?;
    let mut r = Reader::object(body, kind, max)?;
    if (UserId(r.array()?), IdentityCode(r.array()?)) != (signer.user(), signer.code()) {
        return Err(Error::WrongSigner);
    }
    verify(&signer.0.verifying, label, body, signature)?;
    Ok((body, r))
}

/// Who a signed object *says* signed it, to look up the pin to check it with.
/// Unverified. Works on every signed object except a bundle.
pub fn peek_signer(bytes: &[u8]) -> Result<(UserId, IdentityCode), Error> {
    let mut r = Reader::new(bytes);
    if r.u8()? != FORMAT_VERSION {
        return Err(Error::UnsupportedVersion);
    }
    match r.u8()? {
        kind::MEMBER_LIST
        | kind::APPROVAL
        | kind::RING_WRAP
        | kind::ITEM
        | kind::TOMBSTONE
        | kind::SPACE_SHARE
        | kind::SPACE_REMOVAL
        | kind::SPACE_COMMENT => Ok((UserId(r.array()?), IdentityCode(r.array()?))),
        _ => Err(Error::WrongType),
    }
}

/// The code two people read to each other, the same on both screens: 60 digits
/// in 12 groups of five.
///
/// 60 digits carry 199 bits. A server in the middle picks a false identity for
/// *each* side and needs only that the two codes collide, which costs the
/// square root: about 2^99 attempts. A 20-digit code would fall in about 2^33.
pub fn comparison_code(a: &IdentityCode, b: &IdentityCode) -> String {
    let (low, high) = if a.0 <= b.0 { (a, b) } else { (b, a) };
    let digest = Sha512::digest(labelled(labels::HASH_COMPARISON, &[low.0, high.0].concat()));
    let groups: Vec<String> = digest
        .as_chunks::<5>()
        .0
        .iter()
        .take(12)
        .map(|five| {
            // 40 bits reduced to 5 digits: the bias is below one in 10 million.
            let n = five.iter().fold(0u64, |n, b| (n << 8) | u64::from(*b));
            format!("{:05}", n % 100_000)
        })
        .collect();
    groups.join(" ")
}

/// Covers the bundle without its signature. A signer can make many valid
/// signatures for one bundle, and each would otherwise be a different identity.
fn identity_code(bundle_body: &[u8]) -> IdentityCode {
    IdentityCode(hash(labels::HASH_IDENTITY, bundle_body))
}

fn sign(key: &SigningKey, label: &str, body: &[u8]) -> [u8; SIGNATURE_LEN] {
    key.sign(&labelled(label, body)).to_bytes()
}

fn verify(
    key: &VerifyingKey,
    label: &str,
    body: &[u8],
    signature: &[u8; SIGNATURE_LEN],
) -> Result<(), Error> {
    key.verify_strict(&labelled(label, body), &Signature::from_bytes(signature))
        .map_err(|_| Error::BadSignature)
}

/// The library accepts non-canonical encodings and points with a low-order
/// part. An honest key has neither, and refusing them leaves one encoding per
/// key.
fn parse_verifying_key(bytes: &[u8; 32]) -> Result<VerifyingKey, Error> {
    let point = CompressedEdwardsY(*bytes)
        .decompress()
        .ok_or(Error::InvalidPublicKey)?;
    if point.compress().to_bytes() != *bytes || point.is_small_order() || !point.is_torsion_free() {
        return Err(Error::InvalidPublicKey);
    }
    VerifyingKey::from_bytes(bytes).map_err(|_| Error::InvalidPublicKey)
}
