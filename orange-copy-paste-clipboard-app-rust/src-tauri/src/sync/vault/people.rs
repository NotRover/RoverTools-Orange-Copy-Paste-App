//! The people this account has met: their bundles, their pins, and what the user
//! was told when an identity changed.

use super::super::signed_objects::{
    comparison_code, Error, IdentityCode, PinStatus, TrustedIdentity, UserId, VerifiedBundle,
};
use super::{
    state::RowKey,
    wire::{from_base64, from_uuid, to_uuid, BundleOut, LookupRequest},
    Vault, VaultError,
};

/// Most ids the server takes in one lookup.
const MAX_LOOKUP: usize = 256;

pub(super) struct Bundle {
    pub raw: Vec<u8>,
    pub parsed: VerifiedBundle,
}

/// Bundles are kept, not only their pins: the server hands one out only to
/// people who share a group now, and items by someone who has left still have to
/// be checked.
#[derive(Default)]
pub(super) struct Person {
    /// The bundle that matches the pin.
    pub pinned: Option<Bundle>,
    /// Another one the server returned since. Not trusted for anything.
    pub offered: Option<Bundle>,
    /// What another of the user's devices pinned instead.
    pub disputed: Option<IdentityCode>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PersonStatus {
    /// Look this person up.
    Unknown,
    /// Looked up. They have not published an identity, or the server will not
    /// show it.
    NoIdentity,
    Trusted { verified: bool },
    /// The server returned another identity than the pinned one.
    Changed,
    /// Two of the user's own devices pinned different identities.
    Disputed,
}

/// For the screen where two people compare codes, and for the warning.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersonView {
    pub status: PersonStatus,
    pub pinned: Option<IdentityCode>,
    pub pinned_at_ms: Option<u64>,
    pub verified_at_ms: Option<u64>,
    /// What to read out to confirm the pinned identity.
    pub comparison: Option<String>,
    pub offered: Option<IdentityCode>,
    /// What to read out to confirm the new identity before accepting it.
    pub offered_comparison: Option<String>,
}

/// What a lookup turned up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sighting {
    /// Met for the first time, and pinned.
    First(UserId),
    /// Warn the user. This person gets no keys until the user accepts.
    Changed(UserId),
    /// The server returned something that is not this person's bundle.
    Invalid(UserId, Error),
    /// The server returned a bundle for this very account that is not ours. It
    /// is lying, or someone else has replaced the master key.
    NotMine,
}

impl Vault {
    pub fn person_status(&self, user: UserId) -> PersonStatus {
        let person = self.people.get(&user);
        if person.is_some_and(|p| p.disputed.is_some()) {
            return PersonStatus::Disputed;
        }
        if person.is_some_and(|p| p.offered.is_some()) {
            return PersonStatus::Changed;
        }
        match self.trusted(user) {
            Ok(t) => PersonStatus::Trusted {
                verified: self.pins.check(user, t.code()) == PinStatus::Match { verified: true },
            },
            Err(_) if self.absent.contains(&user) => PersonStatus::NoIdentity,
            Err(_) => PersonStatus::Unknown,
        }
    }

    pub fn person(&self, user: UserId) -> PersonView {
        let pin = self.pins.get(user);
        let offered =
            self.people.get(&user).and_then(|p| p.offered.as_ref()).map(|b| b.parsed.code());
        let compare = |code: IdentityCode| comparison_code(&self.keys.code(), &code);
        PersonView {
            status: self.person_status(user),
            pinned: pin.map(|p| p.code),
            pinned_at_ms: pin.map(|p| p.pinned_at_ms),
            verified_at_ms: pin.and_then(|p| p.verified_at_ms),
            comparison: pin.map(|p| compare(p.code)),
            offered,
            offered_comparison: offered.map(compare),
        }
    }

    /// The request for these people, without this account. Send it again for
    /// people already known now and then: that is how a changed identity shows.
    /// Split a longer list; the server takes 256.
    pub fn lookup_request(users: &[UserId]) -> LookupRequest {
        LookupRequest { user_ids: users.iter().take(MAX_LOOKUP).map(|u| to_uuid(&u.0)).collect() }
    }

