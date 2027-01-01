//! Everything that comes in: pulled rows, live events and removals. All of it
//! goes through the same checks, whichever way it came.
//!
//! # Items by people who have left
//!
//! A former member still knows the Group Keys they were given. What can be known
//! about their share of an item:
//!
//! - Made under a key they were never given: they did not make it as a member.
//!   Refused.
//! - Never on the owner's list, nor admitted: refused.
//! - New to this device after it had caught up with everything sent before they
//!   left: refused. This device knows its own history, whatever the server says.
//! - Otherwise it cannot be known. A new device, or one that has not caught up
//!   since, sees the same thing for an old item and for one made after leaving
//!   with the server's help: a valid signature under an old key. These are shown
//!   with [`ReceivedItem::author_left`] set. The times in an item are the
//!   author's own claim and settle nothing.

use zeroize::Zeroizing;

use super::super::signed_objects::{
    open_group_share, peek_signer, unwrap_personal, BlobRef, ContentKey, Error, Freshness,
    IdentityCode, ItemId, ItemKind, ItemRef, OpenedItem, GroupId, TrustedIdentity, UserId,
    VerifiedItem, VerifiedRemoval, VerifiedShare,
};
use super::{
    items::{decode, personal_wrap, Held},
    state::RowKey,
    wire::{
        entry_type_from, from_base64, from_uuid, kind_text, PullResponse, RemovalIn, RemovalOut,
        SyncEntryOut,
    },
    Reason, Vault, VaultError,
};

/// What has to arrive before a row can be judged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
    /// Look this person up. With `identity_changed`, the user has to accept the
    /// change first.
    Person(UserId),
    /// Read this group's chain, or wait for its key.
    Group(GroupId),
}

/// A file named by an item, not downloaded yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReceivedFile {
    /// Where the server says it is. Open what comes back with
    /// [`Vault::open_file`], which checks that it is the signed file.
    pub blob_key: Option<String>,
    pub blob: BlobRef,
}

/// An item that passed every check. No `Debug`: it holds plaintext.
pub struct ReceivedItem {
    pub item: ItemRef,
    pub author: UserId,
    pub version: u64,
    pub kind: ItemKind,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    pub pinned: bool,
    pub content: Zeroizing<Vec<u8>>,
    pub metadata: Zeroizing<Vec<u8>>,
    pub file: Option<ReceivedFile>,
    /// The groups it is in, as far as this account can see.
    pub groups: Vec<GroupId>,
    /// Groups it was in and is not now, without a signed removal. The server or
    /// another device did this silently; an honest one sends the removal first.
    pub lost_groups: Vec<GroupId>,
    /// The author is not in the group any more, and it cannot be known whether
    /// they shared this before leaving.
    pub author_left: bool,
}

/// What to do with one row or event. Store the vault's changes with it.
pub enum Outcome {
    /// Add or replace the item.
    Applied(Box<ReceivedItem>),
    /// The version held, now in other groups.
    Groups { item: ItemRef, author: UserId, groups: Vec<GroupId>, lost_groups: Vec<GroupId> },
    /// The author deleted it. Remove it here.
    Deleted { item: ItemRef, author: UserId },
    /// Another of this account's devices hid somebody's item. Remove it here.
    Hidden(ItemRef),
    /// Taken out of one group, by its author or the group's owner. `last` means
    /// no group it is shared in is left: remove it, unless this account wrote it.
    Removed { item: ItemRef, author: UserId, group: GroupId, by_owner: bool, last: bool },
    /// Fine, and nothing to do.
    Skipped(Reason),
    /// Not acceptable, and never will be.
    Rejected(Reason),
    /// Keep the row as it came, and offer it again once `need` is met. Dropping
    /// it loses the item: the pull cursor moves past it.
    Waiting { reason: Reason, need: Need },
    /// Not v3. Hand it to the v2 code.
    Format2,
}

impl Outcome {
    /// The result and reason for a receipt. `None` for a row that is not decided
    /// yet or not v3.
    pub fn receipt(&self) -> Option<(&'static str, Option<Reason>)> {
        match self {
            Self::Applied(_)
            | Self::Groups { .. }
            | Self::Deleted { .. }
            | Self::Hidden(_)
            | Self::Removed { .. } => Some(("applied", None)),
            Self::Skipped(r) => Some(("skipped", Some(*r))),
            Self::Rejected(r) => Some(("rejected", Some(*r))),
            Self::Waiting { .. } | Self::Format2 => None,
        }
    }
}

