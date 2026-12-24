//! What sync protocol v3 remembers and decides, between the cryptography in
//! `super::signed_objects` and the app's network, database and screens.
//!
//! Pure logic: the app does every request and every write. A [`Vault`] holds the
//! account's keys, the people it knows, its groups and one record per item. It
//! turns the app's intentions into request bodies, and answers from the server
//! into things that may be shown.
//!
//! # What the app must do
//!
//! After every call that changes something, store [`Vault::take_changes`] in the
//! same database transaction as the item or screen data that came with it. The
//! saved rows are what this device refuses to forget: with an older copy, the
//! server could show it older items and lists again.
//!
//! # Content keys
//!
//! - An item without a file gets a new content key for every version. That costs
//!   nothing, and nobody who lost access can read a later version.
//! - An item with a file keeps its key, so the file is not uploaded again, but
//!   only when nothing new becomes readable by it: the content and metadata are
//!   unchanged, or this device made the key and everyone who ever got it still
//!   has the item. Otherwise sealing answers [`VaultError::NeedsFile`].
//! - Every change makes a new version, also one of groups only. The server then
//!   refuses the second of two devices, which would otherwise overwrite each
//!   other's list of groups.
//!
//! # The outbox
//!
//! Until an item is sealed, the outbox needs only "this item needs sending". Once
//! it is sealed, keep the whole [`wire::PushEntry`] until the server answers, and
//! send that same entry again when an answer is lost. The server recognises the
//! record and accepts it. Sealing again instead would look like an edit from
//! another device. Do not seal a later edit of the item before that answer.

mod account;
mod comments;
mod inbox;
mod items;
mod people;
mod reason;
mod groups;
mod state;
pub mod wire;

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};

use super::signed_objects::{AccountKeys, ItemRef, PinStore, TrustedIdentity, UserId, GroupId};

pub use account::{AccountStatus, PinsUpload};
pub use comments::Comment;
pub use inbox::{Need, Outcome, PullToken, ReceivedFile, ReceivedItem};
pub use items::{DeleteDraft, Draft, FilePart, SealedFile, SealedPush};
pub use people::{PersonStatus, PersonView, Sighting};
pub use reason::{Reason, VaultError};
pub use groups::{ChainReport, GapFill, KeyStatus, ListPlan, ListProposal, GroupFacts};
pub use state::{Change, SavedState, STATE_VERSION};

use items::Held;
use people::Person;
use groups::Group;
use state::{Meta, RowKey};

/// Everything v3 knows on this device. No `Debug`: it holds the account's keys
/// and the Group Keys, in memory only.
pub struct Vault {
    keys: AccountKeys,
    meta: Meta,
    pins: PinStore,
    /// Goes up with each change to `pins`, so an upload can tell whether it
    /// still covers them.
    pin_changes: u64,
    people: BTreeMap<UserId, Person>,
    /// Asked for, and the server returned nothing.
    absent: BTreeSet<UserId>,
    groups: BTreeMap<GroupId, Group>,
    /// Keyed by author too: anyone can sign an item under an id they have seen.
    items: BTreeMap<(ItemRef, UserId), Held>,
    departures: u64,
    dirty: BTreeSet<RowKey>,
}

impl Vault {
    pub fn user(&self) -> UserId {
        self.keys.user()
    }

    /// The identity to check a signature against: this account's own, or a
    /// pinned one.
    fn signer(&self, user: UserId) -> Result<TrustedIdentity, super::signed_objects::Error> {
        if user == self.keys.user() {
            Ok(self.keys.identity().clone())
        } else {
            self.trusted(user)
        }
    }
}

/// The next number for a share or removal of one item in one group.
///
/// It is a clock reading whenever that is higher than every number known. The
/// server keeps a removal for 90 days only, so a new device of the same author
/// may not know the last number, and counting from 1 again would make a share
/// that other members refuse for good.
fn next_seq(known: u64, now_ms: u64) -> u64 {
    now_ms.max(known + 1)
}
