//! Signed sharing (encryption format 3) in the app: the requests and the saved rows around
//! [`vault`](super::vault), which makes every decision.
//!
//! There is one [`SignedSync`] while the server has v3 on. Without one, everything takes
//! the path it took before. Until the account has moved (see `account_move`), so does an
//! item in a group whose owner's app has not started a v3 list yet.
//!
//! An item is stored first and the vault's changes right after it, before the
//! pull cursor moves or the outbox row goes. A crash in between only makes the
//! same row or push come again.

use std::collections::{BTreeMap, HashMap, HashSet};

use reqwest::Method;
use serde::{Deserialize, Serialize};

use super::client::{ApiError, PulledEntry, RemovedEntry, GroupOut};
use super::signed_objects::{
    ApprovalPolicy, CommentId, EntryType, Error, ItemId, ItemKind, ItemRef, GroupId, GroupSettings,
    UserId,
};
use super::vault::{
    wire::{self, from_uuid, to_uuid, AccountKeysOut, AdmitIn, PushEntry, SettingsOut},
    ChainReport, DeleteDraft, Draft, FilePart, KeyStatus, ListPlan, Outcome as Row, PersonStatus,
    SavedState, SealedFile, Sighting, GroupFacts, Vault, VaultError,
};
use super::*;

/// The largest image file that travels inside its item, in bytes. A larger one
/// is uploaded.
pub(super) const INLINE_IMAGE_BYTES: usize = 64 * 1024;

/// How long the copy of the database made before the move stays.
const BACKUP_KEPT: Duration = Duration::from_secs(14 * 24 * 60 * 60);

const LOOK_AGAIN: Duration = Duration::from_secs(60 * 60);

/// The app's own row in the vault's table.
const APP_ROW: &str = "app";

const OTHER_IDENTITY: &str =
    "The server has a different security identity for this account, so syncing stopped. Your items are still on this device.";
const OLDER_DATA: &str =
    "The server sent older security data than this device has already seen, so syncing stopped. Your items are still on this device.";
const BAD_STATE: &str =
    "This device cannot read its saved sync data, so syncing stopped. Update the app, or sign out and in again. Your items are still on this device.";

#[derive(Default, Serialize, Deserialize)]
struct AppRow {
    /// Rows and removals that cannot be judged yet, as they came.
    entries: Vec<PulledEntry>,
    removals: Vec<RemovedEntry>,
    /// Group settings the user chose here that are in no published list yet.
    settings: BTreeMap<String, Chosen>,
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(super) struct Chosen {
    pub members_can_approve: bool,
    pub share_history: bool,
}

pub(super) struct SignedSync {
    vault: Mutex<Vault>,
    app: Mutex<AppRow>,
    db: Arc<Db>,
    http: Arc<SyncHttpClient>,
    /// Held from asking the server for pins, settings or member lists until the
    /// answer is taken in. An older answer that arrived after a newer one would
    /// look like the server going back, which stops syncing.
    turn: tokio::sync::Mutex<()>,
    /// When the members were last looked up again. See [`Self::look_again`].
    looked: Mutex<Option<Instant>>,
}

pub(super) enum Started {
    /// This account syncs the way it did before v3.
    Off,
    /// `fresh` when this device had nothing saved, so it has to read the account
    /// from the start.
    On { signed: Arc<SignedSync>, fresh: bool },
    Stopped(&'static str),
}

/// An outbox row's sealed push, kept until the server answers.
#[derive(Serialize, Deserialize)]
struct SealedRow {
    entry: PushEntry,
    trace: uuid::Uuid,
    /// The change it was sealed for. A later one is sealed after the answer.
    touched_at: u64,
    /// What to record once it is accepted. Absent for a deletion.
    went: Option<Went>,
    /// The `server_ts` of the version it was made from.
    #[serde(default)]
    base_ts: Option<u64>,
}

/// What an image item holds: the picture itself, or only its type when the
/// picture was uploaded.
#[derive(Serialize, Deserialize)]
struct ImageContent {
    mime: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    data: Option<String>,
}

fn stop_message(e: &VaultError) -> Option<&'static str> {
    match e {
        VaultError::Crypto(Error::OwnIdentity) => Some(OTHER_IDENTITY),
        VaultError::Crypto(Error::Downgrade | Error::Rollback) => Some(OLDER_DATA),
        VaultError::BadState | VaultError::NewerState => Some(BAD_STATE),
        _ => None,
    }
}

/// Whether the server refused with this 409.
fn refused(e: &ApiError, code: &str) -> bool {
    e.status == Some(409) && e.message.ends_with(code)
}

fn group_id(id: &str) -> Option<GroupId> {
    from_uuid(id).map(GroupId)
}

fn user_id(id: &str) -> Option<UserId> {
    from_uuid(id).map(UserId)
}

fn item_ref(client_id: &str, entry_type: &str) -> Option<ItemRef> {
    let entry_type = if entry_type == "note" { EntryType::Note } else { EntryType::Clipboard };
    Some(ItemRef { id: ItemId(from_uuid(client_id)?), entry_type })
}

/// The item behind an entry key.
fn item_of(key: &str) -> Option<ItemRef> {
    let (entry_type, id) = key.split_once(':')?;
    item_ref(id, entry_type)
}

fn load(db: &Db) -> Option<(SavedState, AppRow)> {
    let mut rows: BTreeMap<String, String> = db.read("read vault", |c| {
        let mut st = c.prepare("SELECT key, value FROM sync_vault")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect()
    })?;
    let app = rows.remove(APP_ROW).and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default();
    Some((SavedState(rows), app))
}

/// Forget everything: the account changed or signed out.
pub(super) fn reset(db: &Db) {
    db.write("reset vault", |tx| tx.execute("DELETE FROM sync_vault", []).map(|_| ()));
}

impl SignedSync {
    /// Look whether the server and this account are on v3, and open the vault.
    pub(super) async fn start(
        db: &Arc<Db>,
        http: &Arc<SyncHttpClient>,
        umk: &[u8; 32],
        user: &str,
    ) -> Result<Started, ApiError> {
        let failed = |message: &str| ApiError { status: None, message: message.into() };
        let (mut saved, app) = load(db).ok_or_else(|| failed("the saved sync data could not be read"))?;
        // Something is saved once v3 has started, and there is no way back.
        let known = !saved.0.is_empty();
        let info = match http.account().await {
            Ok(info) => info,
            Err(e) if known => return Err(e),
            Err(_) => return Ok(Started::Off),
        };
        if !info.is_some_and(|i| i.settings.get("v3_enabled") == Some(&true.into())) {
            return Ok(if known { Started::Stopped(OLDER_DATA) } else { Started::Off });
        }
        let server: AccountKeysOut = http.get_route("/api/v1/account/keys").await?;
        let user = user_id(user).ok_or_else(|| failed("the account id is not a UUID"))?;
        let mut opened = Vault::open(umk, user, &saved);
        if matches!(opened, Err(VaultError::OtherAccount)) {
            // The account was reset, so what was saved is about keys that are gone.
            reset(db);
            saved = SavedState::default();
            opened = Vault::open(umk, user, &saved);
        }
        let checked = opened.and_then(|mut vault| {
            let status = vault.check_account(&server)?;
            Ok((vault, status))
        });
        let (vault, status) = match checked {
            Ok(ok) => ok,
            Err(e) => {
                log::warn!(target: "sync", "v3 did not start: {e}");
                return Ok(Started::Stopped(stop_message(&e).unwrap_or(BAD_STATE)));
            }
        };
        if !status.moved && !known {
            // Before anything here is written in the new format.
            if let Err(e) = db.back_up() {
                log::warn!(target: "sync", "v3 did not start, no backup: {e}");
                return Ok(Started::Off);
            }
        }
        if status.moved {
            db.drop_backup(BACKUP_KEPT);
        }
        http.reads_signed.store(true, std::sync::atomic::Ordering::Relaxed);
        let signed = Self {
            vault: Mutex::new(vault),
            app: Mutex::new(app),
            db: Arc::clone(db),
            http: Arc::clone(http),
            turn: tokio::sync::Mutex::new(()),
            looked: Mutex::new(None),
        };
        if status.publish_bundle {
            let bundle = signed.vault.lock().bundle();
            http.send_route(Method::PUT, "/api/v1/account/keys/bundle", &bundle).await?;
        }
        signed.save();
        if let Err(e) = signed.sync_pins(status.read_pins).await {
            log::warn!(target: "sync", "pins: {e}");
        }
        Ok(Started::On { signed: Arc::new(signed), fresh: saved.0.is_empty() })
    }

