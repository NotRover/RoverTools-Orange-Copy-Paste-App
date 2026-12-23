//! The account's app settings, sealed so they can sync between its devices.

use zeroize::Zeroizing;

use super::{
    encoding::{kind, Reader, Writer},
    labels,
    primitives::{open, os_random, seal, Fill, SEAL_OVERHEAD},
    AccountKeys, Error, UserId,
};

/// Largest plaintext settings.
pub const MAX_SETTINGS_LEN: usize = 64 * 1024;
const HEADER_LEN: usize = 2 + 16 + 8;

/// Decrypted settings, cleared on drop.
pub struct OpenedSettings {
    pub revision: u64,
    pub settings: Zeroizing<Vec<u8>>,
}

/// Encrypt the settings. `revision` is the highest one known plus one, so one
/// number never stands for two different contents.
pub fn seal_settings(keys: &AccountKeys, revision: u64, settings: &[u8]) -> Result<Vec<u8>, Error> {
    seal_settings_with(keys, revision, settings, &mut os_random)
}

pub(super) fn seal_settings_with(
    keys: &AccountKeys,
    revision: u64,
    settings: &[u8],
    random: &mut Fill,
) -> Result<Vec<u8>, Error> {
    if settings.len() > MAX_SETTINGS_LEN {
        return Err(Error::TooLarge);
    }
    let mut w = Writer::object(kind::SETTINGS);
    w.bytes(&keys.user().0).counter(revision)?;
    let sealed = seal(&keys.settings, labels::AAD_SETTINGS, w.as_slice(), settings, random)?;
    w.bytes(&sealed);
    Ok(w.into_vec())
}

/// Decrypt settings from the server. `min_revision` is the highest revision
/// this device has seen; older settings are refused.
pub fn open_settings(
    keys: &AccountKeys,
    bytes: &[u8],
    min_revision: u64,
) -> Result<OpenedSettings, Error> {
    let max = HEADER_LEN + MAX_SETTINGS_LEN + SEAL_OVERHEAD;
    let mut r = Reader::object(bytes, kind::SETTINGS, max)?;
    let account = UserId(r.array()?);
    let revision = r.counter()?;
    if account != keys.user() {
        return Err(Error::WrongRecipient);
    }
    let sealed = r.take(r.remaining())?;
    let settings = open(&keys.settings, labels::AAD_SETTINGS, &bytes[..HEADER_LEN], sealed)?;
    if revision < min_revision {
        return Err(Error::Rollback);
    }
    Ok(OpenedSettings { revision, settings })
}
