//! The statement "this account is v3", which the server can store but not make.

use subtle::ConstantTimeEq;

use super::{
    encoding::{kind, Reader, Writer},
    labels,
    primitives::derive_key,
    AccountKeys, Error, UserId,
};

const BODY_LEN: usize = 2 + 16 + 32 + 8;
const TAG_LEN: usize = 32;

/// What the marker says about an account.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountVersion {
    /// Proven v3. Refuse all v2 data for this account from now on.
    V3 { migrated_at_ms: u64 },
    /// No marker, and this device has never seen one.
    ///
    /// Not proof of v2: a server can hide the marker from a new device.
    Unmarked,
}

/// Make the marker, once migration has finished.
pub fn account_marker(keys: &AccountKeys, migrated_at_ms: u64) -> Result<Vec<u8>, Error> {
    let mut w = Writer::object(kind::ACCOUNT_MARKER);
    w.bytes(&keys.user().0).bytes(&keys.code().0).counter(migrated_at_ms)?;
    let tag = tag(keys, w.as_slice());
    w.bytes(&tag);
    Ok(w.into_vec())
}

/// Check the marker the server returned. `seen_before` is this device's own
/// record that the account is v3. With it, a missing or changed marker is an
/// error, never a reason to go back to v2.
pub fn check_account_marker(
    keys: &AccountKeys,
    marker: Option<&[u8]>,
    seen_before: bool,
) -> Result<AccountVersion, Error> {
    let Some(bytes) = marker else {
        return if seen_before { Err(Error::Downgrade) } else { Ok(AccountVersion::Unmarked) };
    };
    let mut r = Reader::object(bytes, kind::ACCOUNT_MARKER, BODY_LEN + TAG_LEN)?;
    let user = UserId(r.array()?);
    let code: [u8; 32] = r.array()?;
    let migrated_at_ms = r.counter()?;
    let given: [u8; TAG_LEN] = r.array()?;
    r.finish()?;
    if !bool::from(tag(keys, &bytes[..BODY_LEN]).ct_eq(&given)) {
        return Err(Error::DecryptFailed);
    }
    if user != keys.user() || code != keys.code().0 {
        return Err(Error::WrongRecipient);
    }
    Ok(AccountVersion::V3 { migrated_at_ms })
}

/// HKDF-Expand is HMAC under the marker key, so its output is a MAC of the body.
fn tag(keys: &AccountKeys, body: &[u8]) -> [u8; TAG_LEN] {
    *derive_key(&keys.marker, labels::KDF_MARKER, body)
}
