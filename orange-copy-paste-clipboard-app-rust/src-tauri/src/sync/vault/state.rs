//! The saved state: one row per person, group and item, so a change to one item
//! writes one row.
//!
//! Rows hold signed and sealed bytes, ids, numbers and times. Never a Group Key,
//! a content key or plaintext.

use std::collections::{BTreeMap, BTreeSet};

use serde::{de::DeserializeOwned, Deserialize, Deserializer, Serialize};

use super::super::signed_objects::{
    peek_updated_at, AccountKeys, IdentityCode, ItemId, ItemMark, ItemRef, PinStore, GroupId, UserId,
    VerifiedBundle,
};
use super::{
    items::{share_time, Held, InGroup},
    people::{Bundle, Person},
    groups::{Departed, Group},
    wire::{
        entry_type_from, entry_type_text, from_base64, from_uuid, to_base64, to_uuid,
    },
    Vault, VaultError,
};

/// Version of the saved rows. A newer one is refused, never guessed at.
pub const STATE_VERSION: u32 = 1;

/// The whole state as rows of text. Store it as one value or as a table of two
/// columns; [`Vault::take_changes`] says which rows to write.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedState(pub BTreeMap<String, String>);

/// One row to write, or to delete when `value` is absent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    pub key: String,
    pub value: Option<String>,
}

