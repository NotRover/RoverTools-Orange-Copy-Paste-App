//! Groups: following the owner's chain of member lists, holding the Group Key,
//! and, for an owner, deciding when a new list or a new key is needed.

use std::collections::{BTreeMap, BTreeSet};

use super::super::signed_objects::{
    peek_signer, sign_approval, sign_first_list, sign_next_list, unwrap_ring, wrap_ring, Advance,
    Error, KeyRing, Member, Role, GroupId, GroupSettings, GroupState, TrustedIdentity, UserId,
};
use super::{
    state::RowKey,
    wire::{from_base64, from_uuid, to_base64, to_uuid, AdmitIn, ChainIn, ChainOut, RingWrapIn, WrapsIn},
    Vault, VaultError,
};

/// Most wraps the server takes in one `POST /groups/{id}/wraps`.
const MAX_WRAPS: usize = 256;

#[derive(Default)]
pub(super) struct Group {
    pub owner: Option<UserId>,
    /// The newest list accepted. Kept apart from `state`, which cannot be built
    /// while the owner's identity is in doubt.
    pub list: Option<Vec<u8>>,
    pub approvals: Vec<Vec<u8>>,
    /// The Group Keys as the server holds them for this account: sealed. With it,
    /// items open after a restart without a request.
    pub ring_wrap: Option<Vec<u8>>,
    /// The first key number each member is entitled to.
    pub since: BTreeMap<UserId, u32>,
    pub departed: BTreeMap<UserId, Departed>,
    /// People this owner's device let in, for when their approval ends with a key
    /// change before they are listed.
    pub allowed: BTreeSet<UserId>,
    /// Someone who holds the current key has to go. Nothing more is shared under
    /// it from this device.
    pub blocked: bool,
    /// The server's rekey request that the current key already answers.
    pub rekeyed_for: u64,
    pub state: Option<GroupState>,
    pub ring: Option<KeyRing>,
    pub problem: Option<Error>,
}

#[derive(Clone, Copy)]
pub(super) struct Departed {
    /// The last key they were given.
    pub last_key: u32,
    /// Everything they shared before leaving has had the chance to arrive.
    pub settled: bool,
    /// Which departure this was, in this run of the app.
    pub noticed: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyStatus {
    /// The owner has not started v3 for this group.
    NoList,
    Held,
    /// Held since this call. Offer waiting items again: those not sent into this
    /// group, and rows that answered `key_missing`.
    Arrived,
    /// Another member's app has to send it.
    Waiting,
    /// This account is not on the member list.
    NotAMember,
    /// Something is wrong with what the server returned. Nothing was adopted.
    Rejected(Error),
}

/// What reading a group's chain did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChainReport {
    /// Ask for the chain again after this revision.
    pub read_more: Option<u64>,
    /// Look these people up, then apply the same answer again.
    pub look_up: Vec<UserId>,
    pub key: KeyStatus,
    pub list_changed: bool,
    /// Members without the current key, for [`Vault::fill_gaps`].
    pub waiting: Vec<UserId>,
    /// Admissions that did not hold up. Those people are not members.
    pub refused: Vec<(UserId, Error)>,
}

/// What this device can do for members without the current key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GapFill {
    /// To send, when there is anyone to help.
    pub body: Option<WrapsIn>,
    /// Members to look up first. Then ask again.
    pub look_up: Vec<UserId>,
}

/// What an owner's device knows from the server and the user before it decides
/// about a list.
#[derive(Clone, Debug, Default)]
pub struct GroupFacts {
    /// The server's memberships. Only a claim: nobody is listed for it alone.
    pub members: Vec<UserId>,
    /// The user's own choice when it changed, or for a first list. Never take
    /// this from the server, which could turn on `share_history` for itself.
    pub settings: Option<GroupSettings>,
    /// `rekey_requested_at` as the server returns it.
    pub rekey_requested_at: Option<u64>,
    /// The user asked for a new key.
    pub force_new_key: bool,
}

