//! Thin wrappers over HKDF, SHA-256 and AES-256-GCM that make a label
//! impossible to leave out.

use aes_gcm::{
    aead::{rand_core::RngCore, AeadInPlace, KeyInit, OsRng},
    Aes256Gcm, Key, Nonce, Tag,
};
use hkdf::Hkdf;
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use super::Error;

pub(super) type Key32 = Zeroizing<[u8; 32]>;

pub(super) const NONCE_LEN: usize = 12;
pub(super) const TAG_LEN: usize = 16;
/// What [`seal`] adds to a plaintext.
pub(super) const SEAL_OVERHEAD: usize = NONCE_LEN + TAG_LEN;

/// Source of random bytes. A parameter only so the fixed test vectors can be
/// reproduced; every public function passes [`os_random`].
pub(super) type Fill<'a> = dyn FnMut(&mut [u8]) -> Result<(), Error> + 'a;

pub(super) fn os_random(out: &mut [u8]) -> Result<(), Error> {
    #[cfg(test)]
    if REPEATABLE.with(|n| fill_repeatable(n, out)) {
        return Ok(());
    }
    OsRng.try_fill_bytes(out).map_err(|_| Error::Rng)
}

#[cfg(test)]
thread_local! {
    static REPEATABLE: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

/// Make this test thread's "random" bytes repeatable from here on, so fixtures
/// made through the public functions come out the same each time.
#[cfg(test)]
pub(crate) fn repeatable_random() {
    REPEATABLE.with(|n| n.set(Some(0)));
}

#[cfg(test)]
fn fill_repeatable(next: &std::cell::Cell<Option<u64>>, out: &mut [u8]) -> bool {
    let Some(mut n) = next.get() else { return false };
    for chunk in out.chunks_mut(32) {
        chunk.copy_from_slice(&Sha256::digest(n.to_be_bytes())[..chunk.len()]);
        n += 1;
    }
    next.set(Some(n));
    true
}

/// `len(label) || label || data`.
pub(super) fn labelled(label: &str, data: &[u8]) -> Vec<u8> {
    debug_assert!(label.len() <= usize::from(u8::MAX));
    let mut out = Vec::with_capacity(1 + label.len() + data.len());
    out.push(label.len() as u8);
    out.extend_from_slice(label.as_bytes());
    out.extend_from_slice(data);
    out
}

/// HKDF-SHA256 with no salt: every input key here is already uniform.
fn expand<const N: usize>(ikm: &[u8; 32], label: &str, context: &[u8]) -> Zeroizing<[u8; N]> {
    // The only way expand can fail, ruled out when this compiles.
    const { assert!(N <= 255 * 32) };
    let mut out = Zeroizing::new([0u8; N]);
    match Hkdf::<Sha256>::new(None, ikm).expand(&labelled(label, context), out.as_mut()) {
        Ok(()) => out,
        // Never hand back the zero key.
        Err(_) => unreachable!(),
    }
}

pub(super) fn derive_key(ikm: &[u8; 32], label: &str, context: &[u8]) -> Key32 {
    expand(ikm, label, context)
}

pub(super) fn derive_nonce(ikm: &[u8; 32], label: &str, context: &[u8]) -> [u8; NONCE_LEN] {
    *expand(ikm, label, context)
}

pub(super) fn hash(label: &str, data: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update([label.len() as u8]);
    h.update(label.as_bytes());
    h.update(data);
    h.finalize().into()
}

/// AES-256-GCM with an explicit nonce, returning `ciphertext || tag`.
pub(super) fn aead_encrypt(
    key: &[u8; 32],
    nonce: &[u8; NONCE_LEN],
    aad: &[u8],
    plaintext: &[u8],
) -> Result<Vec<u8>, Error> {
    let mut out = Vec::with_capacity(plaintext.len() + TAG_LEN);
    out.extend_from_slice(plaintext);
    encrypt_tail(key, nonce, aad, &mut out, 0)?;
    Ok(out)
}

/// Encrypts `out[from..]` in place and appends the tag, so a large file is
/// never held twice.
fn encrypt_tail(
    key: &[u8; 32],
    nonce: &[u8; NONCE_LEN],
    aad: &[u8],
    out: &mut Vec<u8>,
    from: usize,
) -> Result<(), Error> {
    let tag = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(key))
        .encrypt_in_place_detached(Nonce::from_slice(nonce), aad, &mut out[from..])
        .map_err(|_| Error::TooLarge)?;
    out.extend_from_slice(&tag);
    Ok(())
}

pub(super) fn aead_decrypt(
    key: &[u8; 32],
    nonce: &[u8; NONCE_LEN],
    aad: &[u8],
    sealed: &[u8],
) -> Result<Zeroizing<Vec<u8>>, Error> {
    let split = sealed.len().checked_sub(TAG_LEN).ok_or(Error::Malformed)?;
    let (ciphertext, tag) = sealed.split_at(split);
    let mut out = Zeroizing::new(ciphertext.to_vec());
    Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(key))
        .decrypt_in_place_detached(Nonce::from_slice(nonce), aad, &mut out, Tag::from_slice(tag))
        .map_err(|_| Error::DecryptFailed)?;
    Ok(out)
}

/// `nonce || ciphertext || tag` with a random nonce.
///
/// Every key used here is derived for one item, one share or one account's pin
/// list, so it seals a handful to some thousands of messages. Random 96-bit
/// nonces are safe to about 2^32 messages per key.
pub(super) fn seal(
    key: &[u8; 32],
    label: &str,
    context: &[u8],
    plaintext: &[u8],
    random: &mut Fill,
) -> Result<Vec<u8>, Error> {
    let mut nonce = [0u8; NONCE_LEN];
    random(&mut nonce)?;
    let mut out = Vec::with_capacity(plaintext.len() + SEAL_OVERHEAD);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(plaintext);
    encrypt_tail(key, &nonce, &labelled(label, context), &mut out, NONCE_LEN)?;
    Ok(out)
}

pub(super) fn open(
    key: &[u8; 32],
    label: &str,
    context: &[u8],
    sealed: &[u8],
) -> Result<Zeroizing<Vec<u8>>, Error> {
    let (nonce, rest) = sealed
        .split_first_chunk::<NONCE_LEN>()
        .ok_or(Error::Malformed)?;
    aead_decrypt(key, nonce, &labelled(label, context), rest)
}
