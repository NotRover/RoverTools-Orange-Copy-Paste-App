//! `server` is a server that follows the rules, `Device` an app that follows the
//! call order. `flows` checks that they get along, `hostile` changes what the
//! server says, `moving` seals old items again, `fixture` writes requests for
//! the real service.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod fixture;
mod flows;
mod hostile;
mod moving;
mod server;

use std::collections::BTreeMap;

use super::*;
use crate::sync::signed_objects::*;
use server::{Pushed, Server};
use wire::*;

const HOME: SpaceId = SpaceId([0x51; 16]);
const WORK: SpaceId = SpaceId([0x52; 16]);
const NOW: u64 = 1_700_000_000_000;
const OPEN: SpaceSettings =
    SpaceSettings { approval: ApprovalPolicy::AnyMember, share_history: true };
const NO_HISTORY: SpaceSettings =
    SpaceSettings { approval: ApprovalPolicy::AnyMember, share_history: false };

fn user(n: u8) -> UserId {
    UserId([n; 16])
}

fn clip(n: u8) -> ItemRef {
    ItemRef { id: ItemId([n; 16]), entry_type: EntryType::Clipboard }
}

fn text_id(n: u8) -> String {
    to_uuid(&[n; 16])
}

/// One device of account `n`, whose master key is also the byte `n`.
struct Device {
    n: u8,
    vault: Vault,
    /// What the app's database holds.
    saved: SavedState,
    shown: BTreeMap<ItemRef, (UserId, Vec<u8>)>,
    waiting: Vec<SyncEntryOut>,
    cursor: u64,
    now: u64,
}

impl Device {
    /// Sign in, publish the identity, fetch the pins.
    fn new(server: &mut Server, n: u8) -> Self {
        let mut d = Self::offline(n);
        d.sign_in(server);
        d
    }

    fn offline(n: u8) -> Self {
        let saved = SavedState::default();
        let vault = Vault::open(&[n; 32], user(n), &saved).unwrap();
        let mut d = Self {
            n,
            vault,
            saved,
            shown: BTreeMap::new(),
            waiting: vec![],
            cursor: 0,
            now: NOW,
        };
        d.save();
        d
    }

    fn sign_in(&mut self, server: &mut Server) {
        let status = self.vault.check_account(&server.account(self.id())).unwrap();
        if status.publish_bundle {
            server.put_bundle(self.id(), self.vault.bundle()).unwrap();
        }
        self.vault.pins_from_server(&server.pins(self.id())).unwrap();
        self.save();
    }

    fn id(&self) -> UserId {
        user(self.n)
    }

    fn save(&mut self) {
        let changes = self.vault.take_changes().unwrap();
        self.saved.apply(changes);
    }

    /// Lose everything that was only in memory.
    fn restart(&mut self) {
        self.vault = Vault::open(&[self.n; 32], self.id(), &self.saved).unwrap();
    }

    fn tick(&mut self) -> u64 {
        self.now += 1000;
        self.now
    }

    fn meet(&mut self, server: &Server, people: &[UserId]) -> Vec<Sighting> {
        let answer = server.lookup(&Vault::lookup_request(people));
        let seen = self.vault.learn(people, &answer, NOW).unwrap();
        self.save();
        seen
    }

    fn read_chain(&mut self, server: &Server, space: SpaceId) -> ChainReport {
        let owner = server.spaces[&space].owner;
        loop {
            let chain = server.chain(space, self.id(), self.vault.chain_position(space));
            let report = self.vault.apply_chain(space, owner, &chain).unwrap();
            self.save();
            if !report.look_up.is_empty() {
                let sightings = self.meet(server, &report.look_up);
                if sightings.is_empty() {
                    return report;
                }
            } else if report.read_more.is_none() {
                return report;
            }
        }
    }