pub enum ListPlan {
    UpToDate {
        waiting: Vec<(UserId, Error)>,
        unapproved: Vec<UserId>,
    },
    /// Look these people up, then plan again.
    LookUp(Vec<UserId>),
    Publish(Box<ListProposal>),
}

/// A new list, and possibly a new key. Only a proposal until the server takes it.
pub struct ListProposal {
    pub group: GroupId,
    pub body: ChainIn,
    pub new_key: bool,
    /// Members left off for now, and why: `not_pinned` when they have not
    /// published an identity, `identity_changed` until the user accepts it.
    pub waiting: Vec<(UserId, Error)>,
    /// In the group according to the server, but nobody signed for them. Ask the
    /// user, then call [`Vault::allow_member`].
    pub unapproved: Vec<UserId>,
    list: Vec<u8>,
    ring: KeyRing,
    own_wrap: Option<Vec<u8>>,
    answers_rekey: u64,
}

impl Group {
    fn code_of(&self, user: UserId) -> Option<Member> {
        self.state.as_ref()?.members().find(|m| m.user == user).copied()
    }

    /// The first key to hand to this person. A new member, or a new identity of
    /// an old one, starts at the current key unless the owner shares history.
    fn entitled_from(&self, person: &TrustedIdentity, settings: GroupSettings, current: u32) -> u32 {
        if settings.share_history {
            return 1;
        }
        let known = self.code_of(person.user()).is_some_and(|m| m.code == person.code());
        self.since.get(&person.user()).copied().filter(|_| known).unwrap_or(current)
    }

    /// Move to the next list, and keep track of who came and went with it.
    fn advance(&mut self, bytes: &[u8], owner: &TrustedIdentity, departure: u64) -> Result<bool, Error> {
        let before: Vec<Member> =
            self.state.iter().flat_map(|s| s.members().copied().collect::<Vec<_>>()).collect();
        let old_key = self.state.as_ref().map_or(0, GroupState::key_number);
        let state = match &mut self.state {
            Some(state) => match state.advance(bytes, owner)? {
                Advance::Unchanged => return Ok(false),
                Advance::Advanced { new_key } => {
                    if new_key {
                        self.approvals.clear();
                    }
                    &*state
                }
            },
            None => return Err(Error::Gap),
        };
        let from = if state.settings().share_history { 1 } else { state.key_number() };
        for member in state.members() {
            if !before.contains(member) {
                self.since.insert(member.user, from);
            }
            self.departed.remove(&member.user);
        }
        for gone in before.iter().filter(|b| !state.members().any(|m| m.user == b.user && m.code == b.code)) {
            if !state.members().any(|m| m.user == gone.user) {
                self.since.remove(&gone.user);
                let d = Departed { last_key: old_key, settled: false, noticed: departure };
                self.departed.insert(gone.user, d);
            }
        }
        self.list = Some(bytes.to_vec());
        self.blocked = false;
        Ok(true)
    }

    /// Start from the owner's first list. Reading a chain from its beginning is
    /// what tells this device who was ever a member, and since which key.
    fn start(&mut self, bytes: &[u8], group: GroupId, owner: &TrustedIdentity) -> Result<(), Error> {
        let state = GroupState::open(bytes, group, owner)?;
        if state.revision() != 1 {
            return Err(Error::Gap);
        }
        self.since = state.members().map(|m| (m.user, 1)).collect();
        self.owner = Some(owner.user());
        self.list = Some(bytes.to_vec());
        self.state = Some(state);
        Ok(())
    }

    fn admit(&mut self, approval: Vec<u8>, approver: &TrustedIdentity) -> Result<bool, Error> {
        let state = self.state.as_mut().ok_or(Error::Gap)?;
        let known = state.members().count();
        let member = state.admit(&approval, approver)?;
        if state.members().count() == known {
            return Ok(false);
        }
        let from = if state.settings().share_history { 1 } else { state.key_number() };
        self.since.insert(member.user, from);
        self.departed.remove(&member.user);
        self.approvals.push(approval);
        Ok(true)
    }