    /// Write down what the vault and the app have to remember.
    pub(super) fn save(&self) {
        let changes = match self.vault.lock().take_changes() {
            Ok(changes) => changes,
            Err(e) => return log::error!(target: "sync", "vault not saved: {e}"),
        };
        let app = serde_json::to_string(&*self.app.lock()).unwrap_or_default();
        self.db.write("save vault", |tx| {
            let mut put = tx.prepare(
                "INSERT INTO sync_vault (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            )?;
            for change in &changes {
                match &change.value {
                    Some(value) => put.execute([&change.key, value])?,
                    None => tx.execute("DELETE FROM sync_vault WHERE key = ?1", [&change.key])?,
                };
            }
            put.execute([APP_ROW, app.as_str()]).map(|_| ())
        });
    }

    /// An error as text. One that says the server cannot be trusted any more
    /// stops syncing as well.
    fn check<T>(&self, result: Result<T, VaultError>) -> Result<T, String> {
        result.map_err(|e| match stop_message(&e) {
            Some(message) => {
                self.http.stop(message);
                message.to_string()
            }
            None => e.to_string(),
        })
    }

    // ── Moving the account ────────────────────────────────────────

    /// When each item was shared into each group, by entry key and group id.
    pub(super) fn share_times(&self) -> HashMap<String, HashMap<String, u64>> {
        let mut times: HashMap<String, HashMap<String, u64>> = HashMap::new();
        for ((item, group), at) in self.vault.lock().share_times() {
            let key = format!("{}:{}", wire::entry_type_text(item.entry_type), to_uuid(&item.id.0));
            times.entry(key).or_default().insert(to_uuid(&group.0), at);
        }
        times
    }

    pub(super) fn has_moved(&self) -> bool {
        self.vault.lock().has_moved()
    }

    /// Whether this group still works the old way: its owner's app has not
    /// started a list, and this account may still write the old format.
    pub(super) fn group_is_old(&self, group: &str) -> bool {
        let vault = self.vault.lock();
        !vault.has_moved() && group_id(group).is_some_and(|id| !vault.has_list(id))
    }

    /// Whether a push of `key` has to go out in the old format.
    pub(super) fn goes_old(&self, ctx: &PushCtx, key: &str) -> bool {
        let groups = ctx.id_map.lock().share_states(key);
        let joined = ctx.joined.lock().clone();
        let left = |group: &String| joined.as_ref().is_some_and(|j| !j.contains(group));
        ctx.outbox.lock().sealed(key).is_none()
            && !item_of(key).is_some_and(|item| self.vault.lock().item_moved(item))
            && groups.keys().any(|s| !left(s) && self.group_is_old(s))
    }

    /// Give every group this account owns its first list, with the members it
    /// has. Returns whether there is one to publish.
    pub(super) fn start_lists(&self, groups: &[GroupOut]) -> bool {
        let me = to_uuid(&self.vault.lock().user().0);
        let mut any = false;
        for s in groups.iter().filter(|s| s.owner_id == me && s.list_revision == 0) {
            let Some(id) = group_id(&s.id).filter(|id| !self.vault.lock().has_list(*id)) else { continue };
            for user in s.members.iter().filter_map(|m| user_id(&m.user_id)) {
                self.vault.lock().allow_member(id, user);
            }
            self.first_settings(&s.id, s.members_can_approve, s.share_history);
            any = true;
        }
        any
    }

    /// Seal an old row again, with what was in it.
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn reseal(
        &self,
        e: &PulledEntry,
        mut content: String,
        mut metadata: serde_json::Value,
        file: Option<Vec<u8>>,
        groups: &[String],
        limit: u64,
        budget: &BlobBudget,
    ) -> Result<PushEntry, String> {
        let item = item_ref(&e.client_id, &e.entry_type).ok_or("bad id")?;
        let kind = item_kind(e.kind.as_deref().unwrap_or_default());
        if let Some(fields) = metadata.as_object_mut() {
            fields.remove("pinned");
        }
        let mut mime = "application/zip".to_string();
        let mut file = file;
        if kind == ItemKind::Image {
            let image: ImageContent = serde_json::from_str(&content).map_err(|e| e.to_string())?;
            mime = image.mime.clone();
            if let Some(bytes) = file.take_if(|b| b.len() <= INLINE_IMAGE_BYTES) {
                let image = ImageContent { data: Some(B64.encode(bytes)), ..image };
                content = serde_json::to_string(&image).map_err(|e| e.to_string())?;
            }
        }
        let metadata = metadata.to_string();
        let groups: Vec<GroupId> = groups.iter().filter_map(|s| group_id(s)).collect();
        let seal = |file: FilePart| {
            let draft = Draft {
                item,
                kind,
                created_at_ms: e.created_at,
                updated_at_ms: e.updated_at,
                pinned: e.pinned,
                content: content.as_bytes(),
                metadata: metadata.as_bytes(),
                file,
                groups: &groups,
                only_pin_or_groups: false,
            };
            self.vault.lock().seal(&draft, now_ms()).map_err(|e| e.to_string())
        };
        let sealed = match file {
            None => seal(FilePart::None)?,
            Some(bytes) => {
                let file = self.vault.lock().seal_file(item, &bytes).map_err(|e| e.to_string())?;
                let up = upload_ciphertext(&self.http, file.bytes().to_vec(), &mime, limit, budget).await;
                let (blob_key, _) = up.map_err(|e| match e {
                    BlobFail::Retry => "the upload failed".to_string(),
                    BlobFail::Refused(why) => why.code().to_string(),
                })?;
                seal(FilePart::New { file: &file, blob_key: &blob_key })?
            }
        };
        match sealed.waiting.is_empty() {
            true => Ok(sealed.entry),
            false => Err("a group key changed just now".into()),
        }
    }

    pub(super) fn reseal_deletion(&self, e: &PulledEntry) -> Result<PushEntry, String> {
        let groups: Vec<GroupId> = e.group_ids.iter().filter_map(|s| group_id(s)).collect();
        let draft = DeleteDraft {
            item: item_ref(&e.client_id, &e.entry_type).ok_or("bad id")?,
            deleted_at_ms: e.deleted_at.unwrap_or(e.updated_at),
            kind: item_kind(e.kind.as_deref().unwrap_or_default()),
            created_at_ms: e.created_at,
            groups: &groups,
        };
        self.vault.lock().seal_delete(&draft).map_err(|e| e.to_string())
    }

    /// The server accepted this entry.
    pub(super) fn record_pushed(&self, key: &str, entry: &PushEntry) {
        if let Err(e) = self.vault.lock().pushed(entry) {
            log::error!(target: "sync", "{key} was sent, but not recorded: {e}");
        }
        self.save();
    }

    /// Every item has moved. The server keeps the first marker it gets, so what
    /// counts is the one read back.
    pub(super) async fn store_marker(&self) -> Result<(), String> {
        let marker = self.vault.lock().marker(now_ms());
        let marker = self.check(marker)?;
        self.http.send_route(Method::PUT, "/api/v1/account/keys/marker", &marker).await?;
        let _turn = self.turn.lock().await;
        let server: AccountKeysOut = self.http.get_route("/api/v1/account/keys").await?;
        let status = self.vault.lock().check_account(&server);
        self.check(status)?;
        self.save();
        self.has_moved().then_some(()).ok_or_else(|| "the marker was not kept".into())
    }

    // ── Account ───────────────────────────────────────────────────

    /// Send the pins this device added, after taking in the server's when `read`.
    pub(super) async fn sync_pins(&self, mut read: bool) -> Result<(), String> {
        const PATH: &str = "/api/v1/account/keys/pins";
        let _turn = self.turn.lock().await;
        for _ in 0..3 {
            if std::mem::take(&mut read) {
                let server = self.http.get_route(PATH).await?;
                let merged = self.vault.lock().pins_from_server(&server);
                self.check(merged)?;
                self.save();
            }
            let upload = self.vault.lock().pins_to_send();
            let Some(upload) = self.check(upload)? else { return Ok(()) };
            match self.http.send_route(Method::PUT, PATH, &upload.body).await {
                Ok(()) => {
                    self.vault.lock().pins_sent(&upload);
                    self.save();
                }
                Err(e) if refused(&e, "pins_changed") => read = true,
                Err(e) => return Err(e.message),
            }
        }
        Ok(())
    }

    /// The settings stored for this account, or `None` before the first ones.
    pub(super) async fn pull_settings(&self) -> Result<Option<String>, String> {
        let _turn = self.turn.lock().await;
        let server: SettingsOut = self.http.get_route("/api/v1/account/keys/settings").await?;
        self.take_settings(&server)
    }

    fn take_settings(&self, server: &SettingsOut) -> Result<Option<String>, String> {
        let opened = self.vault.lock().open_settings(server);
        let opened = self.check(opened)?;
        self.save();
        opened.map(|s| String::from_utf8(s.to_vec()).map_err(|_| "settings are not text".into())).transpose()
    }

    /// False when another device stored newer ones, which have to be merged first.
    pub(super) async fn push_settings(&self, settings: &str) -> Result<bool, String> {
        let _turn = self.turn.lock().await;
        let sealed = self.vault.lock().seal_settings(settings.as_bytes());
        let body = self.check(sealed)?;
        match self.http.send_route(Method::PUT, "/api/v1/account/keys/settings", &body).await {
            Ok(()) => {
                self.take_settings(&SettingsOut { settings: Some(body.settings), revision: 0 })?;
                Ok(true)
            }
            Err(e) if refused(&e, "settings_changed") => Ok(false),
            Err(e) => Err(e.message),
        }
    }

    // ── People ────────────────────────────────────────────────────

    /// Ask for these people's identities.
    async fn look_up(&self, users: &[UserId]) -> Result<(), String> {
        let mut met = false;
        for asked in users.chunks(256) {
            let found = self.http.lookup_identities(&Vault::lookup_request(asked)).await?;
            let seen = self.vault.lock().learn(asked, &found, now_ms());
            for sighting in self.check(seen)? {
                match sighting {
                    Sighting::First(_) => met = true,
                    Sighting::NotMine => return self.check(Err(Error::OwnIdentity.into())),
                    Sighting::Changed(u) => {
                        log::warn!(target: "sync", "{} has another identity than before", to_uuid(&u.0));
                    }
                    Sighting::Invalid(u, e) => {
                        log::warn!(target: "sync", "no usable identity for {}: {e}", to_uuid(&u.0));
                    }
                }
            }
        }
        self.save();
        if met {
            if let Err(e) = self.sync_pins(false).await {
                log::warn!(target: "sync", "pins: {e}");
            }
        }
        Ok(())
    }

    /// Look up whoever signed these and is not known yet.
    pub(super) async fn meet_signers(&self, entries: &[PulledEntry], removals: &[RemovedEntry]) {
        let people = self.vault.lock().people_in(&wire::PullResponse {
            entries: entries.iter().map(Into::into).collect(),
            removals: removals.to_vec(),
            next_cursor: None,
            removals_incomplete: false,
        });
        if let Err(e) = self.look_up(&people).await {
            log::warn!(target: "sync", "identity lookup: {e}");
        }
    }

    /// Ask for the identities of people already known, once after the start and
    /// then once an hour. That is how a changed one shows.
    async fn look_again(&self, groups: &[GroupOut]) {
        if self.looked.lock().is_some_and(|t| t.elapsed() < LOOK_AGAIN) {
            return;
        }
        let me = self.vault.lock().user();
        let mut people: Vec<UserId> =
            groups.iter().flat_map(|s| &s.members).filter_map(|m| user_id(&m.user_id)).filter(|u| *u != me).collect();
        people.sort_unstable();
        people.dedup();
        match self.look_up(&people).await {
            Ok(()) => *self.looked.lock() = Some(Instant::now()),
            Err(e) => log::warn!(target: "sync", "identity lookup: {e}"),
        }
    }

    pub(super) fn security(&self, user: &str) -> Option<PersonSecurity> {
        let vault = self.vault.lock();
        let user = user_id(user).filter(|u| *u != vault.user())?;
        let person = vault.person(user);
        let state = match person.status {
            PersonStatus::Unknown | PersonStatus::NoIdentity => Security::None,
            PersonStatus::Trusted { verified: false } => Security::Unverified,
            PersonStatus::Trusted { verified: true } => Security::Verified,
            PersonStatus::Changed => Security::Changed,
            PersonStatus::Disputed => Security::Disputed,
        };
        let code = if state == Security::Changed { person.offered_comparison } else { person.comparison };
        Some(PersonSecurity { state, code, checked_at: person.verified_at_ms })
    }

    /// The user compared `code`, as it was on screen, and it matched.
    pub(super) async fn confirm_person(&self, user: &str, code: &str) -> Result<(), String> {
        let id = user_id(user).ok_or("bad user id")?;
        {
            let mut vault = self.vault.lock();
            let person = vault.person(id);
            let changed = person.status == PersonStatus::Changed;
            let shown = if changed { &person.offered_comparison } else { &person.comparison };
            if shown.as_deref() != Some(code) {
                return Err("The code changed while it was open. Compare it again.".into());
            }
            if let (true, Some(was), Some(now)) = (changed, person.pinned, person.offered) {
                vault.accept_change(id, was, now, now_ms()).map_err(|e| e.to_string())?;
            }
            vault.mark_verified(id, now_ms()).map_err(|e| e.to_string())?;
        }
        self.save();
        self.sync_pins(false).await
    }

    // ── Groups ────────────────────────────────────────────────────

    pub(super) fn group_ready(&self, group: &str) -> bool {
        group_id(group).is_some_and(|id| self.vault.lock().group_ready(id).is_ok())
    }

    /// The settings the owner signed.
    pub(super) fn group_settings(&self, group: &str) -> Option<Chosen> {
        let s = self.vault.lock().group_settings(group_id(group)?)?;
        Some(Chosen {
            members_can_approve: s.approval == ApprovalPolicy::AnyMember,
            share_history: s.share_history,
        })
    }

    /// The user's choice for a group they own. Goes into its next list.
    pub(super) fn choose_settings(&self, group: &str, change: impl FnOnce(&mut Chosen)) {
        // A group that has not moved to v3 has no list to put it in.
        let chosen = self.app.lock().settings.get(group).copied();
        if let Some(mut chosen) = chosen.or_else(|| self.group_settings(group)) {
            change(&mut chosen);
            self.first_settings(group, chosen.members_can_approve, chosen.share_history);
        }
    }

    /// The settings for a group just created, which its first list needs.
    pub(super) fn first_settings(&self, group: &str, members_can_approve: bool, share_history: bool) {
        let chosen = Chosen { members_can_approve, share_history };
        self.app.lock().settings.insert(group.to_string(), chosen);
        self.save();
    }

    /// Bring every group up to date. Returns those whose key arrived. The caller
    /// runs one of these at a time: two would publish against each other.
    pub(super) async fn sync_groups(&self, groups: &[GroupOut]) -> HashSet<String> {
        let mut arrived = HashSet::new();
        self.look_again(groups).await;
        for s in groups {
            let before = self.group_ready(&s.id);
            if let Err(e) = self.sync_group(s).await {
                log::warn!(target: "sync", "group {}: {e}", s.id);
            }
            if !before && self.group_ready(&s.id) {
                arrived.insert(s.id.clone());
            }
        }
        arrived
    }

    async fn sync_group(&self, s: &GroupOut) -> Result<(), String> {
        let id = group_id(&s.id).ok_or("bad id")?;
        let owner = user_id(&s.owner_id).ok_or("bad owner id")?;
        let mut report = self.read_chain(id, owner).await?;
        let mine = owner == self.vault.lock().user();
        if mine && self.publish_list(s, id, &report).await? {
            report = self.read_chain(id, owner).await?;
        }
        if report.waiting.is_empty() || report.key == KeyStatus::NoList {
            return Ok(());
        }
        let fill = self.vault.lock().fill_gaps(id, &report.waiting);
        let mut fill = self.check(fill)?;
        if !fill.look_up.is_empty() {
            self.look_up(&fill.look_up).await?;
            let again = self.vault.lock().fill_gaps(id, &report.waiting);
            fill = self.check(again)?;
        }
        if let Some(wraps) = fill.body {
            self.http.send_route(Method::POST, &format!("/api/v1/groups/{}/wraps", s.id), &wraps).await?;
        }
        Ok(())
    }

    /// Read and check a group's member lists up to the newest.
    async fn read_chain(&self, id: GroupId, owner: UserId) -> Result<ChainReport, String> {
        let mut asked = Vec::new();
        loop {
            let turn = self.turn.lock().await;
            let after = self.vault.lock().chain_position(id);
            let path = format!("/api/v1/groups/{}/chain?after_revision={after}", to_uuid(&id.0));
            let chain = self.http.get_route(&path).await?;
            let report = self.vault.lock().apply_chain(id, owner, &chain);
            let report = self.check(report)?;
            self.save();
            drop(turn); // looking people up below takes a turn of its own
            if let KeyStatus::Rejected(e) = report.key {
                log::warn!(target: "sync", "group {}: its keys were refused: {e}", to_uuid(&id.0));
            }
            let unknown: Vec<UserId> = report.look_up.iter().copied().filter(|u| !asked.contains(u)).collect();
            if !unknown.is_empty() {
                self.look_up(&unknown).await?;
                asked.extend(unknown);
            } else if report.read_more.is_none() {
                return Ok(report);
            }
        }
    }

    /// Publish a group's next member list if it needs one. Returns whether one
    /// was published.
    async fn publish_list(&self, s: &GroupOut, id: GroupId, report: &ChainReport) -> Result<bool, String> {
        let chosen = self.app.lock().settings.get(&s.id).copied();
        if report.key == KeyStatus::NoList && chosen.is_none() {
            return Ok(false); // not moved to v3
        }
        let members_of = |s: &GroupOut| s.members.iter().filter_map(|m| user_id(&m.user_id)).collect();
        let mut facts = GroupFacts {
            members: members_of(s),
            settings: chosen.map(|c| GroupSettings {
                approval: if c.members_can_approve { ApprovalPolicy::AnyMember } else { ApprovalPolicy::OwnerOnly },
                share_history: c.share_history,
            }),
            rekey_requested_at: s.rekey_requested_at,
            force_new_key: false,
        };
        for _ in 0..5 {
            // Somebody may have joined after the members were read and before the
            // chain was. They would pass for somebody who left.
            if self.vault.lock().group_members(id).iter().any(|u| !facts.members.contains(u)) {
                let s: GroupOut = self.http.get_route(&format!("/api/v1/groups/{}", s.id)).await?;
                facts.members = members_of(&s);
                facts.rekey_requested_at = s.rekey_requested_at;
            }
            let plan = self.vault.lock().plan_list(id, &facts);
            self.save();
            let published = match self.check(plan)? {
                ListPlan::LookUp(people) => {
                    self.look_up(&people).await?;
                    continue;
                }
                ListPlan::UpToDate { .. } => false,
                ListPlan::Publish(p) => {
                    let turn = self.turn.lock().await;
                    match self.http.send_route(Method::POST, &format!("/api/v1/groups/{}/chain", s.id), &p.body).await {
                        Ok(()) => {}
                        Err(e) if refused(&e, "list_changed") => {
                            drop(turn);
                            let me = self.vault.lock().user();
                            self.read_chain(id, me).await?;
                            continue;
                        }
                        // `members_changed` too: the next pass has the new members.
                        Err(e) => return Err(e.message),
                    }
                    let done = self.vault.lock().list_published(*p);
                    self.check(done)?;
                    true
                }
            };
            // Unless they chose again meanwhile.
            self.app.lock().settings.retain(|group, now| *group != s.id || Some(*now) != chosen);
            self.save();
            return Ok(published);
        }
        Err("the member list kept changing".into())
    }

    /// The owner removed this person.
    pub(super) fn disallow(&self, group: &str, user: &str) {
        if let (Some(group), Some(user)) = (group_id(group), user_id(user)) {
            self.vault.lock().disallow_member(group, user);
            self.save();
        }
    }

    /// Let somebody into a group: `send` gets the signed approval with the key,
    /// or `None` when there is none to give, and is called again with a new one
    /// when the group changed meanwhile.
    pub(super) async fn admit<F>(&self, group: &str, user: &str, send: impl Fn(Option<AdmitIn>) -> F) -> Result<(), ApiError>
    where
        F: std::future::Future<Output = Result<(), ApiError>>,
    {
        let (Some(id), Some(user)) = (group_id(group), user_id(user)) else {
            return send(None).await;
        };
        if let Err(e) = self.look_up(&[user]).await {
            log::warn!(target: "sync", "identity lookup: {e}");
        }
        let sent = send(self.approval(id, user)).await;
        let owner = self.vault.lock().group_owner(id);
        match (&sent, owner) {
            (Err(e), Some(owner)) if refused(e, "list_changed") => {
                if let Err(e) = self.read_chain(id, owner).await {
                    log::warn!(target: "sync", "group {group}: {e}");
                }
                send(self.approval(id, user)).await
            }
            _ => sent,
        }
    }

    fn approval(&self, group: GroupId, user: UserId) -> Option<AdmitIn> {
        let mut vault = self.vault.lock();
        let approval = vault.admit(group, user, now_ms());
        if approval.is_err() && vault.group_owner(group) == Some(vault.user()) {
            // They have no v3 identity yet. The owner's app lists them once they do.
            vault.allow_member(group, user);
        }
        drop(vault);
        self.save();
        approval.inspect_err(|e| log::warn!(target: "sync", "no approval for {}: {e}", to_uuid(&user.0))).ok()
    }

    // ── Receiving ─────────────────────────────────────────────────

    /// Check and open a pulled or live row. One that has to wait is kept. The
    /// caller saves once the item is stored.
    pub(super) fn open_row(&self, e: &PulledEntry) -> Row {
        let outcome = self.vault.lock().open_row(&e.into());
        let entries = &mut self.app.lock().entries;
        let id = |k: &PulledEntry| (k.client_id.clone(), k.entry_type.clone(), k.user_id.clone());
        entries.retain(|k| id(k) != id(e) || k.server_ts > e.server_ts);
        if matches!(outcome, Row::Waiting { .. }) && !entries.iter().any(|k| id(k) == id(e)) {
            entries.push(e.clone());
        }
        outcome
    }

    /// The same for a removal.
    pub(super) fn open_removal(&self, r: &RemovedEntry) -> Row {
        let outcome = self.vault.lock().open_removal(r);
        let removals = &mut self.app.lock().removals;
        removals.retain(|k| k != r);
        if matches!(outcome, Row::Waiting { .. }) {
            removals.push(r.clone());
        }
        outcome
    }

    /// What waits, to be offered again. What was only for groups this account has
    /// left is dropped.
    pub(super) fn waiting(&self, joined: &HashSet<String>) -> (Vec<PulledEntry>, Vec<RemovedEntry>) {
        let mut app = self.app.lock();
        app.entries.retain(|e| e.group_ids.is_empty() || e.group_ids.iter().any(|s| joined.contains(s)));
        app.removals.retain(|r| joined.contains(&r.group_id));
        (app.entries.clone(), app.removals.clone())
    }

    pub(super) fn waiting_count(&self) -> usize {
        let app = self.app.lock();
        app.entries.len() + app.removals.len()
    }

    /// There is no copy of this item here, so its row has to open again.
    pub(super) fn not_here(&self, key: &str) {
        if let Some(item) = item_of(key) {
            self.vault.lock().not_here(item);
        }
    }

    pub(super) fn pull_started(&self) -> super::vault::PullToken {
        self.vault.lock().pull_started()
    }

    pub(super) fn pull_finished(&self, token: super::vault::PullToken) {
        self.vault.lock().pull_finished(token);
        self.save();
    }

    pub(super) fn history_opened(&self, group: &str) {
        if let Some(id) = group_id(group) {
            self.vault.lock().history_opened(id);
            self.save();
        }
    }

    pub(super) fn open_file(&self, client_id: &str, author: &str, bytes: &[u8]) -> Result<Vec<u8>, String> {
        let (Some(item), Some(author)) = (item_ref(client_id, "clipboard"), user_id(author)) else {
            return Err("bad id".into());
        };
        let opened = self.vault.lock().open_file(item, author, bytes);
        opened.map(|b| b.to_vec()).map_err(|e| e.to_string())
    }

    // ── Removals and comments ─────────────────────────────────────

    /// Take an item out of a group with a signed removal. `None` when the vault
    /// does not know the item, which is then a v2 one.
    pub(super) async fn remove_from_group(
        &self,
        group: &str,
        author: &str,
        client_id: &str,
        entry_type: &str,
    ) -> Result<Option<Row>, String> {
        let ids = (group_id(group), user_id(author), item_ref(client_id, entry_type));
        let (Some(id), Some(author), Some(item)) = ids else { return Ok(None) };
        let removal = match self.vault.lock().remove_from_group(id, author, item, now_ms()) {
            Ok(removal) => removal,
            Err(VaultError::UnknownItem) => return Ok(None),
            Err(e) => return Err(e.to_string()),
        };
        let path = format!("/api/v1/groups/{group}/entries/{client_id}/remove?entry_type={entry_type}");
        self.http.send_route(Method::POST, &path, &removal).await?;
        let done = self.vault.lock().removal_sent(id, &removal);
        self.check(done).map(Some)
    }

    /// Post a comment. `author` wrote the item it is about.
    pub(super) async fn comment(
        &self,
        group: &str,
        author: &str,
        client_id: &str,
        entry_type: &str,
        body: &str,
    ) -> Result<CommentOut, String> {
        let ids = (group_id(group), user_id(author), item_ref(client_id, entry_type));
        let (Some(id), Some(author), Some(item)) = ids else { return Err("bad id".into()) };
        let comment = CommentId(uuid::Uuid::new_v4().into_bytes());
        let seal = || {
            let sealed = self.vault.lock().seal_comment(id, author, item, comment, now_ms(), body.as_bytes());
            self.check(sealed)
        };
        let mut sent = self.http.add_group_comment(group, &seal()?).await;
        if sent.as_ref().is_err_and(|e| refused(e, "stale_group_key")) {
            let owner = self.vault.lock().group_owner(id).ok_or("unknown group")?;
            self.read_chain(id, owner).await?;
            sent = self.http.add_group_comment(group, &seal()?).await;
        }
        Ok(sent?)
    }

    /// Open a comment, once its author is known. `None` for one that does not
    /// hold up.
    pub(super) async fn open_comment(&self, c: &CommentOut) -> Option<String> {
        let author = user_id(&c.author_id)?;
        let unknown = self.vault.lock().person_status(author) == PersonStatus::Unknown;
        if unknown {
            let _ = self.look_up(&[author]).await;
        }
        let opened = self.vault.lock().open_comment(&wire::CommentOut {
            id: c.id.clone(),
            group_id: c.group_id.clone(),
            client_id: c.client_id.clone(),
            entry_type: c.entry_type.clone(),
            author_id: c.author_id.clone(),
            encrypted_body: c.encrypted_body.clone(),
            format: c.format.unwrap_or(2),
            created_at: c.created_at.unsigned_abs(),
        });
        match opened {
            Ok(comment) => String::from_utf8(comment.body.to_vec()).ok(),
            Err(why) => {
                log::warn!(target: "sync", "comment {} not shown: {}", c.id, why.code());
                None
            }
        }
    }

    // ── Sending ───────────────────────────────────────────────────

    /// Send the outbox row `ticket` was taken from. A push that was sealed before
    /// goes first, as it is, and then `ticket` becomes the one it was sealed for.
    pub(super) async fn push(&self, ctx: &PushCtx, key: &str, ticket: &mut Ticket) -> (Sent, Option<Went>) {
        let Some(http) = ctx.http.as_ref().filter(|h| h.is_authenticated()) else {
            return (Sent::Later, None);
        };
        let due = *ticket;
        loop {
            *ticket = due;
            let kept = ctx.outbox.lock().sealed(key).and_then(|s| serde_json::from_str::<SealedRow>(s).ok());
            let again = kept.is_some();
            let row = match kept {
                Some(row) => row,
                None => {
                    let sealed = match ticket.action {
                        Action::Upsert => self.seal(ctx, http, key, *ticket).await,
                        Action::Delete => self.seal_delete(ctx, key, *ticket),
                    };
                    match sealed {
                        Ok(row) => {
                            ctx.outbox.lock().set_sealed(key, serde_json::to_string(&row).ok());
                            row
                        }
                        Err(sent) => return (sent, None),
                    }
                }
            };
            if row.touched_at != due.touched_at {
                ticket.rev = u64::MAX; // no version has it, so the answer clears nothing
            }
            ticket.action = if row.went.is_some() { Action::Upsert } else { Action::Delete };
            (ticket.touched_at, ticket.trace) = (row.touched_at, row.trace);

            let mut req: super::client::PushEntryRequest = row.entry.clone().into();
            req.base_ts = row.base_ts;
            let sent = push_one(ctx, http, key, *ticket, req).await;
            match &sent {
                // Not answered. The same push goes out again next time.
                Sent::Later => return (sent, None),
                Sent::Accepted { .. } => self.record_pushed(key, &row.entry),
                // The upload it names is unused now. The server keeps it if not.
                _ => release_blob(ctx, &row.entry),
            }
            ctx.outbox.lock().set_sealed(key, None);
            // An upload left unused for long is cleared from the server.
            if again && matches!(sent, Sent::Refused(Refusal::InvalidBlob)) {
                continue;
            }
            return (sent, row.went);
        }
    }

    /// A pulled row can be this device's own push before its answer is here, or
    /// when the answer was lost. Then the row is the answer. Taken for another
    /// device's change, it would be merged with the note it came from.
    fn take_as_answer(&self, sync: &SyncClient, key: &str, e: &PulledEntry) {
        let read = || {
            let outbox = sync.outbox.lock();
            let row: SealedRow = serde_json::from_str(outbox.sealed(key)?).ok()?;
            (row.entry.record.is_some() && row.entry.record == e.record).then_some((row, outbox.ticket(key)?))
        };
        let Some((row, ticket)) = read() else { return };
        let Some(mut went) = row.went else { return }; // a deletion merges with nothing
        self.record_pushed(key, &row.entry);
        went.base.ts = e.server_ts;
        // A later change stays due, as in [`Self::push`].
        let rev = if row.touched_at == ticket.touched_at { ticket.rev } else { u64::MAX };
        if settle_upsert(&sync.id_map, &sync.outbox, key, rev, &e.server_id, Some(went)) {
            emit_synced(&sync.app, key, &e.server_id);
        }
        if read().is_some() {
            sync.outbox.lock().set_sealed(key, None);
        }
    }

    /// Where a push of `key` goes right now. See [`plan_shares`].
    pub(super) fn plan(&self, ctx: &PushCtx, key: &str) -> Option<SharePlan<()>> {
        let states = ctx.id_map.lock().share_states(key);
        let joined = ctx.joined.lock().clone();
        plan_shares(
            &states,
            |group| self.group_ready(group).then_some(()),
            |group| joined.as_ref().is_some_and(|j| !j.contains(group)),
        )
    }

    async fn seal(&self, ctx: &PushCtx, http: &SyncHttpClient, key: &str, ticket: Ticket) -> Result<SealedRow, Sent> {
        if ctx.id_map.lock().is_remote(key) {
            return Err(Sent::Gone); // not ours to publish; see `queue_push`
        }
        let plan = self.plan(ctx, key).ok_or(Sent::Held)?;
        let item = item_of(key).ok_or(Sent::Gone)?;
        let limits = *ctx.limits.lock();
        let Outgoing { req, view, content, mut metadata } = read_item(ctx, key, ticket, &limits)?;
        // It is signed beside the metadata, so a pin alone leaves this unchanged.
        if let Some(fields) = metadata.as_object_mut() {
            fields.remove("pinned");
        }
        let base = ctx.id_map.lock().base_of(key).cloned();
        let base_ts = base.as_ref().map(|b| b.ts);
        let same_but_pin = base.is_some_and(|b| b.same_but_pin(&ctx.umk, &req.client_id, &view));

        let to: Vec<String> = plan.to.into_iter().map(|(s, ())| s).collect();
        let groups: Vec<GroupId> = to.iter().filter_map(|s| group_id(s)).collect();
        let (inline, file) = match content {
            ItemContent::Inline(text) => (text, None),
            ItemContent::Files(paths) => (serde_json::json!({ "archive": "zip" }).to_string(), Some(FileSource::Paths(paths))),
            ItemContent::Image(content) => {
                let (bytes, mime) = read_image_bytes(&content).map_err(|_| Sent::Refused(Refusal::Unreadable))?;
                let small = bytes.len() <= INLINE_IMAGE_BYTES;
                let data = small.then(|| B64.encode(&bytes));
                let text = serde_json::to_string(&ImageContent { mime: mime.clone(), data });
                (text.unwrap_or_default(), (!small).then_some(FileSource::Image(bytes, mime)))
            }
        };
        let metadata = metadata.to_string();
        let seal = |file: FilePart| {
            let draft = Draft {
                item,
                kind: item_kind(&req.kind),
                created_at_ms: req.created_at,
                updated_at_ms: req.updated_at,
                pinned: req.pinned,
                content: inline.as_bytes(),
                metadata: metadata.as_bytes(),
                file,
                groups: &groups,
                only_pin_or_groups: same_but_pin,
            };
            self.vault.lock().seal(&draft, now_ms())
        };
        let refuse = |e: VaultError| match e {
            VaultError::GroupNotReady(_) => Sent::Held,
            VaultError::NotYourItem => Sent::Gone,
            e => {
                log::warn!(target: "sync", "{key} not sealed: {e}");
                Sent::Refused(Refusal::Rejected)
            }
        };
        let sealed = match file {
            None => seal(FilePart::None).map_err(refuse)?,
            Some(source) => match seal(FilePart::Keep) {
                Err(VaultError::NeedsFile) => {
                    let (bytes, mime) = source.read()?;
                    let file: SealedFile = self.vault.lock().seal_file(item, &bytes).map_err(refuse)?;
                    let up = upload_ciphertext(http, file.bytes().to_vec(), &mime, limits.blob_bytes, &ctx.budget).await;
                    let (blob_key, _) = up.map_err(|e| match e {
                        BlobFail::Retry => Sent::Later,
                        BlobFail::Refused(why) => Sent::Refused(why),
                    })?;
                    seal(FilePart::New { file: &file, blob_key: &blob_key }).map_err(refuse)?
                }
                sealed => sealed.map_err(refuse)?,
            },
        };
        if !sealed.waiting.is_empty() {
            return Err(Sent::Held); // its key changed just now
        }
        let mut entry = sealed.entry;
        entry.trace_id = Some(ticket.trace.to_string());
        let base = Base::of(&ctx.umk, &req.client_id, 0, to, &view);
        let went = Some(Went { left: plan.left, base });
        Ok(SealedRow { entry, trace: ticket.trace, touched_at: ticket.touched_at, went, base_ts })
    }

    fn seal_delete(&self, ctx: &PushCtx, key: &str, ticket: Ticket) -> Result<SealedRow, Sent> {
        let item = item_of(key).ok_or(Sent::Gone)?;
        let groups: Vec<GroupId> = tombstone_groups(ctx, key).iter().filter_map(|s| group_id(s)).collect();
        let sealed = self.vault.lock().seal_delete(&DeleteDraft {
            item,
            deleted_at_ms: ticket.touched_at,
            kind: if item.entry_type == EntryType::Note { ItemKind::Note } else { ItemKind::Text },
            created_at_ms: ticket.touched_at,
            groups: &groups,
        });
        match sealed {
            Ok(entry) => Ok(SealedRow { entry, trace: ticket.trace, touched_at: ticket.touched_at, went: None, base_ts: None }),
            Err(e) => {
                log::warn!(target: "sync", "deletion of {key} not sealed: {e}");
                Err(Sent::Refused(Refusal::Rejected))
            }
        }
    }
}

/// What the vault made of a row, in the terms of `merge_pulled`.
pub(super) enum Judged {
    /// Not v3.
    Unsigned,
    /// Carry on with this row, which says only what was signed. A deletion has
    /// no content.
    Row(Box<PulledEntry>, Option<(String, serde_json::Value)>),
    /// The copy here stays, now in these groups.
    Groups(Vec<String>),
    /// Nothing to change. With the receipt, unless the row still waits.
    Done(Option<(Outcome, Reason)>),
}

impl SignedSync {
    pub(super) fn judge(&self, sync: &SyncClient, key: &str, e: &PulledEntry) -> Judged {
        self.take_as_answer(sync, key, e);
        let mut row = e.clone();
        let deleted = |mut row: PulledEntry, author: UserId| {
            row.user_id = Some(to_uuid(&author.0));
            row.deleted_at = row.deleted_at.or_else(|| Some(now_ms()));
            row.group_ids = Vec::new();
            Judged::Row(Box::new(row), None)
        };
        match self.open_row(e) {
            Row::Format2 => Judged::Unsigned,
            Row::Applied(item) => {
                row.user_id = Some(to_uuid(&item.author.0));
                row.kind = Some(super::vault::wire::kind_text(item.kind).to_string());
                row.created_at = item.created_at_ms;
                row.updated_at = item.updated_at_ms;
                row.pinned = item.pinned;
                row.deleted_at = None;
                row.group_ids = item.groups.iter().map(|s| to_uuid(&s.0)).collect();
                row.blob_key = item.file.as_ref().and_then(|f| f.blob_key.clone());
                let content = String::from_utf8_lossy(&item.content).into_owned();
                let meta = serde_json::from_slice(&item.metadata).unwrap_or_default();
                Judged::Row(Box::new(row), Some((content, meta)))
            }
            Row::Deleted { author, .. } => deleted(row, author),
            Row::Hidden(_) => {
                let me = self.vault.lock().user();
                deleted(row, me)
            }
            Row::Groups { groups, .. } => Judged::Groups(groups.iter().map(|s| to_uuid(&s.0)).collect()),
            Row::Skipped(why) => Judged::Done(Some((Outcome::Skipped, Reason::Vault(why)))),
            Row::Rejected(why) => {
                log::warn!(target: "sync", "{} refused: {}", e.client_id, why.code());
                Judged::Done(Some((Outcome::Rejected, Reason::Vault(why))))
            }
            Row::Waiting { .. } | Row::Removed { .. } => Judged::Done(None),
        }
    }
}

impl SyncClient {
    /// Items taken out of a group, from a pull or live.
    pub(crate) fn take_removals(&self, removals: &[RemovedEntry], trace_id: Option<&str>) {
        let signed = self.signed();
        for r in removals {
            let opened = signed.as_ref().map(|signed| (signed, signed.open_removal(r)));
            let changed = match &opened {
                None | Some((_, Row::Format2)) => {
                    let named = |id: &str| Some(id.to_string()).filter(|id| !id.is_empty());
                    let author = named(&r.author_id);
                    self.drop_group_entry(&r.group_id, &r.client_id, &r.entry_type, author.as_deref(), named(&r.removed_by))
                }
                Some((_, Row::Waiting { .. })) => continue,
                Some((_, outcome @ (Row::Skipped(why) | Row::Rejected(why)))) => {
                    let how = if matches!(outcome, Row::Skipped(_)) { Outcome::Skipped } else { Outcome::Rejected };
                    let key = format!("{}:{}", r.entry_type, r.client_id);
                    self.receipts.note(trace_id, &key, how, Some(Reason::Vault(*why)), now_ms());
                    continue;
                }
                Some((signed, outcome)) => self.apply_removal(signed, outcome),
            };
            self.note_removal(trace_id, &r.entry_type, &r.client_id, changed);
        }
        if let Some(signed) = signed.filter(|_| !removals.is_empty()) {
            signed.save();
        }
    }

