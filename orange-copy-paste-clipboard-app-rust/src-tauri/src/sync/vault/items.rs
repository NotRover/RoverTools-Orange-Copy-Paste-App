//! This account's own items on their way out, and what is remembered about every
//! item.

use std::collections::BTreeMap;

use super::super::signed_objects::{
    seal_blob, seal_item, seal_tombstone, share_to_group, sign_own_removal, sign_group_removal,
    unwrap_personal, wrap_personal, BlobRef, ContentKey, Error, ItemDraft, ItemKind, ItemMark,
    ItemRef, GroupId, TombstoneDraft, UserId, VerifiedItem, VerifiedRemoval,
    VerifiedShare,
};
use super::{
    next_seq,
    state::RowKey,
    wire::{entry_type_text, from_base64, from_uuid, kind_text, to_base64, to_uuid, PushEntry, RemovalIn},
    Vault, VaultError,
};

/// Most groups the server takes on one item.
const MAX_GROUPS: usize = 32;

/// What this device remembers about one item by one author.
#[derive(Default)]
pub(super) struct Held {
    /// The newest version seen with a valid signature.
    pub mark: Option<ItemMark>,
    /// Whether the app was given that version. Not so while its key is missing.
    pub applied: bool,
    /// Whether the app shows some version of it.
    pub shown: bool,
    pub deleted: bool,
    /// This device made the content key, and everyone who got it still has the
    /// item. Only then may changed metadata go out under it.
    pub fresh_key: bool,
    pub record: Vec<u8>,
    /// The content key, sealed for this account. Own items only.
    pub personal: Vec<u8>,
    pub blob_key: Option<String>,
    pub groups: BTreeMap<GroupId, InGroup>,
}

#[derive(Clone, Default)]
pub(super) struct InGroup {
    pub share: Vec<u8>,
    /// Highest number of a share and of a removal seen. 0 means none.
    pub seq: u64,
    pub removed: u64,
    /// When the author shared it here, 0 when unknown. See [`InGroup::shared`].
    pub shared_at: u64,
    pub key_number: u32,
    /// The server's row names this group.
    pub on_row: bool,
}

impl InGroup {
    pub fn live(&self) -> bool {
        self.on_row && self.seq > self.removed
    }

    /// Note a share, and when it was made unless it only continues one.
    ///
    /// Each change to an item can bring a new share with a new number, so only the
    /// first one since a removal tells when it was shared.
    pub fn shared(&mut self, seq: u64, updated_at_ms: u64) {
        if self.shared_at == 0 || self.seq <= self.removed {
            self.shared_at = share_time(seq, updated_at_ms);
        }
        self.seq = self.seq.max(seq);
    }
}

/// When a share was made. Its number is a clock reading from when it was sealed,
/// and sharing an item also sets when that was updated. Moving to format 3 sealed
/// old shares again and left that time alone, so the earlier of the two is right.
pub(super) fn share_time(seq: u64, updated_at_ms: u64) -> u64 {
    seq.min(updated_at_ms)
}

impl Held {
    pub fn live_groups(&self) -> Vec<GroupId> {
        self.groups.iter().filter(|(_, i)| i.live()).map(|(s, _)| *s).collect()
    }
}

/// A file encrypted for one item. Upload [`SealedFile::bytes`] once, and use the
/// value for every attempt to push that version. The key is in here, in memory
/// only: after a restart, seal and upload the file again.
pub struct SealedFile {
    item: ItemRef,
    bytes: Vec<u8>,
    blob: BlobRef,
    key: ContentKey,
}

impl SealedFile {
    /// What to upload. Its plain SHA-256 is the upload route's checksum.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}

pub enum FilePart<'a> {
    None,
    /// The file already uploaded with the version held.
    Keep,
    New { file: &'a SealedFile, blob_key: &'a str },
}

/// One of this account's items as it should be, whatever the server holds.
pub struct Draft<'a> {
    pub item: ItemRef,
    pub kind: ItemKind,
    /// Ignored for an item that was pushed before: the first one stays.
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    pub pinned: bool,
    pub content: &'a [u8],
    pub metadata: &'a [u8],
    pub file: FilePart<'a>,
    /// Every group it should be in. Leaving one out takes the item out of it.
    pub groups: &'a [GroupId],
    /// Content and metadata are exactly those of the version held, and only the
    /// pin or the groups differ. Say so only when certain: it lets a file item
    /// keep a key that someone who lost access knows.
    pub only_pin_or_groups: bool,
}

/// A deletion. The last three fields matter only for an item this device holds no
/// v3 version of, such as a deleted v2 item being moved over.
pub struct DeleteDraft<'a> {
    pub item: ItemRef,
    pub deleted_at_ms: u64,
    pub kind: ItemKind,
    pub created_at_ms: u64,
    pub groups: &'a [GroupId],
}