    /// The state and the key, when something may be shared here now.
    pub fn ready(&self, me: &TrustedIdentity) -> Result<(&GroupState, &KeyRing), Error> {
        let state = self.state.as_ref().ok_or(self.problem.unwrap_or(Error::MissingKey))?;
        if !state.is_member(me) {
            return Err(Error::NotMember);
        }
        if self.blocked {
            return Err(Error::RemovalNeedsNewKey);
        }
        match &self.ring {
            Some(ring) if ring.matches(state) => Ok((state, ring)),
            _ => Err(Error::MissingKey),
        }
    }
}

impl Vault {
    /// What to pass as `after_revision` when reading this group's chain.
    pub fn chain_position(&self, group: GroupId) -> u64 {
        self.groups.get(&group).and_then(|s| s.state.as_ref()).map_or(0, GroupState::revision)
    }

    /// Whether a list of this group was ever seen, also one that was refused.
    pub fn has_list(&self, group: GroupId) -> bool {
        self.groups.get(&group).is_some_and(|s| s.list.is_some() || s.state.is_some() || s.problem.is_some())
    }

    /// Whether an item can be shared into this group now, and if not, why.
    pub fn group_ready(&self, group: GroupId) -> Result<(), Error> {
        let group = self.groups.get(&group).ok_or(Error::MissingKey)?;
        group.ready(self.keys.identity()).map(|_| ())
    }

    /// Who owns this group, once their list was accepted.
    pub fn group_owner(&self, group: GroupId) -> Option<UserId> {
        self.groups.get(&group)?.owner
    }

    /// The settings the owner signed. Show and apply these, not the server's.
    pub fn group_settings(&self, group: GroupId) -> Option<GroupSettings> {
        Some(self.groups.get(&group)?.state.as_ref()?.settings())
    }

    /// Members by the owner's list and signed approvals.
    pub fn group_members(&self, group: GroupId) -> Vec<UserId> {
        let state = self.groups.get(&group).and_then(|s| s.state.as_ref());
        state.map(|s| s.members().map(|m| m.user).collect()).unwrap_or_default()
    }

    /// Take in one answer from `GET /groups/{id}/chain`, read after
    /// [`Vault::chain_position`]. `owner` is the group's owner as the server
    /// names it, and is only believed the first time.
    ///
    /// Safe to repeat: what was accepted before is skipped.
    pub fn apply_chain(
        &mut self,
        id: GroupId,
        owner: UserId,
        chain: &ChainOut,
    ) -> Result<ChainReport, VaultError> {
        let mut report = ChainReport {
            read_more: None,
            look_up: Vec::new(),
            key: KeyStatus::NoList,
            list_changed: false,
            waiting: chain.waiting.iter().filter_map(|u| from_uuid(u)).map(UserId).collect(),
            refused: Vec::new(),
        };
        self.reopen_group(id);
        let known = self.groups.get(&id);
        if known.is_some_and(|s| s.owner.is_some_and(|o| o != owner)) {
            report.key = KeyStatus::Rejected(Error::NotOwner);
            return Ok(report);
        }
        if chain.lists.is_empty() && known.is_none_or(|s| s.list.is_none()) {
            return Ok(report);
        }
        let owner = match self.signer(owner) {
            Ok(o) => o,
            Err(Error::NotPinned) => {
                report.look_up.push(owner);
                report.key = KeyStatus::Waiting;
                return Ok(report);
            }
            Err(e) => {
                report.key = KeyStatus::Rejected(e);
                return Ok(report);
            }
        };
        self.dirty.insert(RowKey::Group(id));
        let group = self.groups.entry(id).or_default();
        if group.list.is_some() && group.state.is_none() {
            // The saved list does not open. Starting over from the server's would
            // throw away what stops it from showing an older one.
            report.key = KeyStatus::Rejected(group.problem.unwrap_or(Error::BrokenChain));
            return Ok(report);
        }
        for text in &chain.lists {
            let bytes = from_base64(text).ok_or(VaultError::BadText)?;
            let result = if group.state.is_none() {
                group.start(&bytes, id, &owner).map(|()| true)
            } else {
                self.departures += 1;
                group.advance(&bytes, &owner, self.departures)
            };
            match result {
                Ok(new) => report.list_changed |= new,
                Err(e) => {
                    report.key = KeyStatus::Rejected(e);
                    return Ok(report);
                }
            }
        }
        if chain.next_after.is_some() {
            report.read_more = group.state.as_ref().map(GroupState::revision);
            report.key = KeyStatus::Waiting;
            return Ok(report);
        }
        self.apply_approvals(id, chain, &mut report)?;
        report.key = self.apply_ring(id, chain, &mut report)?;
        Ok(report)
    }

