//! A small server that follows the rules of the Python one: `src/keys/service.py`,
//! `src/spaces/member_lists.py`,
//! `sync_push` in `src/sync/sql.py` and `src/sync/service.py`. Tests turn it
//! hostile by changing what it stores or returns.

use std::collections::BTreeMap;

use crate::sync::signed_objects::{
    peek_signer, PinStore, SpaceId, SpaceState,
    TrustedIdentity, UserId, VerifiedBundle, VerifiedItem, VerifiedRemoval, VerifiedShare,
};
use crate::sync::vault::wire::*;

/// One owned page of a chain is this many lists, so tests cross pages.
const LISTS_PER_PAGE: usize = 2;

#[derive(Default, Clone)]
pub struct Account {
    pub bundle: Option<String>,
    pub marker: Option<String>,
    pub pins: Option<String>,
    pub pins_revision: u64,
    pub settings: Option<String>,
    pub settings_revision: u64,
}

#[derive(Default, Clone)]
pub struct Membership {
    pub ring_wrap: Option<String>,
    pub ring_key: u32,
    pub approval: Option<String>,
}

#[derive(Clone)]
pub struct ServerSpace {
    pub owner: UserId,
    pub members: BTreeMap<UserId, Membership>,
    pub lists: Vec<String>,
    pub state: Option<SpaceState>,
    pub rekey_requested_at: Option<u64>,
}

impl ServerSpace {
    fn key(&self) -> u32 {
        self.state.as_ref().map_or(0, SpaceState::key_number)
    }
}

type RowId = (UserId, String, String);

#[derive(Default, Clone)]
pub struct Server {
    pub clock: u64,
    pub accounts: BTreeMap<UserId, Account>,
    pub spaces: BTreeMap<SpaceId, ServerSpace>,
    pub rows: BTreeMap<RowId, SyncEntryOut>,
    pub removals: BTreeMap<(SpaceId, String, String), RemovalOut>,
    pub comments: Vec<CommentOut>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Pushed {
    Accepted,
    Refused(&'static str, Option<Box<SyncEntryOut>>),
}

fn uid(text: &str) -> UserId {
    UserId(from_uuid(text).unwrap())
}

fn sid(text: &str) -> SpaceId {
    SpaceId(from_uuid(text).unwrap())
}

fn raw(text: &str) -> Vec<u8> {
    from_base64(text).unwrap()
}

impl Server {
    pub fn tick(&mut self) -> u64 {
        self.clock += 1;
        self.clock
    }

    /// The server checks signatures against the bundles it stores.
    pub fn identity(&self, user: UserId) -> TrustedIdentity {
        let bundle = self.accounts[&user].bundle.as_ref().expect("no identity");
        let bundle = VerifiedBundle::parse(&raw(bundle)).unwrap();
        let mut pins = PinStore::new(UserId([255; 16]));
        pins.pin_first(&bundle, 1).unwrap();
        pins.trust(&bundle).unwrap()
    }

    pub fn put_bundle(&mut self, user: UserId, body: BundleIn) -> Result<(), &'static str> {
        let a = self.accounts.entry(user).or_default();
        match &a.bundle {
            Some(b) if *b != body.bundle => Err("identity_exists"),
            _ => {
                a.bundle = Some(body.bundle);
                Ok(())
            }
        }
    }

    pub fn account(&self, user: UserId) -> AccountKeysOut {
        let a = self.accounts.get(&user).cloned().unwrap_or_default();
        AccountKeysOut {
            bundle: a.bundle,
            marker: a.marker,
            pins_revision: a.pins_revision,
            settings_revision: a.settings_revision,
        }
    }

    pub fn put_marker(&mut self, user: UserId, body: MarkerIn) {
        self.accounts.get_mut(&user).unwrap().marker.get_or_insert(body.marker);
    }

    pub fn put_pins(&mut self, user: UserId, body: &PinsIn) -> Result<(), &'static str> {
        let revision = u64::from_be_bytes(raw(&body.pins)[18..26].try_into().unwrap());
        let a = self.accounts.get_mut(&user).unwrap();
        if revision != a.pins_revision + 1 {
            return Err("pins_changed");
        }
        a.pins = Some(body.pins.clone());
        a.pins_revision = revision;
        Ok(())
    }

