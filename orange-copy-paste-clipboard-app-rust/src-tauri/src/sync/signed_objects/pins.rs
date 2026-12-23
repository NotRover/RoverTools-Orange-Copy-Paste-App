//! The identities this account has met, sealed under the master key so they can
//! sync between its devices through the server.

use std::collections::BTreeMap;

use super::{
    encoding::{kind, Reader, Writer, MAX_COUNTER},
    identity::VerifiedBundle,
    labels,
    primitives::{open, os_random, seal, Fill, SEAL_OVERHEAD},
    AccountKeys, Error, IdentityCode, TrustedIdentity, UserId,
};

/// Most identities one account can pin.
pub const MAX_PINS: usize = 16_384;
const PIN_LEN: usize = 16 + 32 + 8 + 8 + 32;
const HEADER_LEN: usize = 2 + 16 + 8;
const NO_CODE: [u8; 32] = [0; 32];

/// One remembered identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pin {
    pub user: UserId,
    pub code: IdentityCode,
    pub pinned_at_ms: u64,
    /// When the two people compared codes, if they have.
    pub verified_at_ms: Option<u64>,
    /// The code the user knowingly gave up for this one.
    pub replaces: Option<IdentityCode>,
}

/// How an identity compares with the pins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinStatus {
    Match { verified: bool },
    FirstSeen,
    Changed { pinned: IdentityCode },
}

/// All pins of one account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PinStore {
    account: UserId,
    revision: u64,
    pins: BTreeMap<UserId, Pin>,
}

impl PinStore {
    pub fn new(account: UserId) -> Self {
        Self { account, revision: 0, pins: BTreeMap::new() }
    }

    /// Goes up with every change. Keep the highest one seen, and pass it to
    /// [`PinStore::open`].
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// The same pins under another revision number.
    ///
    /// The server takes a store only at its own revision plus one, while the
    /// revision here goes up with every pin. The app counts the server's
    /// revisions itself and uses this just before [`PinStore::seal`].
    pub fn with_revision(&self, revision: u64) -> Self {
        Self { revision, ..self.clone() }
    }

    pub fn get(&self, user: UserId) -> Option<&Pin> {
        self.pins.get(&user)
    }

    pub fn check(&self, user: UserId, code: IdentityCode) -> PinStatus {
        match self.pins.get(&user) {
            None => PinStatus::FirstSeen,
            Some(pin) if pin.code == code => {
                PinStatus::Match { verified: pin.verified_at_ms.is_some() }
            }
            Some(pin) => PinStatus::Changed { pinned: pin.code },
        }
    }

    /// Turn a bundle into an identity that can be used, if it matches its pin.
    pub fn trust(&self, bundle: &VerifiedBundle) -> Result<TrustedIdentity, Error> {
        self.not_own(bundle.user())?;
        match self.check(bundle.user(), bundle.code()) {
            PinStatus::Match { .. } => Ok(TrustedIdentity(bundle.clone())),
            PinStatus::FirstSeen => Err(Error::NotPinned),
            PinStatus::Changed { .. } => Err(Error::IdentityChanged),
        }
    }

    /// Pin someone met for the first time. Never replaces an existing pin.
    pub fn pin_first(&mut self, bundle: &VerifiedBundle, now_ms: u64) -> Result<(), Error> {
        self.not_own(bundle.user())?;
        match self.check(bundle.user(), bundle.code()) {
            PinStatus::Match { .. } => return Ok(()),
            PinStatus::Changed { .. } => return Err(Error::IdentityChanged),
            PinStatus::FirstSeen => {}
        }
        if self.pins.len() >= MAX_PINS {
            return Err(Error::TooLarge);
        }
        self.insert(Pin {
            user: bundle.user(),
            code: bundle.code(),
            pinned_at_ms: now_ms,
            verified_at_ms: None,
            replaces: None,
        })
    }

    /// Replace a pin after the user was warned and chose to go on. `warned_about`
    /// is the old code the warning showed, so a pin that changed meanwhile is
    /// not overwritten unseen. The new pin starts unverified.
    pub fn accept_change(
        &mut self,
        bundle: &VerifiedBundle,
        warned_about: IdentityCode,
        now_ms: u64,
    ) -> Result<(), Error> {
        match self.check(bundle.user(), bundle.code()) {
            PinStatus::Changed { pinned } if pinned == warned_about => self.insert(Pin {
                user: bundle.user(),
                code: bundle.code(),
                pinned_at_ms: now_ms,
                verified_at_ms: None,
                replaces: Some(pinned),
            }),
            PinStatus::FirstSeen => Err(Error::NotPinned),
            _ => Err(Error::IdentityChanged),
        }
    }

    /// Record that the two people compared codes and they matched.
    pub fn mark_verified(&mut self, identity: &TrustedIdentity, now_ms: u64) -> Result<(), Error> {
        match self.pins.get(&identity.user()) {
            None => Err(Error::NotPinned),
            Some(pin) if pin.code != identity.code() => Err(Error::IdentityChanged),
            Some(pin) => self.insert(Pin { verified_at_ms: Some(now_ms), ..*pin }),
        }
    }