    fn apply_approvals(
        &mut self,
        id: GroupId,
        chain: &ChainOut,
        report: &mut ChainReport,
    ) -> Result<(), VaultError> {
        for a in &chain.approvals {
            let user = from_uuid(&a.user_id).map(UserId).ok_or(VaultError::BadText)?;
            let bytes = from_base64(&a.approval).ok_or(VaultError::BadText)?;
            let result = peek_signer(&bytes).and_then(|(approver, _)| {
                let approver = self.signer(approver).inspect_err(|e| {
                    if *e == Error::NotPinned {
                        report.look_up.push(approver);
                    }
                })?;
                let group = self.groups.get_mut(&id).ok_or(Error::Gap)?;
                group.admit(bytes, &approver)
            });
            match result {
                Ok(_) | Err(Error::NotPinned) => {}
                Err(e) => report.refused.push((user, e)),
            }
        }
        Ok(())
    }

    fn apply_ring(
        &mut self,
        id: GroupId,
        chain: &ChainOut,
        report: &mut ChainReport,
    ) -> Result<KeyStatus, VaultError> {
        let me = self.keys.identity().clone();
        let Some((group, state)) = self.groups.get(&id).and_then(|s| Some((s, s.state.as_ref()?)))
        else {
            return Ok(KeyStatus::NoList);
        };
        if !state.is_member(&me) {
            return Ok(KeyStatus::NotAMember);
        }
        if group.ring.as_ref().is_some_and(|r| r.matches(state)) {
            return Ok(KeyStatus::Held);
        }
        let Some(text) = &chain.ring_wrap else { return Ok(KeyStatus::Waiting) };
        let bytes = from_base64(text).ok_or(VaultError::BadText)?;
        let opened = peek_signer(&bytes).and_then(|(sender, _)| {
            let trusted = self.signer(sender).inspect_err(|e| {
                if *e == Error::NotPinned {
                    report.look_up.push(sender);
                }
            })?;
            unwrap_ring(&bytes, &self.keys, &trusted, state)
        });
        Ok(match opened {
            Ok(ring) => {
                if let Some(group) = self.groups.get_mut(&id) {
                    group.ring = Some(ring);
                    group.ring_wrap = Some(bytes);
                }
                KeyStatus::Arrived
            }
            Err(Error::NotPinned) => KeyStatus::Waiting,
            // The server still holds the wrap of the key before this one.
            Err(Error::WrongKeyNumber) if report.waiting.contains(&me.user()) => KeyStatus::Waiting,
            Err(e) => KeyStatus::Rejected(e),
        })
    }