    /// Carry out a removal that was signed. Who wrote the item and who took it
    /// out come from the signature, never from what the server says beside it.
    fn apply_removal(&self, signed: &SignedSync, outcome: &Row) -> bool {
        let Row::Removed { item, author, group, by_owner, .. } = outcome else {
            return false;
        };
        let remover = if *by_owner { signed.vault.lock().group_owner(*group) } else { Some(*author) };
        self.drop_group_entry(
            &to_uuid(&group.0),
            &to_uuid(&item.id.0),
            wire::entry_type_text(item.entry_type),
            Some(&to_uuid(&author.0)),
            remover.map(|u| to_uuid(&u.0)),
        )
    }

    /// Take an item out of a group, as its author or the group's owner.
    pub(crate) async fn remove_group_entry(&self, group: &str, client_id: &str, entry_type: &str) -> Result<(), String> {
        let http = self.http().ok_or("Not signed in")?;
        let me = self.self_user_id();
        if let Some(signed) = self.signed() {
            let author = self.id_map.lock().owner_of(&format!("{entry_type}:{client_id}")).or_else(|| me.clone());
            let author = author.unwrap_or_default();
            if let Some(outcome) = signed.remove_from_group(group, &author, client_id, entry_type).await? {
                self.apply_removal(&signed, &outcome);
                signed.save();
                return Ok(());
            }
        }
        http.remove_group_entry(group, client_id, entry_type).await?;
        // Whoever the entry belongs to, this account is the one taking it out,
        // and that is what the placeholder says.
        self.drop_group_entry(group, client_id, entry_type, None, me);
        Ok(())
    }