impl SavedState {
    pub fn apply(&mut self, changes: Vec<Change>) {
        for c in changes {
            match c.value {
                Some(value) => self.0.insert(c.key, value),
                None => self.0.remove(&c.key),
            };
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum RowKey {
    Meta,
    Pins,
    Person(UserId),
    Group(GroupId),
    Item(ItemRef, UserId),
}

impl RowKey {
    fn text(self) -> String {
        match self {
            Self::Meta => "meta".into(),
            Self::Pins => "pins".into(),
            Self::Person(u) => format!("person/{}", to_uuid(&u.0)),
            Self::Group(s) => format!("group/{}", to_uuid(&s.0)),
            Self::Item(i, author) => format!(
                "item/{}/{}/{}",
                entry_type_text(i.entry_type),
                to_uuid(&i.id.0),
                to_uuid(&author.0)
            ),
        }
    }

    fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split('/');
        let key = match (parts.next()?, parts.next(), parts.next(), parts.next()) {
            ("meta", None, ..) => Self::Meta,
            ("pins", None, ..) => Self::Pins,
            ("person", Some(u), None, _) => Self::Person(UserId(from_uuid(u)?)),
            ("group", Some(s), None, _) => Self::Group(GroupId(from_uuid(s)?)),
            ("item", Some(t), Some(id), Some(author)) => Self::Item(
                ItemRef { id: ItemId(from_uuid(id)?), entry_type: entry_type_from(t)? },
                UserId(from_uuid(author)?),
            ),
            _ => return None,
        };
        parts.next().is_none().then_some(key)
    }
}

/// What the account as a whole must not forget.
#[derive(Clone, Copy, Default)]
pub(super) struct Meta {
    /// When the account moved to v3, once its marker has been seen here.
    pub moved_at_ms: Option<u64>,
    /// Highest pin store revision seen on the server.
    pub pins_revision: u64,
    /// The pins here hold something the server's copy does not.
    pub pins_unsent: bool,
    pub settings_revision: u64,
}

#[derive(Serialize, Deserialize)]
struct MetaRow {
    version: u32,
    user: String,
    code: String,
    #[serde(deserialize_with = "present")]
    moved_at_ms: Option<u64>,
    pins_revision: u64,
    pins_unsent: bool,
    settings_revision: u64,
}

#[derive(Serialize, Deserialize)]
struct PersonRow {
    #[serde(deserialize_with = "present")]
    pinned: Option<String>,
    #[serde(deserialize_with = "present")]
    offered: Option<String>,
    #[serde(deserialize_with = "present")]
    disputed: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct GroupRow {
    #[serde(deserialize_with = "present")]
    owner: Option<String>,
    #[serde(deserialize_with = "present")]
    list: Option<String>,
    approvals: Vec<String>,
    #[serde(deserialize_with = "present")]
    ring_wrap: Option<String>,
    since: BTreeMap<String, u32>,
    departed: BTreeMap<String, DepartedRow>,
    allowed: Vec<String>,
    blocked: bool,
    rekeyed_for: u64,
}

#[derive(Serialize, Deserialize)]
struct DepartedRow {
    last_key: u32,
    settled: bool,
}

#[derive(Serialize, Deserialize)]
struct ItemRow {
    /// Version and record hash.
    #[serde(deserialize_with = "present")]
    mark: Option<(u64, String)>,
    applied: bool,
    shown: bool,
    deleted: bool,
    fresh_key: bool,
    record: String,
    personal: String,
    #[serde(deserialize_with = "present")]
    blob_key: Option<String>,
    groups: BTreeMap<String, InGroupRow>,
}

#[derive(Serialize, Deserialize)]
struct InGroupRow {
    share: String,
    seq: u64,
    key: u32,
    removed: u64,
    /// Older rows have none, and get it from the record when they are read.
    #[serde(default)]
    shared_at: u64,
    on_row: bool,
}

/// Without this, serde reads a missing field as `None`, and a cut-off row would
/// pass for one that forgot something.
fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<T>, D::Error> {
    Option::deserialize(d)
}

fn write<T: Serialize>(row: &T) -> Result<String, VaultError> {
    serde_json::to_string(row).map_err(|_| VaultError::BadState)
}

fn read<T: DeserializeOwned>(text: &str) -> Result<T, VaultError> {
    serde_json::from_str(text).map_err(|_| VaultError::BadState)
}

fn bytes(text: &str) -> Result<Vec<u8>, VaultError> {
    from_base64(text).ok_or(VaultError::BadState)
}

fn array32(text: &str) -> Result<[u8; 32], VaultError> {
    bytes(text)?.try_into().map_err(|_| VaultError::BadState)
}

fn id(text: &str) -> Result<[u8; 16], VaultError> {
    from_uuid(text).ok_or(VaultError::BadState)
}

fn bundle(text: &str) -> Result<Bundle, VaultError> {
    let raw = bytes(text)?;
    let parsed = VerifiedBundle::parse(&raw).map_err(|_| VaultError::BadState)?;
    Ok(Bundle { raw, parsed })
}

impl Vault {
    /// Open the vault for an account. An empty state is a new device.
    ///
    /// Any damage is an error, and so is a state from before the account's
    /// master key was reset: the app decides, with the user, to start over.
    pub fn open(umk: &[u8; 32], user: UserId, saved: &SavedState) -> Result<Self, VaultError> {
        let keys = AccountKeys::derive(umk, user)?;
        let mut vault = Self {
            meta: Meta::default(),
            pins: PinStore::new(user),
            pin_changes: 0,
            people: BTreeMap::new(),
            absent: BTreeSet::new(),
            groups: BTreeMap::new(),
            items: BTreeMap::new(),
            departures: 0,
            dirty: BTreeSet::new(),
            keys,
        };
        if saved.0.is_empty() {
            vault.dirty.extend([RowKey::Meta, RowKey::Pins]);
            return Ok(vault);
        }
        let meta: MetaRow = read(saved.0.get("meta").ok_or(VaultError::BadState)?)?;
        if meta.version > STATE_VERSION {
            return Err(VaultError::NewerState);
        }
        if id(&meta.user)? != user.0 || array32(&meta.code)? != vault.keys.code().0 {
            return Err(VaultError::OtherAccount);
        }
        vault.meta = Meta {
            moved_at_ms: meta.moved_at_ms,
            pins_revision: meta.pins_revision,
            pins_unsent: meta.pins_unsent,
            settings_revision: meta.settings_revision,
        };
        let pins = bytes(saved.0.get("pins").ok_or(VaultError::BadState)?)?;
        vault.pins = PinStore::open(&vault.keys, &pins, 0).map_err(|_| VaultError::BadState)?;

        for (key, text) in &saved.0 {
            match RowKey::parse(key).ok_or(VaultError::BadState)? {
                RowKey::Meta | RowKey::Pins => {}
                RowKey::Person(user) => {
                    let row: PersonRow = read(text)?;
                    vault.people.insert(
                        user,
                        Person {
                            pinned: row.pinned.as_deref().map(bundle).transpose()?,
                            offered: row.offered.as_deref().map(bundle).transpose()?,
                            disputed: row
                                .disputed
                                .as_deref()
                                .map(array32)
                                .transpose()?
                                .map(IdentityCode),
                        },
                    );
                }
                RowKey::Group(group) => {
                    vault.groups.insert(group, read_group(text)?);
                }
                RowKey::Item(item, author) => {
                    vault.items.insert((item, author), read_item(text)?);
                }
            }
        }
        // After the people: checking a list takes its owner's identity.
        let groups: Vec<_> = vault.groups.keys().copied().collect();
        for group in groups {
            vault.reopen_group(group);
        }
        Ok(vault)
    }

    /// The rows that changed since the last call. Write them together with the
    /// data they belong to.
    pub fn take_changes(&mut self) -> Result<Vec<Change>, VaultError> {
        let changes = self
            .dirty
            .iter()
            .map(|key| Ok(Change { key: key.text(), value: self.row(*key)? }))
            .collect::<Result<_, VaultError>>()?;
        self.dirty.clear();
        Ok(changes)
    }

    fn row(&self, key: RowKey) -> Result<Option<String>, VaultError> {
        Ok(Some(match key {
            RowKey::Meta => write(&MetaRow {
                version: STATE_VERSION,
                user: to_uuid(&self.keys.user().0),
                code: to_base64(&self.keys.code().0),
                moved_at_ms: self.meta.moved_at_ms,
                pins_revision: self.meta.pins_revision,
                pins_unsent: self.meta.pins_unsent,
                settings_revision: self.meta.settings_revision,
            })?,
            RowKey::Pins => to_base64(&self.pins.seal(&self.keys)?),
            RowKey::Person(user) => {
                let Some(p) = self.people.get(&user) else { return Ok(None) };
                write(&PersonRow {
                    pinned: p.pinned.as_ref().map(|b| to_base64(&b.raw)),
                    offered: p.offered.as_ref().map(|b| to_base64(&b.raw)),
                    disputed: p.disputed.map(|c| to_base64(&c.0)),
                })?
            }
            RowKey::Group(group) => {
                let Some(s) = self.groups.get(&group) else { return Ok(None) };
                write(&group_row(s))?
            }
            RowKey::Item(item, author) => {
                let Some(held) = self.items.get(&(item, author)) else { return Ok(None) };
                write(&item_row(held))?
            }
        }))
    }
}

fn group_row(s: &Group) -> GroupRow {
    GroupRow {
        owner: s.owner.map(|u| to_uuid(&u.0)),
        list: s.list.as_deref().map(to_base64),
        approvals: s.approvals.iter().map(|a| to_base64(a)).collect(),
        ring_wrap: s.ring_wrap.as_deref().map(to_base64),
        since: s.since.iter().map(|(u, n)| (to_uuid(&u.0), *n)).collect(),
        departed: s
            .departed
            .iter()
            .map(|(u, d)| {
                (to_uuid(&u.0), DepartedRow { last_key: d.last_key, settled: d.settled })
            })
            .collect(),
        allowed: s.allowed.iter().map(|u| to_uuid(&u.0)).collect(),
        blocked: s.blocked,
        rekeyed_for: s.rekeyed_for,
    }
}

fn read_group(text: &str) -> Result<Group, VaultError> {
    let row: GroupRow = read(text)?;
    Ok(Group {
        owner: row.owner.as_deref().map(id).transpose()?.map(UserId),
        list: row.list.as_deref().map(bytes).transpose()?,
        approvals: row.approvals.iter().map(|a| bytes(a)).collect::<Result<_, _>>()?,
        ring_wrap: row.ring_wrap.as_deref().map(bytes).transpose()?,
        since: row
            .since
            .iter()
            .map(|(u, n)| Ok((UserId(id(u)?), *n)))
            .collect::<Result<_, VaultError>>()?,
        departed: row
            .departed
            .iter()
            .map(|(u, d)| {
                let d = Departed { last_key: d.last_key, settled: d.settled, noticed: 0 };
                Ok((UserId(id(u)?), d))
            })
            .collect::<Result<_, VaultError>>()?,
        allowed: row
            .allowed
            .iter()
            .map(|u| Ok(UserId(id(u)?)))
            .collect::<Result<_, VaultError>>()?,
        blocked: row.blocked,
        rekeyed_for: row.rekeyed_for,
        state: None,
        ring: None,
        problem: None,
    })
}

fn item_row(held: &Held) -> ItemRow {
    ItemRow {
        mark: held.mark.map(|m| (m.version, to_base64(&m.record_hash))),
        applied: held.applied,
        shown: held.shown,
        deleted: held.deleted,
        fresh_key: held.fresh_key,
        record: to_base64(&held.record),
        personal: to_base64(&held.personal),
        blob_key: held.blob_key.clone(),
        groups: held
            .groups
            .iter()
            .map(|(s, i)| {
                let row = InGroupRow {
                    share: to_base64(&i.share),
                    seq: i.seq,
                    key: i.key_number,
                    removed: i.removed,
                    shared_at: i.shared_at,
                    on_row: i.on_row,
                };
                (to_uuid(&s.0), row)
            })
            .collect(),
    }
}

fn read_item(text: &str) -> Result<Held, VaultError> {
    let row: ItemRow = read(text)?;
    let record = bytes(&row.record)?;
    let updated_at = peek_updated_at(&record).unwrap_or(u64::MAX);
    Ok(Held {
        mark: row
            .mark
            .map(|(version, hash)| Ok::<_, VaultError>(ItemMark { version, record_hash: array32(&hash)? }))
            .transpose()?,
        applied: row.applied,
        shown: row.shown,
        deleted: row.deleted,
        fresh_key: row.fresh_key,
        record,
        personal: bytes(&row.personal)?,
        blob_key: row.blob_key,
        groups: row
            .groups
            .iter()
            .map(|(s, i)| {
                let i = InGroup {
                    share: bytes(&i.share)?,
                    seq: i.seq,
                    key_number: i.key,
                    removed: i.removed,
                    shared_at: match i.shared_at {
                        0 => share_time(i.seq, updated_at),
                        at => at,
                    },
                    on_row: i.on_row,
                };
                Ok((GroupId(id(s)?), i))
            })
            .collect::<Result<_, VaultError>>()?,
    })
}
