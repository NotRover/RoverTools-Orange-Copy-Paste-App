//! The account's own objects on the server: identity, marker, pins, settings.

use zeroize::Zeroizing;

use super::super::signed_objects::{
    account_marker, check_account_marker, open_settings, seal_settings, AccountVersion, Error,
    ItemRef, PinStore, UserId,
};
use super::{
    state::RowKey,
    wire::{
        from_base64, to_base64, AccountKeysOut, BundleIn, MarkerIn, PinsIn, PinsOut, SettingsIn,
        SettingsOut,
    },
    Vault, VaultError,
};

/// What `GET /account/keys` means for this device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AccountStatus {
    pub publish_bundle: bool,
    /// The account has moved to v3.
    pub moved: bool,
    pub read_pins: bool,
    pub read_settings: bool,
}

/// Pins to send, with what is needed to record the answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PinsUpload {
    pub body: PinsIn,
    revision: u64,
    covers: u64,
}

impl Vault {
    pub fn bundle(&self) -> BundleIn {
        BundleIn { bundle: to_base64(self.keys.bundle()) }
    }

    /// Check the server's copy of the account's keys. Call at every start.
    ///
    /// `own_identity` means another identity is published for this account, and
    /// `downgrade` that the server hides a marker seen before. Stop syncing and
    /// say so in both cases. `rollback` means it shows older pins or settings.
    pub fn check_account(&mut self, server: &AccountKeysOut) -> Result<AccountStatus, VaultError> {
        if let Some(text) = &server.bundle {
            // Compared as bytes: a device derives the same bundle every time.
            if from_base64(text).as_deref() != Some(self.keys.bundle()) {
                return Err(Error::OwnIdentity.into());
            }
        }
        let marker = match &server.marker {
            Some(text) => Some(from_base64(text).ok_or(VaultError::BadText)?),
            None => None,
        };
        let seen = self.meta.moved_at_ms.is_some();
        if let AccountVersion::V3 { migrated_at_ms } =
            check_account_marker(&self.keys, marker.as_deref(), seen)?
        {
            if !seen {
                self.meta.moved_at_ms = Some(migrated_at_ms);
                self.dirty.insert(RowKey::Meta);
            }
        }
        if server.pins_revision < self.meta.pins_revision
            || server.settings_revision < self.meta.settings_revision
        {
            return Err(Error::Rollback.into());
        }
        Ok(AccountStatus {
            publish_bundle: server.bundle.is_none(),
            moved: self.has_moved(),
            read_pins: server.pins_revision > self.meta.pins_revision,
            read_settings: server.settings_revision > self.meta.settings_revision,
        })
    }

    /// The marker to store once everything has moved. The server keeps the first
    /// one, so read the account's keys again afterwards.
    pub fn marker(&self, now_ms: u64) -> Result<MarkerIn, VaultError> {
        Ok(MarkerIn { marker: to_base64(&account_marker(&self.keys, now_ms)?) })
    }

    /// Whether this account's own format 2 data is refused from now on.
    pub fn has_moved(&self) -> bool {
        self.meta.moved_at_ms.is_some()
    }

    /// Whether this device knows a v3 version of one of the account's own items.
    pub fn item_moved(&self, item: ItemRef) -> bool {
        self.items.get(&(item, self.keys.user())).is_some_and(|h| h.mark.is_some())
    }

    /// Pins the server does not have yet, as its next revision.
    pub fn pins_to_send(&self) -> Result<Option<PinsUpload>, VaultError> {
        if !self.meta.pins_unsent {
            return Ok(None);
        }
        let revision = self.meta.pins_revision + 1;
        let sealed = self.pins.with_revision(revision).seal(&self.keys)?;
        Ok(Some(PinsUpload {
            body: PinsIn { pins: to_base64(&sealed) },
            revision,
            covers: self.pin_changes,
        }))
    }

    /// The server took the upload.
    pub fn pins_sent(&mut self, upload: &PinsUpload) {
        self.meta.pins_revision = self.meta.pins_revision.max(upload.revision);
        self.meta.pins_unsent = self.pin_changes != upload.covers;
        self.dirty.insert(RowKey::Meta);
    }

    /// Merge the server's copy: on `keys:pins_changed`, on 409 `pins_changed`,
    /// and on a new device before anyone is looked up. Returns the people the two
    /// copies disagree about. They get no keys until the user decides.
    pub fn pins_from_server(&mut self, server: &PinsOut) -> Result<Vec<UserId>, VaultError> {
        let Some(text) = &server.pins else {
            // The server had some, and now says it never did.
            return if self.meta.pins_revision > 0 {
                Err(Error::Rollback.into())
            } else {
                Ok(Vec::new())
            };
        };
        let bytes = from_base64(text).ok_or(VaultError::BadText)?;
        let theirs = PinStore::open(&self.keys, &bytes, self.meta.pins_revision)?;
        let conflicts = self.pins.merge(&theirs)?;
        for user in &conflicts {
            let person = self.people.entry(*user).or_default();
            person.disputed = theirs.get(*user).map(|p| p.code);
            self.dirty.insert(RowKey::Person(*user));
        }
        // The devices agree again about these.
        for (user, person) in &mut self.people {
            if person.disputed.is_some() && !conflicts.contains(user) && theirs.get(*user).is_some() {
                person.disputed = None;
                self.dirty.insert(RowKey::Person(*user));
            }
        }
        self.meta.pins_revision = theirs.revision();
        self.pins_changed();
        self.meta.pins_unsent = self.pins.with_revision(0) != theirs.with_revision(0);
        self.settle_people();
        Ok(conflicts)
    }

    /// The settings to send, as the server's next revision. On 409
    /// `settings_changed`, read, merge and seal again.
    pub fn seal_settings(&self, settings: &[u8]) -> Result<SettingsIn, VaultError> {
        let sealed = seal_settings(&self.keys, self.meta.settings_revision + 1, settings)?;
        Ok(SettingsIn { settings: to_base64(&sealed) })
    }

    /// Settings from the server, or `None` when none were ever stored. Also call
    /// this with what was sent once the server has taken it.
    pub fn open_settings(
        &mut self,
        server: &SettingsOut,
    ) -> Result<Option<Zeroizing<Vec<u8>>>, VaultError> {
        let Some(text) = &server.settings else {
            return if self.meta.settings_revision > 0 {
                Err(Error::Rollback.into())
            } else {
                Ok(None)
            };
        };
        let bytes = from_base64(text).ok_or(VaultError::BadText)?;
        let opened = open_settings(&self.keys, &bytes, self.meta.settings_revision)?;
        if opened.revision > self.meta.settings_revision {
            self.meta.settings_revision = opened.revision;
            self.dirty.insert(RowKey::Meta);
        }
        Ok(Some(opened.settings))
    }
}