    /// Rebuild a group from its saved list, once its owner can be checked.
    pub(super) fn reopen_group(&mut self, id: GroupId) {
        let Some(group) = self.groups.get(&id) else { return };
        let (Some(list), Some(owner), None) = (&group.list, group.owner, &group.state) else {
            return;
        };
        let opened = self.signer(owner).and_then(|o| GroupState::open(list, id, &o)).map(|mut s| {
            for a in &group.approvals {
                // An approver whose identity changed since no longer admits anyone.
                let _ = peek_signer(a).and_then(|(u, _)| self.signer(u)).and_then(|u| s.admit(a, &u));
            }
            s
        });
        let ring = match (&opened, &group.ring_wrap) {
            (Ok(state), Some(wrap)) => peek_signer(wrap)
                .and_then(|(u, _)| self.signer(u))
                .and_then(|sender| unwrap_ring(wrap, &self.keys, &sender, state))
                .ok(),
            _ => None,
        };
        if let Some(group) = self.groups.get_mut(&id) {
            group.problem = opened.as_ref().err().copied();
            group.state = opened.ok();
            group.ring = ring;
        }
    }

    pub(super) fn reopen_groups(&mut self) {
        let ids: Vec<_> = self.groups.keys().copied().collect();
        for id in ids {
            self.reopen_group(id);
        }
    }

    // -- For the owner --------------------------------------------------------

    /// The user lets this person into a group they own. Call it when the user
    /// confirms someone the server names as a member, and for each existing
    /// member the user keeps when a group moves to v3. An invite or approval
    /// made with [`Vault::admit`] does this too.
    pub fn allow_member(&mut self, group: GroupId, user: UserId) {
        self.groups.entry(group).or_default().allowed.insert(user);
        self.dirty.insert(RowKey::Group(group));
    }

    /// Take that back, for a revoked invite or a removed member.
    pub fn disallow_member(&mut self, group: GroupId, user: UserId) {
        if let Some(s) = self.groups.get_mut(&group) {
            s.allowed.remove(&user);
            self.dirty.insert(RowKey::Group(group));
        }
    }

    /// Decide whether a group this account owns needs a new list, and whether the
    /// list needs a new key. Apply the group's chain first, and read the members after
    /// it: somebody who joined in between would pass for somebody who left.
    ///
    /// Someone the server names is listed only when the current list has them, a
    /// signed approval admits them, or this device allowed them. Anyone who drops
    /// off takes a new key with them, and nothing more is shared from here until
    /// the server has taken it.
    pub fn plan_list(&mut self, id: GroupId, facts: &GroupFacts) -> Result<ListPlan, VaultError> {
        let me = self.keys.user();
        self.reopen_group(id);
        self.groups.entry(id).or_default();
        let group = &self.groups[&id];
        if group.owner.is_some_and(|o| o != me) {
            return Err(Error::NotOwner.into());
        }
        if group.list.is_some() && group.state.is_none() {
            return Err(group.problem.unwrap_or(Error::BrokenChain).into());
        }

        let (mut keep, mut waiting, mut unapproved, mut look_up) = (vec![], vec![], vec![], vec![]);
        for &user in facts.members.iter().collect::<BTreeSet<_>>() {
            if user == me {
                continue;
            }
            if group.code_of(user).is_none() && !group.allowed.contains(&user) {
                unapproved.push(user);
                continue;
            }
            match self.recipient(user) {
                Ok(person) if !self.absent.contains(&user) => keep.push(person),
                Err(Error::NotPinned) if !self.absent.contains(&user) => look_up.push(user),
                Err(e) if e != Error::NotPinned => waiting.push((user, e)),
                _ => waiting.push((user, Error::NotPinned)),
            }
        }
        if !look_up.is_empty() {
            return Ok(ListPlan::LookUp(look_up));
        }

        let members: Vec<Member> = keep.iter().map(Member::new).collect();
        let dropped: Vec<UserId> = group
            .state
            .iter()
            .flat_map(GroupState::members)
            .filter(|m| m.role == Role::Member && !members.contains(m))
            .map(|m| m.user)
            .collect();
        let rekey_ts = facts.rekey_requested_at.unwrap_or(0);
        let settings = facts
            .settings
            .or(group.state.as_ref().map(GroupState::settings))
            .ok_or(VaultError::UnknownGroup)?;
        let new_key = match &group.state {
            None => true,
            Some(_) => !dropped.is_empty() || facts.force_new_key || rekey_ts > group.rekeyed_for,
        };
        let unchanged = group.state.as_ref().is_some_and(|s| {
            !new_key && s.settings() == settings && keep.iter().all(|p| s.is_listed(p))
        });

        // People waiting for an identity come back by themselves once it is
        // settled. People who left do not.
        let gone: Vec<_> =
            dropped.iter().filter(|u| !facts.members.contains(u)).copied().collect();
        let mut proposal = None;
        if !unchanged {
            proposal = Some(self.propose(id, settings, &members, &keep, new_key)?);
        }
        if let Some(group) = self.groups.get_mut(&id) {
            for user in &gone {
                group.allowed.remove(user);
            }
            group.allowed.extend(waiting.iter().map(|(u, _)| *u));
            group.blocked = new_key && group.list.is_some();
            self.dirty.insert(RowKey::Group(id));
        }
        Ok(match proposal {
            None => ListPlan::UpToDate { waiting, unapproved },
            Some((list, ring, wraps, own_wrap)) => ListPlan::Publish(Box::new(ListProposal {
                group: id,
                body: ChainIn { member_list: to_base64(&list), wraps },
                new_key,
                waiting,
                unapproved,
                list,
                ring,
                own_wrap,
                answers_rekey: if new_key { rekey_ts } else { 0 },
            })),
        })
    }

