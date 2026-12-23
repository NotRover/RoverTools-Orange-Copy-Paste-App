//! Shared fixtures. `golden` pins the byte format, `xwing_draft` checks the KEM
//! against the draft, `ring_wrap` checks how wraps use it, `hostile` plays a compromised server.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod golden;
mod hostile;
mod ring_wrap;
mod roundtrip;
mod xwing_draft;

use sha2::{Digest, Sha256};

use super::*;

pub(super) const SPACE: SpaceId = SpaceId([0x51; 16]);
pub(super) const OPEN: SpaceSettings =
    SpaceSettings { approval: ApprovalPolicy::AnyMember, share_history: true };
pub(super) const CLOSED: SpaceSettings =
    SpaceSettings { approval: ApprovalPolicy::OwnerOnly, share_history: true };

/// A user whose master key and id are both the byte `n`.
pub(super) fn account(n: u8) -> AccountKeys {
    AccountKeys::derive(&[n; 32], UserId([n; 16])).unwrap()
}

/// `T` holds secrets and has no `Debug`, so `unwrap_err` cannot be used on it.
pub(super) fn err<T>(r: Result<T, Error>) -> Error {
    match r {
        Ok(_) => panic!("accepted what it should refuse"),
        Err(e) => e,
    }
}

/// Repeatable "random" bytes.
pub(super) fn counter_rng(seed: &'static str) -> impl FnMut(&mut [u8]) -> Result<(), Error> {
    let mut n = 0u64;
    move |out| {
        for chunk in out.chunks_mut(32) {
            let block = Sha256::new().chain_update(seed).chain_update(n.to_be_bytes()).finalize();
            chunk.copy_from_slice(&block[..chunk.len()]);
            n += 1;
        }
        Ok(())
    }
}

pub(super) fn item(n: u8) -> ItemRef {
    ItemRef { id: ItemId([n; 16]), entry_type: EntryType::Clipboard }
}

pub(super) fn draft(n: u8) -> ItemDraft {
    ItemDraft {
        item: item(n),
        kind: ItemKind::Text,
        created_at_ms: 1_700_000_000_000,
        updated_at_ms: 1_700_000_001_000,
        base_version: 0,
        pinned: false,
        blob: None,
    }
}

pub(super) fn tombstone(n: u8) -> TombstoneDraft {
    TombstoneDraft {
        item: item(n),
        kind: ItemKind::Text,
        created_at_ms: 1_700_000_000_000,
        deleted_at_ms: 1_700_000_002_000,
        base_version: 1,
    }
}

/// A space owned by account 1 with accounts 2 and 3 in it.
pub(super) struct Space {
    pub owner: AccountKeys,
    pub alice: AccountKeys,
    pub bob: AccountKeys,
    pub ring: KeyRing,
    pub state: SpaceState,
}

impl Space {
    pub fn new(settings: SpaceSettings) -> Self {
        let (owner, alice, bob) = (account(1), account(2), account(3));
        let ring = KeyRing::generate(SPACE).unwrap();
        let members = [Member::new(alice.identity()), Member::new(bob.identity())];
        let list = sign_first_list(&owner, settings, &members, &ring).unwrap();
        let state = SpaceState::open(&list, SPACE, owner.identity()).unwrap();
        Self { owner, alice, bob, ring, state }
    }

    /// The state another device would build from the same list.
    pub fn fresh_state(&self) -> SpaceState {
        SpaceState::open(self.state.list_bytes(), SPACE, self.owner.identity()).unwrap()
    }

    pub fn next_list(&self, members: &[&AccountKeys], ring: &KeyRing) -> Result<Vec<u8>, Error> {
        let members: Vec<_> = members.iter().map(|m| Member::new(m.identity())).collect();
        sign_next_list(&self.owner, &self.state, self.state.settings(), &members, ring)
    }
}
