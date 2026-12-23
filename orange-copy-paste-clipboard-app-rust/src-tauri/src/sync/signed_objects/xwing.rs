//! X-Wing, the X25519 + ML-KEM-768 hybrid KEM, from RustCrypto's `x-wing`.
//!
//! What this adds is the check on a public key somebody else sent. The library
//! takes any X25519 key, and leaves refusing a low-order one to the receiver.
//! Here a public key is refused as it is read, so nothing is ever sent to one.
//!
//! The library names draft 06. Its results are those of draft 11, which
//! `tests/xwing_draft.rs` holds it to.

use x25519_dalek::{PublicKey, StaticSecret};
use x_wing::{
    DecapsulationKeyRejectNonContrib, Decapsulator, EncapsulationKey, KeyExport, TryDecapsulate,
    TryKeyInit,
};
use zeroize::{Zeroize, Zeroizing};

use super::{primitives::Key32, Error};

pub(super) const PUBLIC_LEN: usize = x_wing::ENCAPSULATION_KEY_SIZE;
pub(super) const CIPHERTEXT_LEN: usize = x_wing::CIPHERTEXT_SIZE;
const ML_KEM_PUBLIC_LEN: usize = 1184;

#[derive(Clone)]
pub(super) struct XWingPublic {
    bytes: Box<[u8; PUBLIC_LEN]>,
    key: EncapsulationKey,
}

impl XWingPublic {
    /// Refuses an ML-KEM key that fails the FIPS 203 modulus check, and an
    /// X25519 key that is low-order or not in its one canonical form.
    pub fn parse(bytes: &[u8; PUBLIC_LEN]) -> Result<Self, Error> {
        let key = EncapsulationKey::new(bytes.into()).map_err(|_| Error::InvalidPublicKey)?;
        let x: [u8; 32] = bytes[ML_KEM_PUBLIC_LEN..].try_into().map_err(|_| Error::Malformed)?;
        // Any scalar tells: the clamped ones are all multiples of 8.
        let shared = StaticSecret::from([1u8; 32]).diffie_hellman(&PublicKey::from(x));
        if !is_canonical_u(&x) || !shared.was_contributory() {
            return Err(Error::InvalidPublicKey);
        }
        Ok(Self { bytes: Box::new(*bytes), key })
    }

    pub fn as_bytes(&self) -> &[u8; PUBLIC_LEN] {
        &self.bytes
    }

    /// `seed` must be fresh random bytes every time.
    pub fn encapsulate(&self, seed: &[u8; 64]) -> ([u8; CIPHERTEXT_LEN], Key32) {
        let (ct, mut ss) = self.key.encapsulate_deterministic(seed.into());
        let out = Zeroizing::new(ss.into());
        ss.as_mut_slice().zeroize();
        (ct.into(), out)
    }
}

/// The library clears it when dropped.
pub(super) struct XWingSecret(DecapsulationKeyRejectNonContrib);

impl XWingSecret {
    pub fn from_seed(seed: &[u8; 32]) -> (Self, XWingPublic) {
        let secret = DecapsulationKeyRejectNonContrib::from(*seed);
        let key = secret.encapsulation_key().clone();
        let public = XWingPublic { bytes: Box::new(key.to_bytes().into()), key };
        (Self(secret), public)
    }

    /// A changed ML-KEM part gives an unrelated secret instead of an error, and
    /// the AEAD that uses the secret then refuses.
    pub fn decapsulate(&self, ct: &[u8; CIPHERTEXT_LEN]) -> Result<Key32, Error> {
        let mut ss = self.0.try_decapsulate(ct.into()).map_err(|_| Error::DecryptFailed)?;
        let out = Zeroizing::new(ss.into());
        ss.as_mut_slice().zeroize();
        Ok(out)
    }
}

/// Whether `u` is below 2^255 - 19. X25519 itself accepts larger encodings of
/// the same point, which would give one key several identity codes.
fn is_canonical_u(u: &[u8; 32]) -> bool {
    let at_least_p = u[31] == 0x7f && u[1..31].iter().all(|b| *b == 0xff) && u[0] >= 0xed;
    u[31] & 0x80 == 0 && !at_least_p
}