    fn plan(&mut self, server: &Server, space: SpaceId, settings: Option<SpaceSettings>) -> ListPlan {
        loop {
            let s = &server.spaces[&space];
            let facts = SpaceFacts {
                members: s.members.keys().copied().collect(),
                settings,
                rekey_requested_at: s.rekey_requested_at,
                force_new_key: false,
            };
            match self.vault.plan_list(space, &facts).unwrap() {
                ListPlan::LookUp(people) => {
                    self.meet(server, &people);
                }
                plan => {
                    self.save();
                    return plan;
                }
            }
        }
    }

    /// The whole of what an app does for one space. Returns whether a list was
    /// published.
    fn reconcile(&mut self, server: &mut Server, space: SpaceId) -> bool {
        self.reconcile_with(server, space, None)
    }

    fn reconcile_with(
        &mut self,
        server: &mut Server,
        space: SpaceId,
        settings: Option<SpaceSettings>,
    ) -> bool {
        let mut published = false;
        let mut report = self.read_chain(server, space);
        if server.spaces[&space].owner == self.id() {
            for _ in 0..3 {
                let ListPlan::Publish(p) = self.plan(server, space, settings) else { break };
                match server.publish(space, self.id(), &p.body) {
                    Ok(()) => {
                        self.vault.list_published(*p).unwrap();
                        self.save();
                        published = true;
                        break;
                    }
                    Err("list_changed") => {}
                    Err("members_changed") => {
                        let members: Vec<_> = server.spaces[&space].members.keys().copied().collect();
                        self.meet(server, &members);
                    }
                    Err(e) => panic!("{e}"),
                }
                report = self.read_chain(server, space);
            }
            report = ChainReport { waiting: self.read_chain(server, space).waiting, ..report };
        }
        let first = self.vault.fill_gaps(space, &report.waiting).unwrap();
        self.meet(server, &first.look_up);
        if let Some(wraps) = self.vault.fill_gaps(space, &report.waiting).unwrap().body {
            server.wraps(space, self.id(), &wraps).unwrap();
        }
        published
    }

    fn start_space(&mut self, server: &mut Server, space: SpaceId, others: &[u8], settings: SpaceSettings) {
        let others: Vec<_> = others.iter().map(|n| user(*n)).collect();
        server.new_space(space, self.id(), &others);
        for u in &others {
            self.vault.allow_member(space, *u);
        }
        assert!(self.reconcile_with(server, space, Some(settings)));
    }

    fn draft<'a>(&mut self, n: u8, content: &'a [u8], spaces: &'a [SpaceId]) -> Draft<'a> {
        let at = self.tick();
        Draft {
            item: clip(n),
            kind: ItemKind::Text,
            created_at_ms: at,
            updated_at_ms: at,
            pinned: false,
            content,
            metadata: b"label",
            file: FilePart::None,
            spaces,
            only_pin_or_spaces: false,
        }
    }

    fn seal(&mut self, n: u8, content: &[u8], spaces: &[SpaceId]) -> SealedPush {
        let draft = self.draft(n, content, spaces);
        self.vault.seal(&draft, self.now).unwrap()
    }

    /// Seal, send, and record the answer.
    fn put(&mut self, server: &mut Server, n: u8, content: &[u8], spaces: &[SpaceId]) -> PushEntry {
        let entry = self.seal(n, content, spaces).entry;
        assert_eq!(server.push(self.id(), &entry), Ok(Pushed::Accepted));
        self.accepted(&entry);
        self.shown.insert(clip(n), (self.id(), content.to_vec()));
        entry
    }

    fn accepted(&mut self, entry: &PushEntry) {
        self.vault.pushed(entry).unwrap();
        self.save();
    }

    fn delete(&mut self, server: &mut Server, n: u8) -> PushEntry {
        let at = self.tick();
        let entry = self
            .vault
            .seal_delete(&DeleteDraft {
                item: clip(n),
                deleted_at_ms: at,
                kind: ItemKind::Text,
                created_at_ms: at,
                spaces: &[],
            })
            .unwrap();
        assert_eq!(server.push(self.id(), &entry), Ok(Pushed::Accepted));
        self.accepted(&entry);
        self.shown.remove(&clip(n));
        entry
    }