/// Which departures a pull covers. See [`Vault::pull_started`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PullToken(u64);

/// A share that passed, with the content key it holds.
struct Share {
    group: GroupId,
    seq: u64,
    key_number: u32,
    bytes: Vec<u8>,
    /// Absent on this account's own items, which open through the personal wrap.
    key: Option<ContentKey>,
    author_left: bool,
}

enum Stop {
    Reject(Reason),
    Wait(Reason, Need),
}

impl From<Stop> for Outcome {
    fn from(s: Stop) -> Self {
        match s {
            Stop::Reject(r) => Self::Rejected(r),
            Stop::Wait(reason, need) => Self::Waiting { reason, need },
        }
    }
}

impl Vault {
    /// Everyone to look up before applying a pull: authors and signers this
    /// device has no identity for, and has not asked about yet.
    pub fn people_in(&self, pull: &PullResponse) -> Vec<UserId> {
        let signers = pull
            .entries
            .iter()
            .map(|e| e.record.as_deref())
            .chain(pull.removals.iter().map(|r| r.removal.as_deref()))
            .filter_map(|text| Some(peek_signer(&from_base64(text?)?).ok()?.0));
        let mut out: Vec<UserId> = signers
            .filter(|u| *u != self.keys.user() && !self.absent.contains(u))
            .filter(|u| matches!(self.trusted(*u), Err(Error::NotPinned)))
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Call before the first page of a pull, after the chains have been applied.
    pub fn pull_started(&self) -> PullToken {
        PullToken(self.departures)
    }

    /// Call once every page has been applied and `next_cursor` was null. What
    /// people shared before they left has arrived by now, so anything new from
    /// them is refused from here on.
    pub fn pull_finished(&mut self, token: PullToken) {
        for (id, group) in &mut self.groups {
            for d in group.departed.values_mut() {
                if !d.settled && d.noticed <= token.0 {
                    d.settled = true;
                    self.dirty.insert(RowKey::Group(*id));
                }
            }
        }
    }

    /// The owner opened the group's history (`group:history_opened`), so older
    /// items by people who left can still arrive.
    pub fn history_opened(&mut self, group: GroupId) {
        if let Some(s) = self.groups.get_mut(&group) {
            for d in s.departed.values_mut() {
                d.settled = false;
                d.noticed = 0;
            }
            self.dirty.insert(RowKey::Group(group));
        }
    }

    /// The app has no copy of this item, although a version of it was given out:
    /// a download failed, or the copy was lost. The same version opens again.
    pub fn not_here(&mut self, item: ItemRef) {
        let all = (item, UserId([0; 16]))..=(item, UserId([255; 16]));
        for ((_, author), held) in self.items.range_mut(all) {
            if held.applied && !held.deleted {
                held.applied = false;
                self.dirty.insert(RowKey::Item(item, *author));
            }
        }
    }

    /// Check and open one row, from a pull, from `sync:entry`, or from the
    /// `current` of a push that answered `newer_version`.
    pub fn open_row(&mut self, row: &SyncEntryOut) -> Outcome {
        self.read_row(row).unwrap_or_else(Outcome::from)
    }

    fn read_row(&mut self, row: &SyncEntryOut) -> Result<Outcome, Stop> {
        use Stop::Reject;
        let id = from_uuid(&row.client_id).map(ItemId).ok_or(Reject(Reason::RecordMismatch))?;
        let entry_type = entry_type_from(&row.entry_type).ok_or(Reject(Reason::RecordMismatch))?;
        let item = ItemRef { id, entry_type };
        let author = from_uuid(&row.user_id).map(UserId).ok_or(Reject(Reason::RecordMismatch))?;
        let mine = author == self.keys.user();
        if row.format == 2 {
            let was_v3 = self.items.get(&(item, author)).is_some_and(|h| h.mark.is_some());
            return if was_v3 || (mine && self.has_moved()) {
                Err(Reject(Reason::OldFormat))
            } else {
                Ok(Outcome::Format2)
            };
        }
        if row.format != 3 {
            return Err(Reject(Reason::UnsupportedFormat));
        }

        let record = row.record.as_deref().and_then(from_base64);
        let record = record.ok_or(Reject(Reason::BadSignature))?;
        let signer = self.checked_signer(&record, author)?;
        let verified =
            VerifiedItem::verify(&record, &signer).map_err(|e| Reject(e.into()))?;
        let h = verified.header();
        // What is shown always comes from the signed header. The plain fields are
        // compared so that a server that changes one is noticed.
        let plain_ok = h.item == item
            && row.updated_at == h.updated_at_ms
            && row.version == verified.mark().version
            && row.deleted_at.is_some() == h.deleted
            && (h.deleted
                || (row.kind.as_deref() == Some(kind_text(h.kind))
                    && row.pinned == h.pinned
                    && row.blob_size == h.blob.map(|b| b.size)));
        if !plain_ok {
            return Err(Reject(Reason::RecordMismatch));
        }

        if !mine {
            // A deletion of one's own under this id hides whatever else has it.
            if self.items.get(&(item, self.keys.user())).is_some_and(|h| h.deleted) {
                return Ok(Outcome::Skipped(Reason::HiddenHere));
            }
            let other = self.versions(item).any(|(a, h)| a != author && h.shown);
            if other && !h.deleted {
                return Err(Reject(Reason::AuthorConflict));
            }
        }

        let held = self.items.get(&(item, author));
        let freshness = held.and_then(|h| h.mark).map_or(Freshness::Newer, |m| verified.freshness(&m));
        match freshness {
            Freshness::Older => return Ok(Outcome::Skipped(Reason::LocalNewer)),
            Freshness::Conflict => return Err(Reject(Reason::VersionConflict)),
            Freshness::Same | Freshness::Newer => {}
        }
        let known = freshness == Freshness::Same;
        let applied = known && held.is_some_and(|h| h.applied);

        if h.deleted {
            return Ok(self.apply_deletion(&verified, record, known, row));
        }

        let shares = if mine {
            self.own_shares(row, &verified)
        } else {
            self.shares_for_me(row, &verified, &signer, known)
        };
        let shares = match shares {
            Ok(s) => s,
            Err(Stop::Wait(reason, need)) => {
                // Signed and newer, so nothing older may be shown meanwhile.
                if !known {
                    self.remember(&verified, record, false);
                }
                return Err(Stop::Wait(reason, need));
            }
            Err(stop) => return Err(stop),
        };

        // What another group's members can open, everyone can: any key will do.
        let opened = if applied {
            None
        } else {
            let content = from_base64(&row.encrypted_content);
            let metadata = from_base64(row.encrypted_metadata.as_deref().unwrap_or_default());
            let (Some(content), Some(metadata)) = (content, metadata) else {
                return Err(Reject(Reason::RecordMismatch));
            };
            let personal;
            let key = if mine {
                let wrap = personal_wrap(&row.wrapped_keys).ok_or(Reject(Reason::DecryptFailed))?;
                personal = unwrap_personal(&self.keys, &verified, &wrap)
                    .map_err(|_| Reject(Reason::DecryptFailed))?;
                &personal
            } else {
                shares.iter().find_map(|s| s.key.as_ref()).ok_or(Reject(Reason::NotShared))?
            };
            Some(verified.open(key, &content, &metadata).map_err(|e| Reject(e.into()))?)
        };
        Ok(self.apply_item(row, &verified, record, shares, opened))
    }

    /// The pinned identity behind a signed object that should be by `claimed`.
    fn checked_signer(&self, bytes: &[u8], claimed: UserId) -> Result<TrustedIdentity, Stop> {
        let (user, code) = peek_signer(bytes).map_err(|e| Stop::Reject(e.into()))?;
        if user != claimed {
            return Err(Stop::Reject(Reason::BadSignature));
        }
        self.pinned_signer(user, code)
    }

    fn pinned_signer(&self, user: UserId, code: IdentityCode) -> Result<TrustedIdentity, Stop> {
        let wait = |reason| Stop::Wait(reason, Need::Person(user));
        match self.signer(user) {
            Ok(known) if known.code() == code => Ok(known),
            // Nobody else can have signed for this account.
            Ok(_) if user == self.keys.user() => Err(Stop::Reject(Reason::BadSignature)),
            Ok(_) | Err(Error::IdentityChanged) => Err(wait(Reason::IdentityChanged)),
            Err(_) => Err(wait(Reason::UnknownAuthor)),
        }
    }

    /// Where this account's own item is shared. Read without any Group Key.
    fn own_shares(&self, row: &SyncEntryOut, item: &VerifiedItem) -> Result<Vec<Share>, Stop> {
        let mut out = Vec::new();
        for (group, text) in &row.shares {
            let bytes = from_base64(text).ok_or(Stop::Reject(Reason::RecordMismatch))?;
            let share = VerifiedShare::verify(&bytes, self.keys.identity())
                .map_err(|e| Stop::Reject(e.into()))?;
            if from_uuid(group) != Some(share.group.0) || !share.is_for(item) {
                return Err(Stop::Reject(Reason::RecordMismatch));
            }
            out.push(Share {
                group: share.group,
                seq: share.share_seq,
                key_number: share.key_number,
                bytes,
                key: None,
                author_left: false,
            });
        }
        Ok(out)
    }

    /// The shares that let this account read somebody's item. One good share is
    /// enough; the rest are looked at again when the row comes back.
    fn shares_for_me(
        &self,
        row: &SyncEntryOut,
        item: &VerifiedItem,
        author: &TrustedIdentity,
        known: bool,
    ) -> Result<Vec<Share>, Stop> {
        let mut good = Vec::new();
        let mut wait = None;
        let mut reject = None;
        for (group, text) in &row.shares {
            match self.share_for_me(group, text, item, author, known) {
                Ok(share) => good.push(share),
                Err(Stop::Wait(r, n)) => wait = wait.or(Some(Stop::Wait(r, n))),
                Err(Stop::Reject(r)) => reject = reject.or(Some(Stop::Reject(r))),
            }
        }
        if good.is_empty() {
            Err(wait.or(reject).unwrap_or(Stop::Reject(Reason::NotShared)))
        } else {
            Ok(good)
        }
    }

    fn share_for_me(
        &self,
        group: &str,
        text: &str,
        item: &VerifiedItem,
        author: &TrustedIdentity,
        known: bool,
    ) -> Result<Share, Stop> {
        use Stop::{Reject, Wait};
        let id = from_uuid(group).map(GroupId).ok_or(Reject(Reason::RecordMismatch))?;
        let bytes = from_base64(text).ok_or(Reject(Reason::RecordMismatch))?;
        let claims = VerifiedShare::verify(&bytes, author).map_err(|e| Reject(e.into()))?;
        if claims.group != id || !claims.is_for(item) {
            return Err(Reject(Reason::RecordMismatch));
        }
        let removed = self
            .items
            .get(&(item.header().item, author.user()))
            .and_then(|h| h.groups.get(&id))
            .map_or(0, |i| i.removed);
        if claims.share_seq <= removed {
            return Err(Reject(Reason::NotShared));
        }
        let missing = Wait(Reason::KeyMissing, Need::Group(id));
        let Some(group) = self.groups.get(&id) else { return Err(missing) };
        let Some(state) = &group.state else { return Err(missing) };

        let author_left = !state.is_member(author);
        if author_left {
            match group.departed.get(&author.user()) {
                // This device's list may be behind the server's.
                None => return Err(Wait(Reason::NotAMember, Need::Group(id))),
                Some(d) if claims.key_number > d.last_key || (d.settled && !known) => {
                    return Err(Reject(Reason::FormerMember));
                }
                Some(_) => {}
            }
        }
        let Some(ring) = &group.ring else { return Err(missing) };
        let opened = open_group_share(&bytes, author, item, state, ring).map_err(|e| match e {
            Error::MissingKey if claims.key_number < ring.first_number() => {
                // From before this account joined, and the owner withholds it.
                Reject(Reason::KeyMissing)
            }
            Error::MissingKey | Error::WrongKeyNumber => {
                Wait(Reason::KeyMissing, Need::Group(id))
            }
            e => Reject(e.into()),
        })?;
        Ok(Share {
            group: id,
            seq: opened.share_seq,
            key_number: opened.key_number,
            bytes,
            key: Some(opened.key),
            author_left,
        })
    }

    /// Note the newest signed version, whether or not it could be opened.
    fn remember(&mut self, item: &VerifiedItem, record: Vec<u8>, applied: bool) -> &mut Held {
        let key = (item.header().item, item.header().author);
        self.dirty.insert(RowKey::Item(key.0, key.1));
        let held = self.items.entry(key).or_default();
        held.mark = Some(item.mark());
        held.applied = applied;
        held.deleted = item.header().deleted;
        held.record = record;
        held
    }

    fn apply_item(
        &mut self,
        row: &SyncEntryOut,
        item: &VerifiedItem,
        record: Vec<u8>,
        shares: Vec<Share>,
        opened: Option<OpenedItem>,
    ) -> Outcome {
        let h = *item.header();
        let mine = h.author == self.keys.user();
        let personal = if mine { personal_wrap(&row.wrapped_keys) } else { None };
        let known =
            self.items.get(&(h.item, h.author)).is_some_and(|old| old.mark == Some(item.mark()));
        let author_left = !shares.is_empty() && shares.iter().all(|s| s.author_left);
        let held = self.remember(item, record, true);
        held.shown = true;
        // Another device sealed this version, and may have shared its key where
        // this one cannot see.
        held.fresh_key &= known;
        if let Some(personal) = personal {
            held.personal = personal;
        }
        held.blob_key = row.blob_key.clone();
        let before = held.live_groups();
        for (group, i) in &mut held.groups {
            i.on_row = shares.iter().any(|s| s.group == *group);
        }
        for s in shares {
            let i = held.groups.entry(s.group).or_default();
            i.on_row = true;
            i.shared(s.seq, h.updated_at_ms);
            i.key_number = s.key_number;
            i.share = s.bytes;
        }
        let groups = held.live_groups();
        let lost_groups: Vec<GroupId> = before
            .iter()
            .filter(|s| held.groups.get(s).is_some_and(|i| !i.on_row && i.seq > i.removed))
            .copied()
            .collect();
        if !lost_groups.is_empty() {
            held.fresh_key = false;
        }
        if mine {
            self.hide_others(h.item);
        }
        match opened {
            Some(opened) => Outcome::Applied(Box::new(ReceivedItem {
                item: h.item,
                author: h.author,
                version: item.mark().version,
                kind: h.kind,
                created_at_ms: h.created_at_ms,
                updated_at_ms: h.updated_at_ms,
                pinned: h.pinned,
                content: opened.content,
                metadata: opened.metadata,
                file: h.blob.map(|blob| ReceivedFile { blob_key: row.blob_key.clone(), blob }),
                groups,
                lost_groups,
                author_left,
            })),
            None if groups == before && lost_groups.is_empty() => {
                Outcome::Skipped(Reason::AlreadyHave)
            }
            None => Outcome::Groups { item: h.item, author: h.author, groups, lost_groups },
        }
    }

    fn apply_deletion(
        &mut self,
        item: &VerifiedItem,
        record: Vec<u8>,
        known: bool,
        row: &SyncEntryOut,
    ) -> Outcome {
        let h = *item.header();
        let mine = h.author == self.keys.user();
        let other = self.versions(h.item).any(|(a, held)| a != h.author && held.shown);
        // An item never seen as v3 may still be here from before.
        let here = self
            .items
            .get(&(h.item, h.author))
            .is_none_or(|held| held.shown || held.mark.is_none());
        let on_row: Vec<GroupId> =
            row.group_ids.iter().filter_map(|s| from_uuid(s)).map(GroupId).collect();
        let held = self.remember(item, record, true);
        held.shown = false;
        held.personal.clear();
        held.blob_key = None;
        held.fresh_key = false;
        for (group, i) in &mut held.groups {
            i.share.clear();
            i.on_row = on_row.contains(group);
        }
        if mine {
            for group in on_row {
                held.groups.entry(group).or_default().on_row = true;
            }
            self.hide_others(h.item);
        }
        if mine && other {
            Outcome::Hidden(h.item)
        } else if known || other || !here {
            Outcome::Skipped(Reason::AlreadyHave)
        } else {
            Outcome::Deleted { item: h.item, author: h.author }
        }
    }

    /// Check and apply one removal, from a pull or from `group:entry_removed`.
    /// Apply a pull's removals before its rows.
    pub fn open_removal(&mut self, r: &RemovalOut) -> Outcome {
        self.read_removal(r).unwrap_or_else(Outcome::from)
    }

    /// The server took a removal made with [`Vault::remove_from_group`].
    pub fn removal_sent(
        &mut self,
        group: GroupId,
        removal: &RemovalIn,
    ) -> Result<Outcome, VaultError> {
        let bytes = decode(&removal.removal)?;
        let me = self.keys.identity().clone();
        Ok(self.apply_removal(group, &bytes, &me).unwrap_or_else(Outcome::from))
    }

    fn read_removal(&mut self, r: &RemovalOut) -> Result<Outcome, Stop> {
        use Stop::Reject;
        let group = from_uuid(&r.group_id).map(GroupId).ok_or(Reject(Reason::RecordMismatch))?;
        let Some(text) = &r.removal else {
            // A v2 group has unsigned removals only. In a v3 space, one can still
            // concern a v2 item.
            let item = from_uuid(&r.client_id).map(ItemId).zip(entry_type_from(&r.entry_type));
            let is_v3 = item.is_some_and(|(id, entry_type)| {
                self.versions(ItemRef { id, entry_type }).any(|(_, h)| h.mark.is_some())
            });
            return if is_v3 {
                Err(Reject(Reason::UnsignedRemoval))
            } else {
                Ok(Outcome::Format2)
            };
        };
        let bytes = from_base64(text).ok_or(Reject(Reason::RecordMismatch))?;
        let (signer, code) = peek_signer(&bytes).map_err(|e| Reject(e.into()))?;
        let signer = self.pinned_signer(signer, code)?;
        self.apply_removal(group, &bytes, &signer)
    }

    /// `author_id` and `removed_by` beside the removal are not looked at: the
    /// signature says who acted and whose item it was.
    fn apply_removal(
        &mut self,
        group: GroupId,
        bytes: &[u8],
        signer: &TrustedIdentity,
    ) -> Result<Outcome, Stop> {
        let removal = match VerifiedRemoval::verify_by_author(bytes, signer) {
            Ok(r) if r.group == group => r,
            Ok(_) => return Err(Stop::Reject(Reason::RecordMismatch)),
            Err(Error::NotOwner) => {
                let wait = Stop::Wait(Reason::KeyMissing, Need::Group(group));
                let state = self.groups.get(&group).and_then(|s| s.state.as_ref()).ok_or(wait)?;
                VerifiedRemoval::verify(bytes, signer, state).map_err(|e| Stop::Reject(e.into()))?
            }
            Err(e) => return Err(Stop::Reject(e.into())),
        };
        let key = (removal.item, removal.author);
        let mine = removal.author == self.keys.user();
        // Remembered even for an item never seen: it may still come, later or
        // because the server holds it back.
        let held = self.items.entry(key).or_default();
        let i = held.groups.entry(group).or_default();
        if removal.share_seq <= i.removed {
            return Ok(Outcome::Skipped(Reason::AlreadyHave));
        }
        let was_live = i.live();
        i.removed = removal.share_seq;
        self.dirty.insert(RowKey::Item(key.0, key.1));
        if i.seq > i.removed {
            // Shared again since. The server's record is of an older removal.
            return Ok(Outcome::Skipped(Reason::LocalNewer));
        }
        i.on_row = false;
        i.share.clear();
        held.fresh_key = false;
        // An item never seen as v3 may still be here from before.
        if held.mark.is_some() && !(was_live && held.shown) {
            return Ok(Outcome::Skipped(Reason::AlreadyHave));
        }
        let last = held.live_groups().is_empty();
        if last && !mine {
            // The app drops its copy, so the same version may come again.
            held.applied = false;
            held.shown = false;
        }
        Ok(Outcome::Removed {
            item: removal.item,
            author: removal.author,
            group,
            by_owner: removal.by_owner,
            last,
        })
    }

    /// Open a downloaded file. Works whenever the item is held, also after a
    /// restart.
    pub fn open_file(
        &self,
        item: ItemRef,
        author: UserId,
        bytes: &[u8],
    ) -> Result<Zeroizing<Vec<u8>>, VaultError> {
        let held = self.items.get(&(item, author)).ok_or(VaultError::UnknownItem)?;
        let signer = self.signer(author)?;
        let verified = VerifiedItem::verify(&held.record, &signer)?;
        if author == self.keys.user() {
            let key = unwrap_personal(&self.keys, &verified, &held.personal)?;
            return Ok(verified.open_blob(&key, bytes)?);
        }
        let mut problem = Error::MissingKey;
        for (id, i) in held.groups.iter().filter(|(_, i)| i.live()) {
            let Some(group) = self.groups.get(id) else { continue };
            let (Some(state), Some(ring)) = (&group.state, &group.ring) else { continue };
            match open_group_share(&i.share, &signer, &verified, state, ring) {
                Ok(share) => return Ok(verified.open_blob(&share.key, bytes)?),
                Err(e) => problem = e,
            }
        }
        Err(problem.into())
    }
}