    #[allow(clippy::type_complexity)] // the parts of a ListProposal
    fn propose(
        &self,
        id: GroupId,
        settings: GroupSettings,
        members: &[Member],
        keep: &[TrustedIdentity],
        new_key: bool,
    ) -> Result<(Vec<u8>, KeyRing, Vec<RingWrapIn>, Option<Vec<u8>>), VaultError> {
        let group = self.groups.get(&id).ok_or(VaultError::UnknownGroup)?;
        let me = self.keys.identity();
        let (list, ring) = match &group.state {
            None => {
                let ring = KeyRing::generate(id)?;
                (sign_first_list(&self.keys, settings, members, &ring)?, ring)
            }
            Some(state) => {
                let held = group.ring.as_ref().filter(|r| r.matches(state));
                let held = held.ok_or(Error::MissingKey)?;
                let ring =
                    if new_key { held.rotate()? } else { held.starting_at(held.first_number())? };
                (sign_next_list(&self.keys, state, settings, members, &ring)?, ring)
            }
        };
        let next = GroupState::open(&list, id, me)?;
        let mut wraps = Vec::new();
        for person in keep {
            // With the same key, only someone new to it needs a wrap. The rest
            // have one, or are filled in with the other gaps.
            if new_key || group.code_of(person.user()).is_none() {
                let from = group.entitled_from(person, settings, ring.number());
                wraps.push(self.wrap_for(person, &next, &ring, from)?);
            }
        }
        let own_wrap = if new_key {
            // The only copy of the new key that outlives this process.
            let wrap = wrap_ring(&self.keys, &next, &ring, me)?;
            wraps.push(RingWrapIn { user_id: to_uuid(&me.user().0), ring_wrap: to_base64(&wrap) });
            Some(wrap)
        } else {
            None
        };
        Ok((list, ring, wraps, own_wrap))
    }