    /// Offer the rows that had to wait again, now that the groups are up to date.
    pub(super) async fn offer_waiting(&self, signed: &SignedSync, joined: &HashSet<String>) {
        let (entries, removals) = signed.waiting(joined);
        if entries.is_empty() && removals.is_empty() {
            return;
        }
        signed.meet_signers(&entries, &removals).await;
        self.take_removals(&removals, None);
        self.merge_pulled(&entries, MergeSource::Pull);
    }
}

/// What to upload when an item needs its file sealed again.
enum FileSource {
    Image(Vec<u8>, String),
    Paths(String),
}

impl FileSource {
    fn read(self) -> Result<(Vec<u8>, String), Sent> {
        match self {
            Self::Image(bytes, mime) => Ok((bytes, mime)),
            Self::Paths(paths) => zip_paths_to_bytes(&paths)
                .map(|zip| (zip, "application/zip".to_string()))
                .map_err(|_| Sent::Refused(Refusal::Unreadable)),
        }
    }
}

fn item_kind(label: &str) -> ItemKind {
    match label {
        "image" => ItemKind::Image,
        "html" => ItemKind::Html,
        "file" => ItemKind::File,
        "note" => ItemKind::Note,
        _ => ItemKind::Text,
    }
}

fn release_blob(ctx: &PushCtx, entry: &PushEntry) {
    drop(BlobReleaseGuard {
        http: ctx.http.clone(),
        blob_key: entry.blob_key.clone(),
        size: entry.blob_size.unwrap_or(0),
        budget: Arc::clone(&ctx.budget),
    });
}

/// The picture inside an image item: `Ok(None)` when it was uploaded instead.
/// An error for one too large or not readable.
pub(super) fn inline_image(content: &str) -> Result<(String, Option<Vec<u8>>), ()> {
    let image: ImageContent = serde_json::from_str(content).map_err(|_| ())?;
    let data = match image.data {
        // Checked before decoding, so nothing large is ever held.
        Some(text) if text.len() > INLINE_IMAGE_BYTES.div_ceil(3) * 4 => return Err(()),
        Some(text) => Some(B64.decode(text).map_err(|_| ())?),
        None => None,
    };
    if data.as_ref().is_some_and(|d| d.len() > INLINE_IMAGE_BYTES) {
        return Err(());
    }
    Ok((image.mime, data))
}

/// What opens a downloaded file.
pub(super) enum FileKey {
    /// The item's content key.
    Content(Zeroizing<[u8; 32]>),
    /// The vault, which also checks that it is the file its author signed.
    Vault { signed: Arc<SignedSync>, author: String },
}

impl FileKey {
    pub(super) fn open(&self, client_id: &str, bytes: &[u8]) -> Result<Vec<u8>, String> {
        match self {
            Self::Content(key) => crypto::decrypt_bytes(key, bytes, client_id),
            Self::Vault { signed, author } => signed.open_file(client_id, author, bytes),
        }
    }
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    use super::super::signed_objects::{seal_settings, AccountKeys, PinStore};
    use super::*;