    fn take(&mut self, row: &SyncEntryOut) -> Outcome {
        let outcome = self.vault.open_row(row);
        if matches!(outcome, Outcome::Waiting { .. }) {
            self.waiting.push(row.clone());
        }
        self.show(&outcome);
        self.save();
        outcome
    }

    fn take_removal(&mut self, r: &RemovalOut) -> Outcome {
        let outcome = self.vault.open_removal(r);
        self.show(&outcome);
        self.save();
        outcome
    }

    fn show(&mut self, outcome: &Outcome) {
        match outcome {
            Outcome::Applied(i) => {
                self.shown.insert(i.item, (i.author, i.content.to_vec()));
            }
            Outcome::Deleted { item, author } => {
                if self.shown.get(item).is_some_and(|(a, _)| a == author) {
                    self.shown.remove(item);
                }
            }
            Outcome::Hidden(item) => {
                self.shown.remove(item);
            }
            Outcome::Removed { item, author, last: true, .. } if *author != self.id() => {
                self.shown.remove(item);
            }
            _ => {}
        }
    }

    /// A complete pull, after the chains of every space.
    fn sync(&mut self, server: &Server) -> Vec<Outcome> {
        for (space, s) in &server.spaces {
            if s.members.contains_key(&self.id()) {
                self.read_chain(server, *space);
            }
        }
        let token = self.vault.pull_started();
        let pull = server.pull(self.id(), self.cursor);
        let people = self.vault.people_in(&pull);
        self.meet(server, &people);
        let mut out: Vec<_> = pull.removals.iter().map(|r| self.take_removal(r)).collect();
        for row in std::mem::take(&mut self.waiting).iter().chain(&pull.entries) {
            out.push(self.take(row));
        }
        self.vault.pull_finished(token);
        self.cursor = server.clock;
        self.save();
        out
    }

    fn sees(&self, n: u8) -> Option<&[u8]> {
        self.shown.get(&clip(n)).map(|(_, c)| c.as_slice())
    }

    /// Offer a row as a live event would, and name what came of it.
    fn try_row(&mut self, row: &SyncEntryOut) -> String {
        name(&self.take(row))
    }
}

fn name(o: &Outcome) -> String {
    match o {
        Outcome::Applied(_) => "applied".into(),
        Outcome::Spaces { .. } => "spaces".into(),
        Outcome::Deleted { .. } => "deleted".into(),
        Outcome::Hidden(_) => "hidden".into(),
        Outcome::Removed { .. } => "removed".into(),
        Outcome::Format2 => "format2".into(),
        Outcome::Skipped(r) => format!("skipped {}", r.code()),
        Outcome::Rejected(r) => format!("rejected {}", r.code()),
        Outcome::Waiting { reason, .. } => format!("waiting {}", reason.code()),
    }
}

/// An owner (1) and a member (2), one space, one shared item (10) that both see.
fn pair() -> (Server, Device, Device) {
    let mut s = Server::default();
    let mut owner = Device::new(&mut s, 1);
    let mut bob = Device::new(&mut s, 2);
    owner.start_space(&mut s, HOME, &[2], OPEN);
    owner.put(&mut s, 10, b"hello", &[HOME]);
    bob.sync(&s);
    assert_eq!(bob.sees(10), Some(&b"hello"[..]));
    (s, owner, bob)
}

/// The same with a third account (3) in the space.
fn trio(settings: SpaceSettings) -> (Server, Device, Device, Device) {
    let mut s = Server::default();
    let mut owner = Device::new(&mut s, 1);
    let mut bob = Device::new(&mut s, 2);
    let mut carol = Device::new(&mut s, 3);
    owner.start_space(&mut s, HOME, &[2, 3], settings);
    owner.put(&mut s, 10, b"hello", &[HOME]);
    bob.sync(&s);
    carol.sync(&s);
    (s, owner, bob, carol)
}
