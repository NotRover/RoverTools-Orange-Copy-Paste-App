//! Who is in a group: the owner's signed member list, the rules for replacing
//! it, and signed approvals that admit someone before the owner is next online.

use super::{
    encoding::kind,
    identity::{open_signed, SIGNATURE_LEN},
    labels,
    primitives::hash,
    ring::KeyRing,
    AccountKeys, Error, IdentityCode, GroupId, TrustedIdentity, UserId,
};

/// Most members one group can have, the owner included.
pub const MAX_MEMBERS: usize = 1024;
const MEMBER_LEN: usize = 16 + 32 + 1;
const LIST_FIXED_LEN: usize = 2 + 48 + 16 + 4 + 8 + 1 + 1 + 32 + 32 + 2;
const MAX_LIST_LEN: usize = LIST_FIXED_LEN + MAX_MEMBERS * MEMBER_LEN + SIGNATURE_LEN;
const APPROVAL_LEN: usize = 2 + 48 + 16 + 4 + 8 + 48 + 8 + SIGNATURE_LEN;
const NO_LIST: [u8; 32] = [0; 32];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Owner,
    Member,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Member {
    pub user: UserId,
    pub code: IdentityCode,
    pub role: Role,
}

impl Member {
    /// A member entry for someone whose identity is pinned.
    pub fn new(identity: &TrustedIdentity) -> Self {
        Self { user: identity.user(), code: identity.code(), role: Role::Member }
    }

    fn is(&self, identity: &TrustedIdentity) -> bool {
        self.user == identity.user() && self.code == identity.code()
    }
}

/// Who may admit people.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApprovalPolicy {
    OwnerOnly,
    AnyMember,
}

/// Choices the owner signs along with the members.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GroupSettings {
    pub approval: ApprovalPolicy,
    /// Whether a new member is given the older Group Keys too. Signed so the
    /// server cannot turn it on; the person wrapping the keys applies it.
    pub share_history: bool,
}

#[derive(Clone)]
struct MemberList {
    group: GroupId,
    owner: UserId,
    key_number: u32,
    revision: u64,
    settings: GroupSettings,
    commitment: [u8; 32],
    previous: [u8; 32],
    members: Vec<Member>,
}

impl MemberList {
    fn encode(&self, owner: &AccountKeys) -> Result<Vec<u8>, Error> {
        let mut w = owner.begin(kind::MEMBER_LIST);
        w.bytes(&self.group.0)
            .u32(self.key_number)
            .counter(self.revision)?
            .u8(match self.settings.approval {
                ApprovalPolicy::OwnerOnly => 1,
                ApprovalPolicy::AnyMember => 2,
            })
            .u8(self.settings.share_history.into())
            .bytes(&self.commitment)
            .bytes(&self.previous)
            .u16(u16::try_from(self.members.len()).map_err(|_| Error::TooLarge)?);
        for m in &self.members {
            w.bytes(&m.user.0).bytes(&m.code.0).u8(match m.role {
                Role::Owner => 1,
                Role::Member => 2,
            });
        }
        Ok(owner.finish(labels::SIG_LIST, w))
    }

    /// Verify and parse. Returns the list and its hash.
    fn verify(bytes: &[u8], owner: &TrustedIdentity) -> Result<(Self, [u8; 32]), Error> {
        let (body, mut r) =
            open_signed(bytes, kind::MEMBER_LIST, labels::SIG_LIST, MAX_LIST_LEN, owner)?;
        let group = GroupId(r.array()?);
        let key_number = r.u32()?;
        let revision = r.counter()?;
        let approval = match r.u8()? {
            1 => ApprovalPolicy::OwnerOnly,
            2 => ApprovalPolicy::AnyMember,
            _ => return Err(Error::Malformed),
        };
        let share_history = r.bool()?;
        let commitment = r.array()?;
        let previous = r.array()?;
        let count = usize::from(r.u16()?);
        if count > MAX_MEMBERS {
            return Err(Error::TooLarge);
        }
        let mut members = Vec::with_capacity(count);
        for _ in 0..count {
            members.push(Member {
                user: UserId(r.array()?),
                code: IdentityCode(r.array()?),
                role: match r.u8()? {
                    1 => Role::Owner,
                    2 => Role::Member,
                    _ => return Err(Error::Malformed),
                },
            });
        }
        r.finish()?;
        let list = Self {
            group,
            owner: owner.user(),
            key_number,
            revision,
            settings: GroupSettings { approval, share_history },
            commitment,
            previous,
            members,
        };
        list.check(owner)?;
        Ok((list, hash(labels::HASH_LIST, body)))
    }