    const UMK: [u8; 32] = [7; 32];
    const ME: UserId = UserId([9; 16]);

    /// Answers the first request with the first body, but slowly, and the second
    /// with the second body at once.
    async fn slow_then_fast(bodies: [String; 2]) -> Arc<SignedSync> {
        super::super::tls::install_default_provider();
        let door = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", door.local_addr().unwrap());
        tokio::spawn(async move {
            for (n, body) in bodies.into_iter().enumerate() {
                let (mut socket, _) = door.accept().await.unwrap();
                tokio::spawn(async move {
                    let _ = socket.read(&mut [0; 8192]).await;
                    if n == 0 {
                        tokio::time::sleep(Duration::from_millis(400)).await;
                    }
                    let head = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close";
                    let answer = format!("{head}\r\nContent-Length: {}\r\n\r\n{body}", body.len());
                    let _ = socket.write_all(answer.as_bytes()).await;
                });
            }
        });
        let http = SyncHttpClient::new(url.clone(), Arc::new(supabase::SupabaseAuth::new(&url, "anon")), None);
        http.set_access_token("token".into(), 3600);
        let db = Db::open_in_memory();
        Arc::new(SignedSync {
            vault: Mutex::new(Vault::open(&UMK, ME, &SavedState::default()).unwrap()),
            app: Mutex::default(),
            db,
            http,
            turn: tokio::sync::Mutex::new(()),
            looked: Mutex::new(None),
        })
    }