    /// Take in the pins of another of the user's devices. Returns the users the
    /// two disagree about; the local pin is kept for those.
    ///
    /// The newer pin does not win: the server can show one device a false
    /// identity as "first seen" after another device pinned the real one. A pin
    /// wins only if the user accepted it in place of the one held here.
    pub fn merge(&mut self, other: &PinStore) -> Result<Vec<UserId>, Error> {
        if other.account != self.account {
            return Err(Error::WrongRecipient);
        }
        let mut merged = self.pins.clone();
        let mut conflicts = Vec::new();
        for (user, theirs) in &other.pins {
            match merged.get_mut(user) {
                None => {
                    merged.insert(*user, *theirs);
                }
                Some(ours) if ours.code == theirs.code => {
                    ours.verified_at_ms = ours.verified_at_ms.max(theirs.verified_at_ms);
                }
                Some(ours) if theirs.replaces == Some(ours.code) => *ours = *theirs,
                Some(ours) if ours.replaces == Some(theirs.code) => {}
                Some(_) => conflicts.push(*user),
            }
        }
        if merged.len() > MAX_PINS {
            return Err(Error::TooLarge);
        }
        // One revision number must never stand for two different contents.
        self.revision = if merged == other.pins && other.revision >= self.revision {
            other.revision
        } else if merged == self.pins && self.revision > other.revision {
            self.revision
        } else {
            next(self.revision.max(other.revision))?
        };
        self.pins = merged;
        Ok(conflicts)
    }

    /// Encrypt the store for the server.
    pub fn seal(&self, keys: &AccountKeys) -> Result<Vec<u8>, Error> {
        self.seal_with(keys, &mut os_random)
    }

    pub(super) fn seal_with(&self, keys: &AccountKeys, random: &mut Fill) -> Result<Vec<u8>, Error> {
        if self.account != keys.user() {
            return Err(Error::WrongRecipient);
        }
        let mut plain = Vec::with_capacity(self.pins.len() * PIN_LEN);
        for pin in self.pins.values() {
            let mut w = Writer::fields();
            w.bytes(&pin.user.0)
                .bytes(&pin.code.0)
                .counter(pin.pinned_at_ms)?
                .counter(pin.verified_at_ms.unwrap_or(0))?
                .bytes(&pin.replaces.map_or(NO_CODE, |c| c.0));
            plain.extend_from_slice(w.as_slice());
        }
        let mut w = Writer::object(kind::PIN_STORE);
        w.bytes(&self.account.0).counter(self.revision)?;
        let sealed = seal(&keys.pins, labels::AAD_PINS, w.as_slice(), &plain, random)?;
        w.bytes(&sealed);
        Ok(w.into_vec())
    }

    /// Decrypt a store from the server. `min_revision` is the highest revision
    /// this device has seen; an older store is refused.
    pub fn open(keys: &AccountKeys, bytes: &[u8], min_revision: u64) -> Result<Self, Error> {
        let max = HEADER_LEN + SEAL_OVERHEAD + MAX_PINS * PIN_LEN;
        let mut r = Reader::object(bytes, kind::PIN_STORE, max)?;
        let account = UserId(r.array()?);
        let revision = r.counter()?;
        if account != keys.user() {
            return Err(Error::WrongRecipient);
        }
        let plain = open(&keys.pins, labels::AAD_PINS, &bytes[..HEADER_LEN], &bytes[HEADER_LEN..])?;
        if revision < min_revision {
            return Err(Error::Rollback);
        }
        let mut pins = BTreeMap::new();
        let mut last = None;
        let mut r = Reader::new(&plain);
        while r.remaining() > 0 {
            let pin = Pin {
                user: UserId(r.array()?),
                code: IdentityCode(r.array()?),
                pinned_at_ms: r.counter()?,
                verified_at_ms: Some(r.counter()?).filter(|t| *t != 0),
                replaces: Some(r.array()?).filter(|c| *c != NO_CODE).map(IdentityCode),
            };
            if last >= Some(pin.user) || pin.user == account {
                return Err(Error::Malformed);
            }
            last = Some(pin.user);
            pins.insert(pin.user, pin);
        }
        Ok(Self { account, revision, pins })
    }

    fn insert(&mut self, pin: Pin) -> Result<(), Error> {
        if pin.pinned_at_ms > MAX_COUNTER || pin.verified_at_ms.is_some_and(|t| t == 0 || t > MAX_COUNTER) {
            return Err(Error::Malformed);
        }
        self.revision = next(self.revision)?;
        self.pins.insert(pin.user, pin);
        Ok(())
    }

    /// The app computes its own identity. A bundle for this account that came
    /// from outside is never needed and always suspect.
    fn not_own(&self, user: UserId) -> Result<(), Error> {
        if user == self.account {
            Err(Error::OwnIdentity)
        } else {
            Ok(())
        }
    }
}

fn next(revision: u64) -> Result<u64, Error> {
    if revision >= MAX_COUNTER {
        return Err(Error::TooLarge);
    }
    Ok(revision + 1)
}