    /// Rules one list must meet on its own.
    fn check(&self, owner: &TrustedIdentity) -> Result<(), Error> {
        let first = self.revision == 1;
        let sorted = self.members.windows(2).all(|p| p[0].user < p[1].user);
        let owners: Vec<_> = self.members.iter().filter(|m| m.role == Role::Owner).collect();
        let ok = self.revision >= 1
            && self.key_number >= 1
            // The number starts at 1 and gains at most one per list.
            && u64::from(self.key_number) <= self.revision
            && first == (self.previous == NO_LIST)
            && sorted
            && matches!(owners[..], [only] if only.is(owner));
        if ok {
            Ok(())
        } else {
            Err(Error::Malformed)
        }
    }

    fn lists(&self, member: &Member) -> bool {
        self.members.iter().any(|m| m.user == member.user && m.code == member.code)
    }

    /// Whether `self` may directly follow `previous`.
    fn check_follows(&self, previous: &MemberList, previous_hash: &[u8; 32]) -> Result<(), Error> {
        if self.group != previous.group {
            return Err(Error::WrongGroup);
        }
        if self.owner != previous.owner {
            return Err(Error::NotOwner);
        }
        if self.previous != *previous_hash {
            return Err(Error::BrokenChain);
        }
        let same_key = self.commitment == previous.commitment;
        if self.key_number == previous.key_number {
            if !same_key {
                return Err(Error::KeyNumberMismatch);
            }
            // Someone who lost their place still holds this key.
            if !previous.members.iter().all(|m| self.lists(m)) {
                return Err(Error::RemovalNeedsNewKey);
            }
        } else if Some(self.key_number) != previous.key_number.checked_add(1) || same_key {
            return Err(Error::KeyNumberMismatch);
        }
        Ok(())
    }
}

/// Result of [`GroupState::advance`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Advance {
    /// The list already held.
    Unchanged,
    /// A new list. `new_key` means a new Group Key has to be fetched.
    Advanced { new_key: bool },
}

/// The newest verified member list of one group, plus the people admitted since.
///
/// Persist [`GroupState::list_bytes`] and the approvals, and rebuild the state
/// from them with [`GroupState::open`] and [`GroupState::admit`]. The stored
/// list is what stops the server from showing an older one later.
#[derive(Clone)]
pub struct GroupState {
    list: MemberList,
    hash: [u8; 32],
    bytes: Vec<u8>,
    admitted: Vec<Member>,
}

impl GroupState {
    /// Start from a list signed by the group's pinned owner.
    ///
    /// For a group this device has never seen, the server chooses which signed
    /// list to show, so it may be an old one. Every later step is checked.
    pub fn open(bytes: &[u8], group: GroupId, owner: &TrustedIdentity) -> Result<Self, Error> {
        let (list, hash) = MemberList::verify(bytes, owner)?;
        if list.group != group {
            return Err(Error::WrongGroup);
        }
        Ok(Self { list, hash, bytes: bytes.to_vec(), admitted: Vec::new() })
    }

    /// Move to the next list. On an error the state does not change.
    pub fn advance(&mut self, bytes: &[u8], owner: &TrustedIdentity) -> Result<Advance, Error> {
        let (next, hash) = MemberList::verify(bytes, owner)?;
        if next.group != self.list.group {
            return Err(Error::WrongGroup);
        }
        if next.revision <= self.list.revision {
            return if hash == self.hash {
                Ok(Advance::Unchanged)
            } else if next.revision == self.list.revision {
                Err(Error::Fork)
            } else {
                Err(Error::Rollback)
            };
        }
        if next.revision != self.list.revision + 1 {
            return Err(Error::Gap);
        }
        next.check_follows(&self.list, &self.hash)?;
        let new_key = next.key_number != self.list.key_number;
        if new_key {
            // Approvals name a key number, so a new key ends all of them.
            self.admitted.clear();
        } else {
            self.admitted.retain(|m| !next.lists(m));
        }
        self.list = next;
        self.hash = hash;
        self.bytes = bytes.to_vec();
        Ok(Advance::Advanced { new_key })
    }

    /// Accept a signed approval. The admitted person counts as a member until
    /// the owner's next list or the next key, whichever comes first.
    pub fn admit(&mut self, approval: &[u8], approver: &TrustedIdentity) -> Result<Member, Error> {
        let (_, mut r) =
            open_signed(approval, kind::APPROVAL, labels::SIG_APPROVAL, APPROVAL_LEN, approver)?;
        let group = GroupId(r.array()?);
        let key_number = r.u32()?;
        let revision = r.counter()?;
        let member = Member {
            user: UserId(r.array()?),
            code: IdentityCode(r.array()?),
            role: Role::Member,
        };
        let _approved_at_ms = r.counter()?;
        r.finish()?;

        if group != self.list.group {
            return Err(Error::WrongGroup);
        }
        // A removal always comes with a new key, so this is also what stops an
        // old approval from bringing a removed person back.
        if key_number != self.list.key_number {
            return Err(Error::WrongKeyNumber);
        }
        if revision > self.list.revision {
            return Err(Error::Gap);
        }
        self.require_approver(approver)?;
        let known = self.members().find(|m| m.user == member.user).copied();
        match known {
            Some(known) if known.code != member.code => Err(Error::IdentityChanged),
            Some(known) => Ok(known),
            None if self.list.members.len() + self.admitted.len() >= MAX_MEMBERS => {
                Err(Error::TooLarge)
            }
            None => {
                self.admitted.push(member);
                Ok(member)
            }
        }
    }