    /// Two answers that cross on the way are not the server going back.
    #[tokio::test]
    async fn a_late_answer_does_not_stop_syncing() {
        let keys = AccountKeys::derive(&UMK, ME).unwrap();
        let pins = |revision| {
            let sealed = PinStore::new(ME).with_revision(revision).seal(&keys).unwrap();
            serde_json::json!({ "pins": B64.encode(sealed), "revision": revision }).to_string()
        };
        let settings = |revision| {
            let sealed = seal_settings(&keys, revision, b"{}").unwrap();
            serde_json::json!({ "settings": B64.encode(sealed), "revision": revision }).to_string()
        };
        let soon = || tokio::time::sleep(Duration::from_millis(100));

        let signed = slow_then_fast([pins(1), pins(2)]).await;
        let (a, b) = tokio::join!(signed.sync_pins(true), async { soon().await; signed.sync_pins(true).await });
        assert_eq!((a, b), (Ok(()), Ok(())));

        let signed = slow_then_fast([settings(1), settings(2)]).await;
        let (a, b) = tokio::join!(signed.pull_settings(), async { soon().await; signed.pull_settings().await });
        assert_eq!((a, b), (Ok(Some("{}".into())), Ok(Some("{}".into()))));
    }

    #[test]
    fn an_image_inside_an_item_is_checked() {
        let content = |data: Option<String>| {
            serde_json::to_string(&ImageContent { mime: "image/png".into(), data }).unwrap()
        };
        let whole = vec![5; INLINE_IMAGE_BYTES];
        let opened = inline_image(&content(Some(B64.encode(&whole))));
        assert_eq!(opened, Ok(("image/png".into(), Some(whole))));
        assert_eq!(inline_image(&content(None)), Ok(("image/png".into(), None)));

        // One byte over decodes to the same number of characters, two more do not.
        for over in [1, 2, 3] {
            assert!(inline_image(&content(Some(B64.encode(vec![5; INLINE_IMAGE_BYTES + over])))).is_err());
        }
        assert!(inline_image(&content(Some("not base64!".into()))).is_err());
        assert!(inline_image("not json").is_err());
    }
}