/// Ready to send, and to keep in the outbox until the server answers.
#[derive(Clone, Debug)]
pub struct SealedPush {
    pub entry: PushEntry,
    /// Wanted groups it does not go to yet, and why. Seal the item again when
    /// their key arrives.
    pub waiting: Vec<(GroupId, Error)>,
}

impl Vault {
    /// Encrypt an item's file under a new content key.
    pub fn seal_file(&self, item: ItemRef, plain: &[u8]) -> Result<SealedFile, VaultError> {
        let key = ContentKey::generate()?;
        let (bytes, blob) = seal_blob(&self.keys, &key, item, plain)?;
        Ok(SealedFile { item, bytes, blob, key })
    }

    /// Seal an item as the next version of the one held, or as a new one.
    ///
    /// `now_ms` numbers shares and removals; see [`next_seq`]. Nothing is
    /// remembered until [`Vault::pushed`].
    pub fn seal(&self, draft: &Draft, now_ms: u64) -> Result<SealedPush, VaultError> {
        let me = self.keys.user();
        let none = Held::default();
        let held = self.items.get(&(draft.item, me));
        if held.is_none() && self.shown_author(draft.item).is_some() {
            return Err(VaultError::NotYourItem);
        }
        let held = held.unwrap_or(&none);
        let previous = match (&held.mark, held.deleted) {
            (Some(_), false) => Some(VerifiedItem::verify(&held.record, self.keys.identity())?),
            _ => None,
        };
        let header = previous.as_ref().map(|p| *p.header());

        let mut going = Vec::new();
        let mut waiting = Vec::new();
        let mut not_ready = Vec::new();
        for &group in draft.groups {
            if going.contains(&group) {
                continue;
            }
            match self.group_ready(group) {
                Ok(()) => going.push(group),
                Err(_) if held.groups.get(&group).is_some_and(InGroup::live) => {
                    going.push(group);
                    not_ready.push(group);
                }
                Err(e) => waiting.push((group, e)),
            }
        }
        if going.len() > MAX_GROUPS {
            return Err(VaultError::TooManyGroups);
        }
        let leaving: Vec<GroupId> = held
            .groups
            .iter()
            .filter(|(s, i)| i.on_row && !going.contains(s))
            .map(|(s, _)| *s)
            .collect();

        // The key, and whether it is the one held.
        let own;
        let (key, blob, blob_key, kept) = match &draft.file {
            FilePart::None => {
                own = ContentKey::generate()?;
                (&own, None, None, false)
            }
            FilePart::New { file, blob_key } => {
                if file.item != draft.item {
                    return Err(Error::WrongItem.into());
                }
                (&file.key, Some(file.blob), Some((*blob_key).to_owned()), false)
            }
            FilePart::Keep => {
                let previous = previous.as_ref().ok_or(VaultError::NeedsFile)?;
                let blob = previous.header().blob.ok_or(VaultError::NeedsFile)?;
                let nobody_lost_it =
                    held.fresh_key && leaving.is_empty() && self.keys_still_current(held);
                if !draft.only_pin_or_groups && !nobody_lost_it {
                    return Err(VaultError::NeedsFile);
                }
                own = unwrap_personal(&self.keys, previous, &held.personal)?;
                (&own, Some(blob), held.blob_key.clone(), true)
            }
        };
        if !kept && !not_ready.is_empty() {
            return Err(VaultError::GroupNotReady(not_ready));
        }

        let sealed = seal_item(
            &self.keys,
            key,
            &ItemDraft {
                item: draft.item,
                kind: draft.kind,
                created_at_ms: header.map_or(draft.created_at_ms, |h| h.created_at_ms),
                updated_at_ms: draft.updated_at_ms,
                base_version: held.mark.map_or(0, |m| m.version),
                pinned: draft.pinned,
                blob,
            },
            draft.content,
            draft.metadata,
        )?;

        let mut shares = BTreeMap::new();
        for &group in &going {
            let before = held.groups.get(&group);
            // A share stays good while the key does, and its Group Key may be an
            // old one: those who joined since were not given it.
            let share = match before.filter(|i| kept && i.live()) {
                Some(i) => i.share.clone(),
                None => {
                    let known = before.map_or(0, |i| i.seq.max(i.removed));
                    let (state, ring) = self
                        .groups
                        .get(&group)
                        .ok_or(VaultError::UnknownGroup)?
                        .ready(self.keys.identity())?;
                    share_to_group(&self.keys, state, ring, draft.item, key, next_seq(known, now_ms))?
                }
            };
            shares.insert(to_uuid(&group.0), to_base64(&share));
        }
        let mut removals = BTreeMap::new();
        for group in leaving {
            let known = held.groups.get(&group).map_or(0, |i| i.seq.max(i.removed));
            let removal =
                sign_own_removal(&self.keys, group, draft.item, next_seq(known, now_ms), now_ms)?;
            removals.insert(to_uuid(&group.0), to_base64(&removal));
        }
        let personal = wrap_personal(&self.keys, draft.item, key)?;
        Ok(SealedPush {
            entry: PushEntry {
                client_id: to_uuid(&draft.item.id.0),
                entry_type: entry_type_text(draft.item.entry_type).into(),
                kind: kind_text(draft.kind).into(),
                encrypted_content: to_base64(&sealed.content),
                encrypted_metadata: Some(to_base64(&sealed.metadata)),
                created_at: header.map_or(draft.created_at_ms, |h| h.created_at_ms),
                updated_at: draft.updated_at_ms,
                pinned: draft.pinned,
                deleted_at: None,
                blob_key,
                blob_size: blob.map(|b| b.size),
                group_ids: going.iter().map(|s| to_uuid(&s.0)).collect(),
                wrapped_keys: format!("{{\"personal\":\"{}\"}}", to_base64(&personal)),
                trace_id: None,
                ms: None,
                format: 3,
                record: Some(to_base64(&sealed.record)),
                shares,
                removals,
            },
            waiting,
        })
    }