    pub fn group(&self) -> GroupId {
        self.list.group
    }

    pub fn owner(&self) -> UserId {
        self.list.owner
    }

    pub fn key_number(&self) -> u32 {
        self.list.key_number
    }

    pub fn revision(&self) -> u64 {
        self.list.revision
    }

    pub fn settings(&self) -> GroupSettings {
        self.list.settings
    }

    /// The signed list, exactly as received.
    pub fn list_bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Everyone on the list, then everyone admitted by approval.
    pub fn members(&self) -> impl Iterator<Item = &Member> {
        self.list.members.iter().chain(&self.admitted)
    }

    /// On the list or admitted, with this exact identity.
    pub fn is_member(&self, identity: &TrustedIdentity) -> bool {
        self.members().any(|m| m.is(identity))
    }

    pub fn is_owner(&self, identity: &TrustedIdentity) -> bool {
        self.list.members.iter().any(|m| m.role == Role::Owner && m.is(identity))
    }

    /// On the owner's list itself, which passing on keys and admitting others
    /// both require.
    pub fn is_listed(&self, identity: &TrustedIdentity) -> bool {
        self.list.members.iter().any(|m| m.is(identity))
    }

    pub(super) fn commitment(&self) -> &[u8; 32] {
        &self.list.commitment
    }

    fn require_approver(&self, approver: &TrustedIdentity) -> Result<(), Error> {
        let any = self.list.settings.approval == ApprovalPolicy::AnyMember;
        if self.is_owner(approver) || (any && self.is_listed(approver)) {
            Ok(())
        } else {
            Err(Error::NotAllowedToApprove)
        }
    }
}

/// Sign the first list of a new group. `members` leaves out the owner, who is
/// always added.
pub fn sign_first_list(
    owner: &AccountKeys,
    settings: GroupSettings,
    members: &[Member],
    ring: &KeyRing,
) -> Result<Vec<u8>, Error> {
    if ring.number() != 1 {
        return Err(Error::WrongKeyNumber);
    }
    sign_list(owner, settings, members, ring, 1, NO_LIST)?.encode(owner)
}

/// Sign the list that follows `state`. Refuses what other devices would refuse:
/// above all, dropping someone without a new key.
pub fn sign_next_list(
    owner: &AccountKeys,
    state: &GroupState,
    settings: GroupSettings,
    members: &[Member],
    ring: &KeyRing,
) -> Result<Vec<u8>, Error> {
    if !state.is_owner(owner.identity()) {
        return Err(Error::NotOwner);
    }
    if ring.group() != state.group() {
        return Err(Error::WrongGroup);
    }
    let list = sign_list(owner, settings, members, ring, state.revision() + 1, state.hash)?;
    list.check_follows(&state.list, &state.hash)?;
    // Someone let in by approval may already hold the key, so turning them away
    // takes a new one as well. Only the signer can check this.
    if list.key_number == state.key_number() && !state.admitted.iter().all(|m| list.lists(m)) {
        return Err(Error::RemovalNeedsNewKey);
    }
    list.encode(owner)
}

fn sign_list(
    owner: &AccountKeys,
    settings: GroupSettings,
    members: &[Member],
    ring: &KeyRing,
    revision: u64,
    previous: [u8; 32],
) -> Result<MemberList, Error> {
    if members.len() >= MAX_MEMBERS {
        return Err(Error::TooLarge);
    }
    let mut members = members.to_vec();
    members.push(Member { role: Role::Owner, ..Member::new(owner.identity()) });
    members.sort_by_key(|m| m.user);
    let list = MemberList {
        group: ring.group(),
        owner: owner.user(),
        key_number: ring.number(),
        revision,
        settings,
        commitment: ring.commitment(),
        previous,
        members,
    };
    list.check(owner.identity())?;
    Ok(list)
}

/// Admit `person` to the group as it stands now.
pub fn sign_approval(
    approver: &AccountKeys,
    state: &GroupState,
    person: &TrustedIdentity,
    now_ms: u64,
) -> Result<Vec<u8>, Error> {
    state.require_approver(approver.identity())?;
    let mut w = approver.begin(kind::APPROVAL);
    w.bytes(&state.group().0)
        .u32(state.key_number())
        .counter(state.revision())?
        .bytes(&person.user().0)
        .bytes(&person.code().0)
        .counter(now_ms)?;
    Ok(approver.finish(labels::SIG_APPROVAL, w))
}