    pub fn pins(&self, user: UserId) -> PinsOut {
        let a = &self.accounts[&user];
        PinsOut { pins: a.pins.clone(), revision: a.pins_revision }
    }

    pub fn put_settings(&mut self, user: UserId, body: &SettingsIn) -> Result<(), &'static str> {
        let revision = u64::from_be_bytes(raw(&body.settings)[18..26].try_into().unwrap());
        let a = self.accounts.get_mut(&user).unwrap();
        if revision != a.settings_revision + 1 {
            return Err("settings_changed");
        }
        (a.settings, a.settings_revision) = (Some(body.settings.clone()), revision);
        Ok(())
    }

    pub fn settings(&self, user: UserId) -> SettingsOut {
        let a = &self.accounts[&user];
        SettingsOut { settings: a.settings.clone(), revision: a.settings_revision }
    }

    pub fn lookup(&self, body: &LookupRequest) -> Vec<BundleOut> {
        body.user_ids
            .iter()
            .filter_map(|u| {
                let bundle = self.accounts.get(&uid(u))?.bundle.clone()?;
                Some(BundleOut { user_id: u.clone(), bundle })
            })
            .collect()
    }

    pub fn new_space(&mut self, space: SpaceId, owner: UserId, members: &[UserId]) {
        let members = std::iter::once(&owner).chain(members);
        let space_row = ServerSpace {
            owner,
            members: members.map(|u| (*u, Membership::default())).collect(),
            lists: vec![],
            state: None,
            rekey_requested_at: None,
        };
        self.spaces.insert(space, space_row);
    }

    pub fn leave(&mut self, space: SpaceId, user: UserId) {
        let now = self.tick();
        let s = self.spaces.get_mut(&space).unwrap();
        s.members.remove(&user);
        s.rekey_requested_at = Some(now);
    }

    pub fn chain(&self, space: SpaceId, user: UserId, after: u64) -> ChainOut {
        let s = &self.spaces[&space];
        let lists: Vec<String> =
            s.lists.iter().skip(after as usize).take(LISTS_PER_PAGE).cloned().collect();
        let last = after + lists.len() as u64;
        let listed = |u: &UserId| {
            s.state.as_ref().is_some_and(|st| st.is_listed(&self.identity(*u)))
        };
        ChainOut {
            next_after: (last < s.lists.len() as u64 && !lists.is_empty()).then_some(last),
            lists,
            ring_wrap: s.members[&user].ring_wrap.clone(),
            approvals: s
                .members
                .iter()
                .filter(|(u, m)| m.approval.is_some() && !listed(u))
                .map(|(u, m)| ApprovalOut {
                    user_id: to_uuid(&u.0),
                    approval: m.approval.clone().unwrap(),
                })
                .collect(),
            waiting: s
                .members
                .iter()
                .filter(|(_, m)| m.ring_key < s.key())
                .map(|(u, _)| to_uuid(&u.0))
                .collect(),
        }
    }

    pub fn publish(&mut self, space: SpaceId, user: UserId, body: &ChainIn) -> Result<(), &'static str> {
        let owner = self.identity(user);
        let bytes = raw(&body.member_list);
        let s = &self.spaces[&space];
        assert_eq!(s.owner, user, "404");
        // Bytes 70..78: the list's revision.
        let revision = u64::from_be_bytes(bytes[70..78].try_into().unwrap());
        if revision != s.lists.len() as u64 + 1 {
            return Err("list_changed");
        }
        let state = match s.state.clone() {
            None => SpaceState::open(&bytes, space, &owner).map_err(|_| "bad_object")?,
            Some(mut state) => {
                state.advance(&bytes, &owner).map_err(|_| "bad_object")?;
                // The server's own state has no approvals in it.
                SpaceState::open(&bytes, space, &owner).map_err(|_| "bad_object")?
            }
        };
        for m in state.members() {
            let known = self.accounts.get(&m.user).is_some_and(|a| a.bundle.is_some());
            if !s.members.contains_key(&m.user) || !known || self.identity(m.user).code() != m.code {
                return Err("members_changed");
            }
        }
        let new_key = state.key_number() != s.key();
        let s = self.spaces.get_mut(&space).unwrap();
        for (u, m) in &mut s.members {
            if new_key || state.members().any(|l| l.user == *u) {
                m.approval = None;
            }
        }
        for w in &body.wraps {
            assert_eq!(peek_signer(&raw(&w.ring_wrap)).unwrap().0, user, "bad_object");
            if state.members().any(|l| l.user == uid(&w.user_id)) {
                let m = s.members.get_mut(&uid(&w.user_id)).unwrap();
                (m.ring_wrap, m.ring_key) = (Some(w.ring_wrap.clone()), state.key_number());
            }
        }
        s.lists.push(body.member_list.clone());
        s.state = Some(state);
        Ok(())
    }

    pub fn wraps(&mut self, space: SpaceId, user: UserId, body: &WrapsIn) -> Result<usize, &'static str> {
        let me = self.identity(user);
        let s = self.spaces.get_mut(&space).unwrap();
        let state = s.state.as_ref().ok_or("no_list")?;
        if !state.is_listed(&me) {
            return Err("not_on_the_list");
        }
        let (key, owner) = (state.key_number(), s.owner == user);
        let mut done = 0;
        for w in &body.wraps {
            let to = uid(&w.user_id);
            let listed = state.members().any(|l| l.user == to);
            let Some(m) = s.members.get_mut(&to) else { continue };
            if (listed || m.approval.is_some()) && (owner || m.ring_key < key) {
                (m.ring_wrap, m.ring_key) = (Some(w.ring_wrap.clone()), key);
                done += 1;
            }
        }
        Ok(done)
    }

    /// An accepted invite or an approved join request.
    pub fn join(&mut self, space: SpaceId, by: UserId, user: UserId, body: &AdmitIn) -> Result<(), &'static str> {
        let approver = self.identity(by);
        let s = self.spaces.get_mut(&space).unwrap();
        let mut state = s.state.clone().ok_or("no_list")?;
        let member = state.admit(&raw(&body.approval), &approver).map_err(|_| "list_changed")?;
        assert_eq!(member.user, user);
        let m = Membership {
            ring_wrap: Some(body.ring_wrap.clone()),
            ring_key: state.key_number(),
            approval: Some(body.approval.clone()),
        };
        s.members.insert(user, m);
        Ok(())
    }

    pub fn push(&mut self, user: UserId, e: &PushEntry) -> Result<Pushed, &'static str> {
        let id = (user, e.client_id.clone(), e.entry_type.clone());
        let cur = self.rows.get(&id).cloned();
        let deleted = e.deleted_at.is_some();
        let mut version = 0;
        if e.format == 3 {
            version = self.check_entry(user, e)?;
        } else if self.accounts[&user].marker.is_some() || cur.as_ref().is_some_and(|c| c.format == 3) {
            return Ok(Pushed::Refused("newer_format", None));
        }
        let none = vec![];
        let current = cur.as_ref().map_or(&none, |c| &c.space_ids);
        let added: Vec<_> = e.space_ids.iter().filter(|s| !current.contains(s)).collect();
        let dropped: Vec<_> = current.iter().filter(|s| !e.space_ids.contains(s)).cloned().collect();
        if added.iter().any(|s| {
            !self.spaces.get(&sid(s)).is_some_and(|s| s.members.contains_key(&user))
        }) {
            return Err("not_a_member");
        }
        let mut reason = None;
        if e.format == 3 {
            for (space, share) in &e.shares {
                let kept = cur.as_ref().is_some_and(|c| c.shares.get(space) == Some(share));
                let key = VerifiedShare::verify(&raw(share), &self.identity(user)).unwrap().key_number;
                if !kept && self.spaces.get(&sid(space)).is_some_and(|s| s.key() != key) {
                    reason = Some("stale_space_key");
                }
            }
            if cur.as_ref().is_some_and(|c| c.format == 3)
                && dropped.iter().any(|s| !e.removals.contains_key(s))
            {
                return Err("unsigned_removal");
            }
            if let (None, Some(c)) = (reason, &cur) {
                let record = VerifiedItem::verify(&raw(e.record.as_ref().unwrap()), &self.identity(user));
                if c.record != e.record && c.version != record.unwrap().header().base_version {
                    reason = Some("newer_version");
                }
            }
        }
        if reason.is_none()
            && self.rows.iter().any(|((u, c, t), r)| {
                *u != user
                    && (c, t) == (&e.client_id, &e.entry_type)
                    && added.iter().any(|s| r.space_ids.contains(s))
            })
        {
            reason = Some("not_your_entry");
        }
        if let Some(r) = reason {
            let current = cur.filter(|_| r == "newer_version").map(Box::new);
            return Ok(Pushed::Refused(r, current));
        }
        let server_ts = self.tick();
        for space in dropped {
            let removal = RemovalOut {
                space_id: space.clone(),
                client_id: e.client_id.clone(),
                entry_type: e.entry_type.clone(),
                author_id: to_uuid(&user.0),
                removed_by: to_uuid(&user.0),
                server_ts,
                removal: e.removals.get(&space).cloned(),
            };
            self.removals.insert((sid(&space), e.client_id.clone(), e.entry_type.clone()), removal);
        }
        self.rows.insert(
            id,
            SyncEntryOut {
                client_id: e.client_id.clone(),
                user_id: to_uuid(&user.0),
                entry_type: e.entry_type.clone(),
                kind: Some(e.kind.clone()),
                encrypted_content: if deleted { String::new() } else { e.encrypted_content.clone() },
                encrypted_metadata: e.encrypted_metadata.clone().filter(|_| !deleted),
                // As the real one: an update never touches this column.
                created_at: cur.map_or(e.created_at, |c| c.created_at),
                updated_at: e.updated_at,
                server_ts,
                deleted_at: e.deleted_at,
                pinned: e.pinned,
                space_ids: e.space_ids.clone(),
                wrapped_keys: if deleted { "{}".into() } else { e.wrapped_keys.clone() },
                blob_key: e.blob_key.clone().filter(|_| !deleted),
                blob_size: e.blob_size.filter(|_| !deleted),
                trace_id: None,
                format: e.format,
                version,
                record: e.record.clone(),
                shares: e.shares.clone(),
            },
        );
        Ok(Pushed::Accepted)
    }

    fn check_entry(&self, user: UserId, e: &PushEntry) -> Result<u64, &'static str> {
        let me = self.identity(user);
        let r = VerifiedItem::verify(&raw(e.record.as_ref().ok_or("bad_object")?), &me);
        let r = r.map_err(|_| "bad_object")?;
        let h = r.header();
        let plain = to_uuid(&h.item.id.0) == e.client_id
            && entry_type_text(h.item.entry_type) == e.entry_type
            && (h.created_at_ms, h.updated_at_ms) == (e.created_at, e.updated_at)
            && h.deleted == e.deleted_at.is_some()
            && (h.deleted
                || (kind_text(h.kind) == e.kind
                    && h.pinned == e.pinned
                    && h.blob.map_or(0, |b| b.size) == e.blob_size.unwrap_or(0)));
        let spaces: Vec<_> = e.space_ids.iter().filter(|_| !h.deleted).collect();
        let one_each = e.shares.len() == spaces.len() && spaces.iter().all(|s| e.shares.contains_key(*s));
        let shares = e.shares.iter().all(|(s, text)| {
            VerifiedShare::verify(&raw(text), &me).is_ok_and(|x| x.space == sid(s) && x.is_for(&r))
        });
        let removals = e.removals.iter().all(|(s, text)| {
            VerifiedRemoval::verify_by_author(&raw(text), &me)
                .is_ok_and(|x| x.space == sid(s) && x.item == h.item)
        });
        if plain && one_each && shares && removals {
            Ok(h.base_version + 1)
        } else {
            Err("bad_object")
        }
    }

    /// `POST /spaces/{id}/entries/{client_id}/remove`.
    pub fn remove(&mut self, space: SpaceId, user: UserId, author: UserId, client_id: &str, body: &RemovalIn) {
        let server_ts = self.tick();
        let text = to_uuid(&space.0);
        let row = self.rows.get_mut(&(author, client_id.into(), "clipboard".into())).unwrap();
        row.space_ids.retain(|s| *s != text);
        row.shares.remove(&text);
        row.server_ts = server_ts;
        self.removals.insert(
            (space, client_id.into(), "clipboard".into()),
            RemovalOut {
                space_id: text,
                client_id: client_id.into(),
                entry_type: "clipboard".into(),
                author_id: to_uuid(&author.0),
                removed_by: to_uuid(&user.0),
                server_ts,
                removal: Some(body.removal.clone()),
            },
        );
    }

    /// Everything after `after`, trimmed to what `user` may see.
    pub fn pull(&self, user: UserId, after: u64) -> PullResponse {
        let mine: Vec<String> = self
            .spaces
            .iter()
            .filter(|(_, s)| s.members.contains_key(&user))
            .map(|(id, _)| to_uuid(&id.0))
            .collect();
        let mut entries: Vec<_> = self
            .rows
            .values()
            .filter(|r| r.server_ts > after)
            .filter(|r| uid(&r.user_id) == user || r.space_ids.iter().any(|s| mine.contains(s)))
            .map(|r| self.view(r, user, &mine))
            .collect();
        entries.sort_by_key(|r| r.server_ts);
        let mut removals: Vec<_> = self
            .removals
            .values()
            .filter(|r| r.server_ts > after && mine.contains(&r.space_id))
            .cloned()
            .collect();
        removals.sort_by_key(|r| r.server_ts);
        PullResponse { entries, removals, next_cursor: None, removals_incomplete: false }
    }

    fn view(&self, row: &SyncEntryOut, user: UserId, mine: &[String]) -> SyncEntryOut {
        let mut row = row.clone();
        if uid(&row.user_id) != user {
            row.space_ids.retain(|s| mine.contains(s));
            row.shares.retain(|s, _| mine.contains(s));
            row.wrapped_keys = "{}".into();
        }
        row
    }

    pub fn row(&self, user: UserId, author: UserId, client_id: &str) -> SyncEntryOut {
        let pull = self.pull(user, 0);
        let found = pull
            .entries
            .into_iter()
            .find(|r| uid(&r.user_id) == author && r.client_id == client_id);
        found.unwrap()
    }

    pub fn comment(&mut self, space: SpaceId, user: UserId, body: &CommentIn) -> Result<(), &'static str> {
        // Bytes 66..70: the key number.
        let key = u32::from_be_bytes(raw(&body.encrypted_body)[66..70].try_into().unwrap());
        if key != self.spaces[&space].key() {
            return Err("stale_space_key");
        }
        if self.comments.iter().any(|c| c.id == body.id) {
            return Err("comment_exists");
        }
        let created_at = self.tick();
        self.comments.push(CommentOut {
            id: body.id.clone(),
            space_id: to_uuid(&space.0),
            client_id: body.client_id.clone(),
            entry_type: body.entry_type.clone(),
            author_id: to_uuid(&user.0),
            encrypted_body: body.encrypted_body.clone(),
            format: body.format,
            created_at,
        });
        Ok(())
    }
}