    /// Delete an item everywhere. It stays addressed to its groups, so their
    /// members receive the signed deletion.
    ///
    /// For an item somebody else wrote, this hides it on this account's own
    /// devices and nowhere else.
    pub fn seal_delete(&self, draft: &DeleteDraft) -> Result<PushEntry, VaultError> {
        let held = self.items.get(&(draft.item, self.keys.user()));
        let hiding = held.is_none() && self.shown_author(draft.item).is_some();
        let known = match held {
            Some(h) if !h.record.is_empty() => {
                Some(*VerifiedItem::verify(&h.record, self.keys.identity())?.header())
            }
            _ => None,
        };
        let groups: Vec<GroupId> = match held {
            Some(h) => h.groups.iter().filter(|(_, i)| i.on_row).map(|(s, _)| *s).collect(),
            None if hiding => Vec::new(),
            None => draft.groups.to_vec(),
        };
        let kind = known.map_or(draft.kind, |h| h.kind);
        let created_at = known.map_or(draft.created_at_ms, |h| h.created_at_ms);
        let record = seal_tombstone(
            &self.keys,
            &TombstoneDraft {
                item: draft.item,
                kind,
                created_at_ms: created_at,
                deleted_at_ms: draft.deleted_at_ms,
                base_version: held.and_then(|h| h.mark).map_or(0, |m| m.version),
            },
        )?;
        Ok(PushEntry {
            client_id: to_uuid(&draft.item.id.0),
            entry_type: entry_type_text(draft.item.entry_type).into(),
            kind: kind_text(kind).into(),
            encrypted_content: String::new(),
            encrypted_metadata: None,
            created_at,
            updated_at: draft.deleted_at_ms,
            pinned: false,
            deleted_at: Some(draft.deleted_at_ms),
            blob_key: None,
            blob_size: None,
            group_ids: groups.iter().map(|s| to_uuid(&s.0)).collect(),
            wrapped_keys: "{}".into(),
            trace_id: None,
            ms: None,
            format: 3,
            record: Some(to_base64(&record)),
            shares: BTreeMap::new(),
            removals: BTreeMap::new(),
        })
    }