    /// The server took the list. When the answer was lost, read the chain instead:
    /// it says which list won, and this device's own wrap comes with it.
    pub fn list_published(&mut self, p: ListProposal) -> Result<(), VaultError> {
        let me = self.keys.identity().clone();
        let group = self.groups.entry(p.group).or_default();
        if group.state.is_none() {
            group.start(&p.list, p.group, &me)?;
        } else {
            self.departures += 1;
            group.advance(&p.list, &me, self.departures)?;
        }
        group.ring = Some(p.ring);
        if p.own_wrap.is_some() {
            group.ring_wrap = p.own_wrap;
        }
        group.rekeyed_for = group.rekeyed_for.max(p.answers_rekey);
        self.dirty.insert(RowKey::Group(p.group));
        Ok(())
    }

    // -- For any member -------------------------------------------------------

    /// Send the current key to members who wait for it.
    ///
    /// A member entitled to older keys than this device holds is left for someone
    /// else: the server lets a member fill a gap only once.
    pub fn fill_gaps(
        &self,
        id: GroupId,
        waiting: &[UserId],
    ) -> Result<GapFill, VaultError> {
        let me = self.keys.identity();
        let mut fill = GapFill { body: None, look_up: Vec::new() };
        let group = self.groups.get(&id).ok_or(VaultError::UnknownGroup)?;
        let Ok((state, ring)) = group.ready(me) else { return Ok(fill) };
        if !state.is_listed(me) {
            return Ok(fill);
        }
        let mut wraps = Vec::new();
        for &user in waiting.iter().filter(|u| **u != me.user()) {
            let person = match self.recipient(user) {
                Ok(person) => person,
                Err(Error::NotPinned) if group.code_of(user).is_some() && !self.absent.contains(&user) => {
                    fill.look_up.push(user);
                    continue;
                }
                Err(_) => continue,
            };
            let from = group.entitled_from(&person, state.settings(), state.key_number());
            if !state.is_member(&person) || (from < ring.first_number() && !state.is_owner(me)) {
                continue;
            }
            wraps.push(self.wrap_for(&person, state, ring, from)?);
            if wraps.len() == MAX_WRAPS {
                break;
            }
        }
        fill.body = (!wraps.is_empty()).then_some(WrapsIn { wraps });
        Ok(fill)
    }

    /// Let someone in: the body for an invite's admission, or the `admission` of
    /// a join request. On 409 `list_changed`, read the chain and sign again.
    pub fn admit(
        &mut self,
        id: GroupId,
        user: UserId,
        now_ms: u64,
    ) -> Result<AdmitIn, VaultError> {
        let me = self.keys.identity().clone();
        let person = self.recipient(user)?;
        let group = self.groups.get(&id).ok_or(VaultError::UnknownGroup)?;
        let (state, ring) = group.ready(&me)?;
        let approval = sign_approval(&self.keys, state, &person, now_ms)?;
        // Wrapping needs a member, and this person is one only once the server
        // has taken the approval.
        let mut admitted = state.clone();
        admitted.admit(&approval, &me)?;
        let from = group.entitled_from(&person, state.settings(), state.key_number());
        let wrap = self.wrap_for(&person, &admitted, ring, from)?;
        if state.is_owner(&me) {
            self.allow_member(id, user);
        }
        Ok(AdmitIn { approval: to_base64(&approval), ring_wrap: wrap.ring_wrap })
    }

    fn wrap_for(
        &self,
        person: &TrustedIdentity,
        state: &GroupState,
        ring: &KeyRing,
        from: u32,
    ) -> Result<RingWrapIn, Error> {
        let ring = ring.starting_at(from.max(ring.first_number()))?;
        let wrap = wrap_ring(&self.keys, state, &ring, person)?;
        Ok(RingWrapIn { user_id: to_uuid(&person.user().0), ring_wrap: to_base64(&wrap) })
    }
}

#[cfg(test)]
impl Vault {
    /// Lose a group's key, as if the saved wrap had been damaged.
    pub(super) fn restart_ring(&mut self, id: GroupId) {
        if let Some(s) = self.groups.get_mut(&id) {
            s.ring = None;
            s.ring_wrap = None;
        }
    }
}