    /// Take in the answer to a lookup for `asked`. First sightings are pinned.
    /// Anything not asked for is ignored.
    pub fn learn(
        &mut self,
        asked: &[UserId],
        bundles: &[BundleOut],
        now_ms: u64,
    ) -> Result<Vec<Sighting>, VaultError> {
        let mut seen = Vec::new();
        for &user in asked {
            let Some(text) =
                bundles.iter().find(|b| from_uuid(&b.user_id) == Some(user.0)).map(|b| &b.bundle)
            else {
                if user != self.keys.user() {
                    self.absent.insert(user);
                }
                continue;
            };
            let raw = from_base64(text).unwrap_or_default();
            let parsed = match VerifiedBundle::parse(&raw) {
                Ok(b) if b.user() == user => b,
                Ok(_) => {
                    seen.push(Sighting::Invalid(user, Error::WrongSigner));
                    continue;
                }
                Err(e) => {
                    seen.push(Sighting::Invalid(user, e));
                    continue;
                }
            };
            if user == self.keys.user() {
                if parsed.code() != self.keys.code() {
                    seen.push(Sighting::NotMine);
                }
                continue;
            }
            self.absent.remove(&user);
            let status = self.pins.check(user, parsed.code());
            if status == PinStatus::FirstSeen {
                self.pins.pin_first(&parsed, now_ms)?;
                self.pins_changed();
                seen.push(Sighting::First(user));
            }
            let person = self.people.entry(user).or_default();
            let bundle = Some(Bundle { raw, parsed });
            if matches!(status, PinStatus::Changed { .. }) {
                person.offered = bundle;
                seen.push(Sighting::Changed(user));
            } else {
                person.pinned = bundle;
                person.offered = None;
            }
            self.dirty.insert(RowKey::Person(user));
        }
        self.reopen_groups();
        Ok(seen)
    }

    /// The two people compared codes and they matched.
    pub fn mark_verified(&mut self, user: UserId, now_ms: u64) -> Result<(), VaultError> {
        let pinned = self.people.get(&user).and_then(|p| p.pinned.as_ref());
        let identity = self.pins.trust(&pinned.ok_or(Error::NotPinned)?.parsed)?;
        self.pins.mark_verified(&identity, now_ms)?;
        self.pins_changed();
        self.keep_pinned(user);
        Ok(())
    }

    /// The user was warned and goes on with the new identity. `was` and `now`
    /// are the codes the warning showed, so nothing that changed while it was on
    /// screen is accepted.
    pub fn accept_change(
        &mut self,
        user: UserId,
        was: IdentityCode,
        now: IdentityCode,
        now_ms: u64,
    ) -> Result<(), VaultError> {
        let person = self.people.get_mut(&user).ok_or(Error::NotPinned)?;
        let offered = person.offered.take_if(|b| b.parsed.code() == now);
        let offered = offered.ok_or(Error::IdentityChanged)?;
        if let Err(e) = self.pins.accept_change(&offered.parsed, was, now_ms) {
            person.offered = Some(offered);
            return Err(e.into());
        }
        person.pinned = Some(offered);
        person.disputed = None;
        self.dirty.insert(RowKey::Person(user));
        self.pins_changed();
        self.reopen_groups();
        Ok(())
    }

    /// The user looked at a dispute between two devices and keeps the identity
    /// pinned here.
    pub fn keep_pinned(&mut self, user: UserId) {
        if let Some(p) = self.people.get_mut(&user) {
            p.disputed = None;
            self.dirty.insert(RowKey::Person(user));
        }
    }

    /// To check a signature with. An identity the server offers in place of the
    /// pinned one does not stop the pinned one from being checked: that would
    /// let the server silence anyone.
    pub(super) fn trusted(&self, user: UserId) -> Result<TrustedIdentity, Error> {
        let person = self.people.get(&user).ok_or(Error::NotPinned)?;
        if person.disputed.is_some() {
            return Err(Error::IdentityChanged);
        }
        self.pins.trust(&person.pinned.as_ref().ok_or(Error::NotPinned)?.parsed)
    }

    /// To hand a key to, or to list as a member.
    pub(super) fn recipient(&self, user: UserId) -> Result<TrustedIdentity, Error> {
        if self.people.get(&user).is_some_and(|p| p.offered.is_some()) {
            return Err(Error::IdentityChanged);
        }
        self.trusted(user)
    }

    /// After a merge, a person's pin may name the other bundle held, or one that
    /// has to be looked up.
    pub(super) fn settle_people(&mut self) {
        for (user, person) in &mut self.people {
            let Some(pin) = self.pins.get(*user) else { continue };
            let fits = |b: &Option<Bundle>| b.as_ref().is_some_and(|b| b.parsed.code() == pin.code);
            if !fits(&person.pinned) {
                let offered = person.offered.take();
                person.pinned = if fits(&offered) { offered } else { None };
                self.dirty.insert(RowKey::Person(*user));
            }
        }
        self.reopen_groups();
    }

    pub(super) fn pins_changed(&mut self) {
        self.meta.pins_unsent = true;
        self.pin_changes += 1;
        self.dirty.extend([RowKey::Pins, RowKey::Meta]);
    }
}