    /// The server accepted this entry. Works from the entry alone, so an answer
    /// that comes after a restart is recorded the same way.
    pub fn pushed(&mut self, entry: &PushEntry) -> Result<(), VaultError> {
        let record = decode(entry.record.as_deref().unwrap_or_default())?;
        let me = self.keys.identity().clone();
        let verified = VerifiedItem::verify(&record, &me)?;
        let (header, mark) = (*verified.header(), verified.mark());
        let key = (header.item, me.user());
        let held = self.items.entry(key).or_default();
        if held.mark.is_some_and(|m| m.version >= mark.version) {
            // Recorded before, or a newer version was pulled meanwhile.
            return Ok(());
        }
        let same_key = !held.record.is_empty()
            && VerifiedItem::verify(&held.record, &me).is_ok_and(|old| old.same_key(&verified));
        // A new key went only to the groups on this entry.
        held.fresh_key = !same_key || (held.fresh_key && entry.removals.is_empty());
        for i in held.groups.values_mut() {
            i.on_row = false;
        }
        for group in &entry.group_ids {
            let id = GroupId(from_uuid(group).ok_or(VaultError::BadText)?);
            let i = held.groups.entry(id).or_default();
            i.on_row = true;
            if let Some(share) = entry.shares.get(group) {
                let bytes = decode(share)?;
                let share = VerifiedShare::verify(&bytes, &me)?;
                i.shared(share.share_seq, header.updated_at_ms);
                i.key_number = share.key_number;
                i.share = bytes;
            }
        }
        for (group, removal) in &entry.removals {
            let id = GroupId(from_uuid(group).ok_or(VaultError::BadText)?);
            let i = held.groups.entry(id).or_default();
            let removal = VerifiedRemoval::verify_by_author(&decode(removal)?, &me)?;
            i.removed = i.removed.max(removal.share_seq);
            i.share.clear();
        }
        held.personal = personal_wrap(&entry.wrapped_keys).unwrap_or_default();
        held.blob_key = entry.blob_key.clone();
        held.mark = Some(mark);
        held.applied = true;
        held.shown = !header.deleted;
        held.deleted = header.deleted;
        held.record = record;
        self.dirty.insert(RowKey::Item(key.0, key.1));
        self.hide_others(key.0);
        Ok(())
    }

    /// Take somebody's item out of a group this account owns, or one's own out of
    /// any group. After the server took it, pass the result to
    /// [`Vault::removal_sent`].
    pub fn remove_from_group(
        &self,
        group: GroupId,
        author: UserId,
        item: ItemRef,
        now_ms: u64,
    ) -> Result<RemovalIn, VaultError> {
        let held = self.items.get(&(item, author)).ok_or(VaultError::UnknownItem)?;
        let known = held.groups.get(&group).map_or(0, |i| i.seq.max(i.removed));
        let seq = next_seq(known, now_ms);
        let removal = if author == self.keys.user() {
            sign_own_removal(&self.keys, group, item, seq, now_ms)?
        } else {
            let state = self.groups.get(&group).and_then(|s| s.state.as_ref());
            let code = self.signer(author)?.code();
            let state = state.ok_or(VaultError::UnknownGroup)?;
            sign_group_removal(&self.keys, state, (author, code), item, seq, now_ms)?
        };
        Ok(RemovalIn { removal: to_base64(&removal) })
    }

    /// When each item was shared into each group, for those it was taken out of too.
    pub fn share_times(&self) -> BTreeMap<(ItemRef, GroupId), u64> {
        let mut times = BTreeMap::new();
        for ((item, _), held) in &self.items {
            for (group, i) in held.groups.iter().filter(|(_, i)| i.shared_at > 0) {
                // The version the app shows speaks for the item.
                if held.shown || !times.contains_key(&(*item, *group)) {
                    times.insert((*item, *group), i.shared_at);
                }
            }
        }
        times
    }

    /// Whether every group this item is in still uses the key it was shared
    /// under. When it does not, someone who left may know the content key.
    fn keys_still_current(&self, held: &Held) -> bool {
        held.groups.iter().filter(|(_, i)| i.on_row).all(|(s, i)| {
            i.live()
                && self
                    .groups
                    .get(s)
                    .and_then(|s| s.state.as_ref())
                    .is_some_and(|s| s.key_number() == i.key_number)
        })
    }

    /// Whose version of this id the app shows, other than this account's own.
    pub(super) fn shown_author(&self, item: ItemRef) -> Option<UserId> {
        self.versions(item)
            .find(|(author, h)| *author != self.keys.user() && h.shown)
            .map(|(author, _)| author)
    }

    /// Every author's version of one id.
    pub(super) fn versions(&self, item: ItemRef) -> impl Iterator<Item = (UserId, &Held)> {
        let all = (item, UserId([0; 16]))..=(item, UserId([255; 16]));
        self.items.range(all).map(|((_, author), held)| (*author, held))
    }

    /// This account's own version of an id takes the place of anyone else's.
    pub(super) fn hide_others(&mut self, item: ItemRef) {
        let me = self.keys.user();
        let all = (item, UserId([0; 16]))..=(item, UserId([255; 16]));
        for ((_, author), held) in self.items.range_mut(all) {
            if *author != me && held.shown {
                held.applied = false;
                held.shown = false;
                self.dirty.insert(RowKey::Item(item, *author));
            }
        }
    }
}

pub(super) fn decode(text: &str) -> Result<Vec<u8>, VaultError> {
    from_base64(text).ok_or(VaultError::BadText)
}

/// The author's own wrap in the `wrapped_keys` map.
pub(super) fn personal_wrap(wrapped_keys: &str) -> Option<Vec<u8>> {
    let map: BTreeMap<String, String> = serde_json::from_str(wrapped_keys).ok()?;
    from_base64(map.get("personal")?)
}
