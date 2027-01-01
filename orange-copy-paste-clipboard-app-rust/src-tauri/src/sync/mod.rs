//! Cloud sync orchestrator.
//!
//! `SyncClient` lives in `AppState` and is the single point of contact for all
//! sync operations.  It owns a dedicated Tokio runtime (2 worker threads, named
//! "sync-worker") so that background tasks — the WebSocket listener, debounce
//! timer, pending-queue flusher — never block clipboard capture or the UI.
//!
//! # Invariants (see the Cross-System Invariants section in architecture.md)
//! - UMK is in-memory only; never written to any file or log.
//! - Sync runtime never calls `block_on` on Tauri's runtime.
//! - Capture pipeline is untouched; hooks fire only after a confirmed push.
//! - Tombstones always propagate; `delete_entries` queues even while offline.

mod account_move;
pub mod client;
pub mod commands;
pub mod config;
pub mod conflict;
pub mod courier;
pub mod crypto;
pub mod developer;
pub mod device_id;
pub mod id_map;
pub mod limits;
pub mod outbox;
pub mod oauth;
pub mod pending_work;
mod saved_groups;
pub mod signed_objects;
mod signed_sync;
pub mod supabase;
pub mod sync_state;
pub mod tls;
pub mod trace;
pub mod types;
pub mod vault;
pub mod ws_listener;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use tauri::{Emitter, Manager};
use zeroize::Zeroizing;

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde::{Deserialize, Serialize};

use crate::clipboard::history::{ClipboardEntry, EntryKind};
use crate::notes::Note;
use crate::sync::client::{
    BlobUploadRequest, CommentOut, CreateCommentRequest, DistributeKeysRequest, InviteOut,
    PushEntryRequest, RegisterDeviceRequest, SyncHttpClient, WrappedKeyringEntry,
};
use crate::sync::config::SyncConfig;
use crate::sync::conflict::{Base, View};
use crate::sync::courier::Verdict;
use crate::sync::id_map::{plan_shares, IdMap, SharePlan, ShareState};
use crate::sync::limits::Limits;
use crate::sync::outbox::{Action, Outbox, Refusal, Ticket};
use crate::sync::pending_work::{PendingWork, WorkGuard, WorkKind};
use tokio::sync::Semaphore;
use crate::sync::supabase::{SignUpOutcome, SupabaseAuth, SupabaseSession};
use crate::sync::sync_state::SyncStateStore;
use crate::sync::trace::{Outcome, Reason, Receipts, Step};
use crate::sync::types::{
    EntryType, PersonSecurity, RemovalScope, RestoreOutcome, Security, SendFilter, SkippedEntry, Group, GroupComment,
    GroupCommentCount, GroupMember, SyncMode, SyncStatusInfo, SyncUser, WsStats};
use crate::sync::signed_sync::{inline_image, FileKey, Judged, Started, SignedSync};
use crate::sync::ws_listener::WsListener;
use crate::storage::Db;

/// How long after the last `schedule_settings_sync()` call before the sync fires.
const SETTINGS_DEBOUNCE_SECS: f64 = 2.0;

/// How far back a live delivery may claim to have been written before this
/// device stops treating the gap as a clock difference.
///
/// An entry carries the wall clock of whichever machine wrote it, so a sender
/// running slow hands over an item that reads minutes old the moment it lands.
/// Noting when it actually arrived fixes that - but a sender that was offline
/// and is now flushing its backlog also delivers live, and those items really
/// are old. The two are indistinguishable from a timestamp, so the gap decides:
/// a few minutes is a clock, hours is a backlog. Ten minutes is well past any
/// drift a machine accumulates between time syncs and well short of an outage.
const ARRIVAL_SKEW_GRACE_MS: u64 = 10 * 60 * 1000;

/// How often the background pull loop wakes up in realtime mode: a delta pull
/// that catches what the socket missed. Pushes are always immediate.
const BACKGROUND_PULL_INTERVAL_SECS: u64 = 300;
/// How often the reminder sweep looks at the account's standing state.
///
/// Frequent enough that a nudge lands the same day it becomes true, and cheap
/// because each check is also day-bucketed - the interval decides latency, the
/// bucket decides how often the user can be told.
const REMINDER_SWEEP_INTERVAL_SECS: u64 = 30 * 60;
/// Share of the storage quota that counts as nearly full.
const STORAGE_WARN_RATIO: f64 = 0.9;

/// How long the same membership change counts as already reported.
///
/// Long enough to cover the same event arriving on two channels, short enough
/// that someone genuinely leaving and rejoining still reads as two events.
const ACTIVITY_REPEAT_MS: u64 = 30_000;

/// Settings key holding the per-group send filters (JSON map keyed by group
/// id).  Lives in settings.json and rides in the encrypted settings blob so
/// filters roam across devices without the server ever seeing them.
pub(crate) const SEND_FILTERS_KEY: &str = "group_send_filters";

/// Settings key for the cloud-sync mode ("realtime" | "manual").  Device-local
/// on purpose — it is a per-device ergonomic choice, like sync_enabled.
pub(crate) const SYNC_MODE_KEY: &str = "sync_mode";

/// Ordered keyring for one group: `[0]` is the current key, the rest are
/// previous keys kept so entries written before a rekey stay readable.
type GroupKeyring = Vec<[u8; 32]>;

/// Shared handles cloned out of `SyncClient` for a spawned push/delete task.
/// Why a push is happening, which is what decides whether manual mode may
/// hold it.
///
/// The hold used to be read off `sync_mode` alone, inside the push itself, so
/// it could not tell a capture from a click - and "Upload to cloud" on a picked
/// item silently queued instead of uploading, which is indistinguishable from
/// the feature being broken. Manual mode's promise is that nothing goes out
/// *on its own*, not that the button stops working.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushOrigin {
    /// The watcher, an edit, a note keystroke. Held in manual mode.
    Automatic,
    /// The user asked for this item to go up. Never held.
    UserInitiated,
}

/// Where a batch of rows handed to [`SyncClient::merge_pulled`] came from.
#[derive(Clone, Copy)]
pub(crate) enum MergeSource<'a> {
    /// A delta pull page, or the version another device's change left behind.
    Pull,
    /// One row delivered over the socket.
    Live,
    /// A restore sweep over the whole account. Carries the keys it must leave
    /// out (queued or in flight), taken once before the walk starts.
    Sweep(&'a HashSet<String>),
}

/// One merged batch for the app log: where it came from, what kind of rows and
/// which devices sent them. Ids only, never content.
fn batch_summary(
    entries: &[crate::sync::client::PulledEntry],
    known: usize,
    src: &MergeSource<'_>,
) -> String {
    let from = match src {
        MergeSource::Pull => "pull",
        MergeSource::Live => "live",
        MergeSource::Sweep(_) => "sweep",
    };
    let removed = entries.iter().filter(|e| e.deleted_at.is_some()).count();
    let mut devices: Vec<&str> =
        entries.iter().map(|e| e.device_id.as_deref().unwrap_or("unknown")).collect();
    devices.sort_unstable();
    devices.dedup();
    let mut out = format!(
        "{from} batch: {} rows, {known} already known, {removed} removals, from {}",
        entries.len(),
        devices.join(", ")
    );
    // Live rows come one at a time; the id shows one item arriving repeatedly.
    if let [e] = entries {
        out.push_str(&format!(", {} {}", e.entry_type, e.client_id));
    }
    out
}

struct PushCtx {
    http: Option<Arc<SyncHttpClient>>,
    /// Set when this account is on v3.
    signed: Option<Arc<SignedSync>>,
    umk: Zeroizing<[u8; 32]>,
    outbox: Arc<Mutex<Outbox>>,
    id_map: Arc<Mutex<IdMap>>,
    group_keys: Arc<Mutex<HashMap<String, GroupKeyring>>>,
    joined: Arc<Mutex<Option<HashSet<String>>>>,
    status: Arc<Mutex<SyncStatusInfo>>,
    app: tauri::AppHandle,
    /// Caps the uploads of images and files. See [`UPLOAD_CONCURRENCY`].
    uploads: Arc<Semaphore>,
    /// Caps the memory of prepared pushes. See [`PREPARED_KB`].
    memory: Arc<Semaphore>,
    limits: Arc<Mutex<Limits>>,
    /// The account is suspended, so nothing goes out.
    suspended: Arc<std::sync::atomic::AtomicBool>,
    /// Remaining blob storage, shared so one 402 stops the whole batch.
    budget: BlobBudget,
    /// Pushes running right now, so the UI can show them as pending.
    in_flight: Arc<Mutex<HashSet<String>>>,
    /// The app is quitting. See [`SyncClient::begin_quit`].
    quitting: Arc<std::sync::atomic::AtomicBool>,
}

/// Bytes of blob storage left on the account, as last known.
///
/// Without this, an account that is out of space asks the server for an upload
/// slot once per image and is refused every time - 219 identical round trips
/// and 219 identical rows in the skipped list. A successful upload subtracts
/// its own size; a 402 sets it to zero, and every image after that is refused
/// locally until the next quota check refills it.
type BlobBudget = Arc<Mutex<Option<u64>>>;

/// The newest row format this build reads without the v3 vault.
const ROW_FORMAT: u32 = 2;

/// How many images and files may upload at the same time.
///
/// Every entry gets its own task, so a bulk upload of a few thousand items
/// used to open a few thousand requests at once: the backend answered 502 and
/// the blob presign timed out, and each failure became a skip the user had to
/// heal by hand. Items without a file do not count here: the [`Courier`] puts
/// them into a few requests.
const UPLOAD_CONCURRENCY: usize = 6;

/// Encrypted items held in memory while they wait to be sent, in KB. An item
/// costs its own size, and at least [`PREPARED_MIN_KB`] so that the number of
/// them stays near what one request can carry.
const PREPARED_KB: u32 = 16 * 1024;
const PREPARED_MIN_KB: u32 = PREPARED_KB / 200;

/// How often one push may be merged with a change made elsewhere and sent
/// again. An item changing faster than that waits for the next flush.
const MERGE_TRIES: usize = 3;

/// Upper bound of the wait before a pull the server asked every device for, so
/// they do not all come back in the same moment.
const CATCH_UP_SPREAD: Duration = Duration::from_secs(2);
/// The same for reading changed settings, which can wait longer.
const CONFIG_SPREAD: Duration = Duration::from_secs(5);
/// How long signing out waits for the server to remove this device.
const SIGN_OUT_WAIT: Duration = Duration::from_secs(5);

/// How often a restore of a suspended account asks whether it is back.
const SUSPENDED_RETRY_SECS: u64 = 30 * 60;

/// A random share of 1, to spread devices out.
pub(crate) fn spread() -> f64 {
    let b = uuid::Uuid::new_v4().into_bytes();
    f64::from(u32::from_le_bytes([b[0], b[1], b[2], b[3]])) / f64::from(u32::MAX)
}

/// Decode a base64 X25519 public key into a fixed 32-byte array.
fn decode_pubkey(b64: &str) -> Option<[u8; 32]> {
    B64.decode(b64).ok()?.try_into().ok()
}

/// Fields needed to materialize a downloaded image blob into the history store.
struct ImageMergeMeta {
    client_id: String,
    server_id: String,
    blob_key: String,
    mime: String,
    name: Option<String>,
    labels: Vec<String>,
    /// Groups this entry was shared into, recorded alongside its server id so
    /// an image lands under the right group like every other entry.
    group_ids: Vec<String>,
    created_at: u64,
    pinned: bool,
    /// Write the materialized image to the clipboard once merged (auto-copy).
    autocopy: bool,
    /// Another member wrote this one (its key came from a group keyring).
    remote: bool,
    /// Which account wrote it, when `remote`. Names the sender on a group row.
    owner_id: Option<String>,
    /// The version this row is, recorded once it is here.
    base: Base,
    trace_id: Option<String>,
}

/// Everything [`SyncClient::spawn_blob_files_merge`] needs to download an entry's
/// archive blob, extract it, and upsert the file entry. Mirrors [`ImageMergeMeta`]
/// minus the MIME (a ZIP is self-describing) — the content becomes the extracted
/// paths, not a single file.
struct FilesMergeMeta {
    client_id: String,
    server_id: String,
    blob_key: String,
    name: Option<String>,
    labels: Vec<String>,
    /// Groups this entry was shared into, recorded alongside its server id so a
    /// file entry lands under the right group like every other entry.
    group_ids: Vec<String>,
    created_at: u64,
    pinned: bool,
    /// Write the extracted files to the clipboard once merged (auto-copy).
    autocopy: bool,
    /// Another member wrote this one (its key came from a group keyring).
    remote: bool,
    /// Which account wrote it, when `remote`. Names the sender on a group row.
    owner_id: Option<String>,
    /// The version this row is, recorded once it is here.
    base: Base,
    trace_id: Option<String>,
}

/// Read the send-filter map and sync mode from `settings.json` (both default
/// to "off"/Realtime when absent or unreadable — the safe interpretations).
fn load_local_sync_prefs(app_data: &std::path::Path) -> (HashMap<String, SendFilter>, SyncMode) {
    let map = crate::settings_file::read_map(&app_data.join("settings.json")).unwrap_or_default();
    let filters = map
        .get(SEND_FILTERS_KEY)
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();
    let mode = map
        .get(SYNC_MODE_KEY)
        .and_then(|v| v.as_str())
        .and_then(SyncMode::parse)
        .unwrap_or_default();
    (filters, mode)
}

/// Current time in the frame every device shares. See [`crate::clock`].
pub(crate) fn now_ms() -> u64 {
    crate::clock::now_ms()
}

/// Build a tombstone push for `client_id`.  Deletions have no dedicated route:
/// the server keys entries by `(client_id, entry_type)`, so a push with
/// `deleted_at` set marks the row deleted and always wins LWW.  The content is
/// an encrypted empty string because the server requires a non-null ciphertext.
/// `group_ids` carries the groups the entry was shared into so the tombstone
/// fans out to the same members; nobody decrypts a tombstone, so the envelope
/// stays empty.
fn tombstone_req(
    umk: &[u8; 32],
    client_id: &str,
    entry_type: &str,
    group_ids: Vec<String>,
    ts: u64,
) -> Option<PushEntryRequest> {
    Some(PushEntryRequest {
        client_id: client_id.to_string(),
        entry_type: entry_type.to_string(),
        kind: String::new(),
        encrypted_content: crypto::encrypt(umk, "", client_id).ok()?,
        encrypted_metadata: crypto::encrypt(umk, "{}", client_id).ok()?,
        created_at: ts,
        updated_at: ts,
        pinned: false,
        deleted_at: Some(ts),
        blob_key: None,
        blob_size: None,
        group_ids,
        wrapped_keys: "{}".into(),
        // A deletion wins whatever it started from.
        base_ts: None,
        ..Default::default()
    })
}

// ── OAuth (Google, etc.) ─────────────────────────────────────────────

/// Show and focus the main window.
///
/// Used after the browser half of an OAuth sign-in: the desktop app has been in
/// the background for the whole handshake, and whatever comes next - the password
/// step or the failure - is in the app, not the tab.
fn focus_main_window(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.set_focus();
    }
}


/// An OAuth login that has completed the provider handshake but still needs the
/// account password (the E2E secret) before the session can be finalized.
///
/// `Clone` so a password attempt can work on a copy: the stash has to survive a
/// wrong password, or the only way to get a second guess is another trip through
/// the browser.
#[derive(Clone)]
struct PendingOAuth {
    session: SupabaseSession,
    email: String,
    device_name: String,
    /// True when the account has no identity key yet — the user is setting a
    /// password for the first time rather than re-entering an existing one.
    is_new: bool,
}

/// Returned to the UI after the browser OAuth hop so it can prompt for the
/// account password (creating one on first sign-in, entering it thereafter).
#[derive(Debug, Clone, serde::Serialize)]
pub struct OAuthBegin {
    pub email: String,
    /// True → prompt to *create* a password; false → prompt to *enter* it.
    pub is_new: bool,
}

/// The account password, stretched once and split in two.
///
/// `auth_key` is the only one of these that leaves the device, as the credential
/// Supabase Auth knows as the password. `master` stays here and, with the
/// account's `kdf_salt`, yields the KEK that wraps the UMK. The raw `password`
/// is kept solely to open an envelope from before the split. One struct so a
/// sign-in derives Argon2id once and no call site can pair the wrong half with
/// the wrong recipient.
struct PasswordKeys {
    password: Zeroizing<String>,
    master: Zeroizing<[u8; 32]>,
    auth_key: Zeroizing<String>,
}

/// Fewest characters a new account password may have.
///
/// Checked here, not only in the UI, because every route to a password - sign-up,
/// change, reset, first OAuth sign-in - ends in this module. Supabase never sees
/// the password itself, so its own policy cannot enforce this.
pub const MIN_PASSWORD_CHARS: usize = 8;

fn check_password_length(password: &str) -> Result<(), String> {
    if password.chars().count() < MIN_PASSWORD_CHARS {
        return Err(format!("Use at least {MIN_PASSWORD_CHARS} characters for your password."));
    }
    Ok(())
}

impl PasswordKeys {
    fn derive(password: &str, email: &str) -> Self {
        let master = crypto::derive_master(password, email);
        let auth_key = crypto::derive_auth_key(&master);
        Self {
            password: Zeroizing::new(password.to_string()),
            master,
            auth_key,
        }
    }
}

// ── SyncClient ───────────────────────────────────────────────────────

/// Request timeout for the session-restore chain, longer than the default.
/// Restore runs during startup — often right after an update, while the network
/// stack is still coming back — and a timeout there costs a manual login.
const RESTORE_TIMEOUT_SECS: u64 = 30;

/// Backoff schedule for the background restore retry, in seconds. Repeats the
/// last value forever: an app that was offline for an hour should still restore
/// itself the moment the network returns, and one poll a minute is cheap.
const RESTORE_RETRY_BACKOFF_SECS: [u64; 5] = [3, 10, 30, 60, 60];

/// How many passes an unreadable OS credential store gets before the restore
/// loop stops and leaves the login screen up.
///
/// With the backoff above that is a little over three minutes - long enough to
/// cover a launch that outran the credential store after an update or a reboot,
/// short enough that a store which is simply broken does not get polled forever.
const UNAVAILABLE_RETRY_LIMIT: usize = 6;

/// Backoff schedule for re-uploading this device's wrapped UMK, in seconds.
///
/// That wrap is what lets a launch restore the session without a password. If it
/// never reaches the server, every launch from then on lands on the login
/// screen, so a failure here is worth chasing for a few minutes rather than
/// waiting for the user to sign in again.
const DEVICE_WRAP_RETRY_BACKOFF_SECS: [u64; 5] = [2, 5, 15, 30, 60];

/// Backoff schedule for the group-key distribution retry, in seconds.
///
/// Handing a new member their copy of the Group Key is the owner's job, and it
/// used to happen only on an event: a membership change over the socket, or the
/// owner opening the Groups screen. Every way that can be missed - the owner's
/// app closed, the socket down, the member not having registered an identity
/// key yet - left them on "waiting for key" until the owner happened to come
/// back. This retries on its own instead, and stops as soon as nobody is
/// waiting.
const KEY_RETRY_BACKOFF_SECS: [u64; 6] = [5, 10, 20, 40, 60, 60];

/// How many times that retry runs before giving up (~4 minutes). A member who
/// has never registered an identity key cannot be wrapped for at all, so the
/// loop has to end rather than poll for the life of the session.
const KEY_RETRY_MAX_ATTEMPTS: usize = 8;

/// Why a silent session restore did not produce a session.
///
/// Each variant carries its own retry budget - see [`RestoreError::retry`].
/// Getting that classification wrong in either direction is what users feel:
/// retrying a dead credential burns requests forever, and giving up on a
/// reachable one signs them out for no reason.
#[derive(Debug)]
pub enum RestoreError {
    /// Nothing was stored to restore from (first run, or after a logout).
    NoSession(String),
    /// Stored credentials exist but are dead — refresh token revoked, device
    /// wrap gone, keychain unreadable. Only a fresh login fixes it.
    Terminal(String),
    /// The server or Supabase could not be reached, or answered 5xx. The stored
    /// credentials are still good; this should be retried.
    Transient(String),
    /// A local facility the restore needs - the OS credential store - would not
    /// answer. Also retryable, but unlike a network outage it will not fix
    /// itself given long enough, so the retry loop caps this class rather than
    /// polling a broken keychain for the life of the process.
    Unavailable(String),
    /// The account is suspended. The credentials are good and work again once it
    /// is restored, so the session is kept and asked about now and then.
    Suspended,
    /// The server does not serve this version of the app any more. The session is
    /// kept for the version that replaces it.
    TooOld,
}

/// How hard to keep trying a failed restore.
pub enum Retry {
    /// Never; the user has to sign in.
    No,
    /// For as long as it takes. An outage ends on its own, and the app is
    /// already running - one poll a minute costs nothing.
    Unbounded,
    /// This many passes, then give up. For a local facility that is not going
    /// to start working on its own, where polling forever would only hide the
    /// problem.
    Capped(usize),
}

impl RestoreError {
    fn from_auth(e: crate::sync::supabase::AuthError) -> Self {
        if e.is_banned() {
            Self::Suspended
        } else if e.is_transient() {
            Self::Transient(e.message)
        } else {
            Self::Terminal(e.message)
        }
    }

    fn from_api(e: crate::sync::client::ApiError) -> Self {
        if e.is_transient() {
            Self::Transient(e.message)
        } else {
            Self::Terminal(e.message)
        }
    }

    /// The same classification, for the two calls the *restore* makes.
    ///
    /// Ending a session is a terminal act and needs a positive answer from the
    /// server. A bare 401 or 403 is not one: our own backend answers 401 when it
    /// cannot reach Supabase to fetch the signing keys, `HTTPBearer` answers 403
    /// before a route is even entered, and any proxy in front of the service can
    /// produce either without the application having seen the request. Treating
    /// those as "your credential is dead" signs out a user whose keychain is
    /// perfectly good, permanently, over a backend hiccup that lasted seconds.
    ///
    /// So they become `Unavailable`, which is retried - but `Capped`, never
    /// `Unbounded`. A genuinely misconfigured deployment answers 401 forever,
    /// and an unbounded loop against that would park the account screen on
    /// "reconnecting" with no way to sign in at all. Each pass also spends a
    /// GoTrue rotation, which is the other reason the budget stays small.
    ///
    /// A suspended account is the one 403 that does say something: it is waited
    /// out, see [`Self::Suspended`].
    ///
    /// The one 4xx that still ends a session is the device wrap saying, in a
    /// header it stamps itself, that this device is cut off.
    fn from_api_restore(e: crate::sync::client::ApiError) -> Self {
        if e.is_suspended() {
            return Self::Suspended;
        }
        match e.status {
            Some(426) => Self::TooOld,
            Some(401) | Some(403) => Self::Unavailable(format!(
                "{} - the server refused the token without saying the credential is dead",
                e.message
            )),
            _ => Self::from_api(e),
        }
    }

    pub fn retry(&self) -> Retry {
        match self {
            Self::NoSession(_) | Self::Terminal(_) => Retry::No,
            Self::Transient(_) | Self::Suspended | Self::TooOld => Retry::Unbounded,
            Self::Unavailable(_) => Retry::Capped(UNAVAILABLE_RETRY_LIMIT),
        }
    }

    pub fn is_transient(&self) -> bool {
        !matches!(self.retry(), Retry::No)
    }

    pub fn message(&self) -> &str {
        match self {
            Self::NoSession(m) | Self::Terminal(m) | Self::Transient(m) | Self::Unavailable(m) => m,
            Self::Suspended => client::SUSPENDED_MESSAGE,
            Self::TooOld => client::TOO_OLD_MESSAGE,
        }
    }
}

impl std::fmt::Display for RestoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.message())
    }
}

/// Record that the live refresh token did not reach the keychain.
///
/// The restore carries on regardless - see the call site - so this is the only
/// trace that the *next* launch may have to ask for a password.
fn note_token_at_risk(headline: &str, detail: impl std::fmt::Display) {
    log::error!(target: "sync", "{headline}: {detail} - this session is fine, the next launch may have to sign in");
}

pub struct SyncClient {
    pub server_url: String,
    /// SHA-256 of the sync server's certificate, when the user pinned one.
    /// See [`tls`].
    cert_pin: Option<[u8; 32]>,
    /// Where a password-reset mail lands, and so the `redirect_to` Supabase is
    /// asked for. Held apart from `server_url` because it is deliberately not on
    /// the API host - see `config::DEFAULT_RESET_PAGE_URL`.
    reset_page_url: String,
    app: tauri::AppHandle,
    app_data: PathBuf,
    db: Arc<Db>,
    /// Sync protocol v3, while this account is on it. See [`signed_sync`].
    signed: Mutex<Option<Arc<SignedSync>>>,
    /// Held while v3 starts late, so that it starts once.
    signed_starting: tokio::sync::Mutex<()>,
    /// Held by [`Self::reconcile_groups`]. An older group list that was handled
    /// after a newer one would drop what waits for a group just joined.
    reconciling: tokio::sync::Mutex<()>,
    /// The account is being moved to format 3 right now.
    moving: std::sync::atomic::AtomicBool,

    /// Supabase Auth (GoTrue) handle — owns identity/login/refresh.
    supabase: Arc<SupabaseAuth>,

    /// User Master Key — in memory only, zeroed on logout or drop.
    umk: Mutex<Option<Zeroizing<[u8; 32]>>>,
    /// Logged-in user info.
    user: Mutex<Option<SyncUser>>,
    /// Authenticated HTTP client (None when logged out).
    http: Mutex<Option<Arc<SyncHttpClient>>>,

    /// An OAuth session that has authenticated but is awaiting the account
    /// password (the E2E secret) from the user before it can be finalized.
    pending_oauth: Mutex<Option<PendingOAuth>>,
    /// Cancel flag for the loopback capture of the in-flight OAuth attempt.
    /// Tripping it lets the blocking accept loop drop its listener early, so a
    /// retry can bind the same port instead of waiting out the capture deadline.
    oauth_cancel: Mutex<Option<Arc<std::sync::atomic::AtomicBool>>>,
    /// The session a reset link was already exchanged for, held between attempts.
    ///
    /// The emailed code is one-time *at Supabase*: the first attempt spends it, so
    /// a second one - typing a recovery code, or choosing to start over - cannot
    /// exchange it again and has to reuse what the first attempt got. Finishing a
    /// reset is genuinely multi-attempt, because the UI only offers those choices
    /// once the plain attempt has failed for want of the key.
    ///
    /// Memory only. Dropped on success, on cancel, and with the process.
    pending_reset: Mutex<Option<SupabaseSession>>,

    /// What still has to reach the server. See [`outbox`].
    ///
    /// Taken after `id_map` and before `in_flight` wherever two are held.
    outbox: Arc<Mutex<Outbox>>,
    /// See the fields of the same names on [`PushCtx`].
    uploads: Arc<Semaphore>,
    memory: Arc<Semaphore>,
    /// What the server allows. Kept across launches in `sync_state`.
    limits: Arc<Mutex<Limits>>,
    /// The account is suspended or closed: nothing is sent, fetched or
    /// connected until a check says it is back.
    suspended: Arc<std::sync::atomic::AtomicBool>,
    /// How received items ended here, on their way to the server.
    receipts: Arc<Receipts>,
    /// A pull the server asked for is already waiting its turn.
    catching_up: std::sync::atomic::AtomicBool,
    /// The clipboard entry captured last. See [`Self::on_capture_labels`].
    fresh_capture: Mutex<Option<String>>,
    /// Blob storage still available, as last known.  `None` until a quota
    /// check has run.  See [`BlobBudget`].
    blob_budget: BlobBudget,
    /// Set while the user signs out, so the removal of this device's own row is
    /// not taken for one made from another device.
    signing_out: AtomicBool,
    /// Entry keys with a push or a removal running right now. One task per key:
    /// a change made meanwhile is picked up by the task already running.
    in_flight: Arc<Mutex<HashSet<String>>>,
    /// Entry keys this run removed here, and when. A restore sweep never brings
    /// these back, and a blob download that started before the removal drops
    /// its result instead of re-adding the entry.
    removed_this_run: Arc<Mutex<HashMap<String, Instant>>>,
    /// Entry keys with a claimed blob download running. See [`BlobClaim`].
    blob_merges: Arc<Mutex<HashSet<String>>>,
    /// Write-ahead record of the downloads that have started and not finished.
    /// See [`pending_work`].
    pending_work: Arc<Mutex<PendingWork>>,
    /// Set once the app has begun to quit or restart. No new upload, download
    /// or queue flush starts after it; work that comes due is recorded for the
    /// next launch instead. See [`Self::begin_quit`].
    quitting: Arc<std::sync::atomic::AtomicBool>,
    /// The launch's restore check was skipped because its flush failed. The
    /// next flush that succeeds runs it.
    restore_check_missed: std::sync::atomic::AtomicBool,
    /// When the last flush and pull ended, whether or not it got through. Only
    /// groups out catch-ups; `status.last_synced_at` is what the user sees.
    last_pull_at: std::sync::atomic::AtomicU64,
    /// Counts settings rounds. A snapshot carries the count it was taken at,
    /// so a round that waited behind another can tell its values are older
    /// than what that round landed. See `commands::sync_settings`.
    settings_round: Arc<std::sync::atomic::AtomicU64>,
    /// Client-to-server ID mapping.
    id_map: Arc<Mutex<IdMap>>,
    /// Sync state (cursor, device_id, user_id).
    sync_state: Arc<Mutex<SyncStateStore>>,
    /// Aggregate sync status for UI display.
    status: Arc<Mutex<SyncStatusInfo>>,
    /// What the realtime socket has been through this run, for the Developer
    /// section's connection panel.
    ws_stats: Mutex<WsStats>,
    /// Cached group list (membership, members, presence) for the UI. Starts as
    /// the list saved by the last run (`saved_groups.rs`).
    groups: Arc<Mutex<Vec<Group>>>,
    /// Group keyrings by group id, newest key first. In memory only, like the
    /// UMK — recovered from the server-side wrapped keyring on reconcile, and
    /// zeroized on logout.
    group_keys: Arc<Mutex<HashMap<String, GroupKeyring>>>,
    /// The groups this account is in, by the last list the server gave. `None`
    /// until one has arrived. What tells a group we left from one whose key is
    /// only not here yet.
    joined: Arc<Mutex<Option<HashSet<String>>>>,
    /// Per-group send filters (what of mine auto-flows in), keyed by group id.
    /// Cache of the `group_send_filters` settings key; absent = explicit only.
    send_filters: Arc<Mutex<HashMap<String, SendFilter>>>,
    /// Cloud-sync mode for personal entries. Groups are realtime regardless.
    sync_mode: Arc<Mutex<SyncMode>>,
    /// When each membership change was last written to the notification feed,
    /// keyed by `{group}:{action}:{actor}`. One change can reach this device
    /// down more than one channel - the group's own fan-out and the personal
    /// one a removal also goes to - and each arrival used to become its own
    /// row, so the user read the same sentence twice.
    noted_activity: Arc<Mutex<HashMap<String, u64>>>,

    /// WebSocket listener — replaced on reconnect.
    ws_listener: Mutex<Option<Arc<WsListener>>>,

    /// True while a background session-restore retry loop is running, so a
    /// second one is never started alongside it.
    restore_retrying: Arc<std::sync::atomic::AtomicBool>,

    /// Held for the whole of [`Self::try_restore_session`].
    ///
    /// Supabase rotates the refresh token on every use and revokes the entire
    /// token family if a spent one is presented again. Two restores running at
    /// once - the startup command and the retry loop below it, or the command
    /// again after a window reload - each read the same stored token and spend
    /// it, and the second one kills the session for good. That is the sign-out
    /// users see repeat, and only a password fixes it.
    ///
    /// `restore_retrying` does not cover this: it stops a second *loop*, not a
    /// second attempt. A Tokio mutex rather than `parking_lot` because the
    /// guard is held across awaits, the same reason `refresh_lock` in
    /// [`crate::sync::client::SyncHttpClient`] is one.
    restore_lock: tokio::sync::Mutex<()>,

    /// One flush + delta pull at a time. See [`Self::flush_and_pull`]; a Tokio
    /// mutex for the same reason `restore_lock` is one.
    flush_lock: tokio::sync::Mutex<()>,
    /// One settings sync at a time, so two rounds never read the same base and
    /// push over each other. See `crate::sync::commands::sync_settings`.
    settings_lock: tokio::sync::Mutex<()>,

    /// True while the group-key distribution retry loop is running. Reconcile
    /// runs from several triggers at once (screen mount, socket event, join),
    /// and without this each one would start its own loop.
    key_retrying: Arc<std::sync::atomic::AtomicBool>,

    /// When set, a settings push is pending at this instant.
    settings_push_at: Arc<Mutex<Option<Instant>>>,
    /// Wakes the debounce task when a settings push is (re)scheduled.
    settings_notify: Arc<tokio::sync::Notify>,

    /// Handle to the dedicated background Tokio runtime.
    handle: tokio::runtime::Handle,
    /// Owned runtime — kept alive for the lifetime of SyncClient. `Option` only
    /// so [`Drop`] can move it out and shut it down without blocking.
    runtime: Option<tokio::runtime::Runtime>,
}

impl Drop for SyncClient {
    fn drop(&mut self) {
        // The last `Arc<SyncClient>` is frequently released *inside* a task
        // running on this very runtime — a spawned sync job that outlives
        // logout or a disabled-sync toggle. Dropping a Runtime from async
        // context panics ("Cannot drop a runtime in a context where blocking is
        // not allowed"), and a panic on a sync worker is not a contained
        // failure: it poisons whatever that task was holding and leaves the
        // engine wedged for the rest of the session.
        //
        // `shutdown_background` never blocks, so it is safe from any context:
        // in-flight tasks are abandoned rather than awaited, which is what we
        // want for a client that is already logged out.
        //
        // The pending-work record closes first: dropping those tasks runs their
        // guards, and a guard must not clear work its task never finished.
        self.pending_work.lock().close();
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}

/// Upload this device's wrapped UMK, retrying on the schedule above.
///
/// Awaited by the login it belongs to, and its `Err` fails that login. This is
/// the only passwordless copy of the master key: a login that returns without it
/// leaves the install asking for a password on every launch thereafter, with no
/// path back. A login that fails outright is the recoverable outcome.
///
/// Free-standing and holding only what it needs, so the retries cannot pin the
/// whole `SyncClient` (and its runtime) alive.
async fn store_device_wrap(
    http: Arc<SyncHttpClient>,
    device_id: String,
    wrapped: String,
) -> Result<(), String> {
    // A leading zero so the first attempt runs immediately and the schedule
    // below describes only the waits after it.
    let mut last = String::new();
    for delay in std::iter::once(0).chain(DEVICE_WRAP_RETRY_BACKOFF_SECS) {
        if delay > 0 {
            tokio::time::sleep(Duration::from_secs(delay)).await;
        }
        match http.store_device_wrapped_umk(&device_id, wrapped.clone()).await {
            Ok(()) => return Ok(()),
            Err(e) => {
                log::warn!(target: "sync", "store device umk failed: {e}");
                last = e.to_string();
            }
        }
    }
    crate::health::note(
        "sync: device key wrap never stored",
        "the login was refused rather than leaving this device unable to restore",
    );
    Err(format!(
        "could not finish setting up this device: {last}. Check your connection and sign in again."
    ))
}

impl SyncClient {
    /// Create a new `SyncClient`.  Does not authenticate — call
    /// [`Self::perform_login`] from the `sync_login` command to sign in.
    pub fn new(app: tauri::AppHandle, config: SyncConfig) -> Result<Self, String> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .thread_name("sync-worker")
            .build()
            .map_err(|e| format!("sync runtime: {e}"))?;
        let handle = runtime.handle().clone();

        let app_data = app
            .path()
            .app_data_dir()
            .map_err(|e| format!("app_data: {e}"))?;
        let db = app
            .state::<crate::state::AppState>()
            .db
            .get()
            .cloned()
            .ok_or_else(|| "storage is not open".to_string())?;

        let outbox = Arc::new(Mutex::new(Outbox::load(Arc::clone(&db))));
        let id_map = Arc::new(Mutex::new(IdMap::load(Arc::clone(&db))));
        let pending_work = Arc::new(Mutex::new(PendingWork::load(Arc::clone(&db))));
        let sync_state = SyncStateStore::load(Arc::clone(&db));
        let saved = saved_groups::load(&db, sync_state.user_id());
        let limits = sync_state.data.limits;
        let sync_state = Arc::new(Mutex::new(sync_state));

        // Start from the last measurement rather than from "this machine is
        // right", then keep it current off the `Date` on every API response.
        // Both halves are `crate::clock`; this is only the wiring, because that
        // module is a leaf and knows nothing about files or windows.
        crate::clock::seed(sync_state.lock().data.clock_offset_ms);
        {
            let state = Arc::clone(&sync_state);
            let app2 = app.clone();
            crate::clock::on_change(move |offset| {
                state.lock().set_clock_offset_ms(offset);
                // The webview compares against its own `Date.now()`, so it
                // needs the same correction or every label is off by it.
                let _ = app2.emit("clock:offset-changed", offset);
            });
        }
        let status = Arc::new(Mutex::new(SyncStatusInfo::default()));
        let settings_push_at: Arc<Mutex<Option<Instant>>> = Arc::new(Mutex::new(None));
        let settings_notify = Arc::new(tokio::sync::Notify::new());
        let settings_round = Arc::new(std::sync::atomic::AtomicU64::new(0));

        // Debounce task: sleeps until 2s after the most recent schedule call,
        // then signals React to collect localStorage values.  Idle (no polling)
        // until `schedule_settings_sync()` wakes it.
        {
            let push_at = Arc::clone(&settings_push_at);
            let notify = Arc::clone(&settings_notify);
            let round = Arc::clone(&settings_round);
            let app2 = app.clone();
            handle.spawn(async move {
                loop {
                    notify.notified().await;
                    loop {
                        let scheduled = *push_at.lock();
                        let deadline = match scheduled {
                            Some(at) => at + Duration::from_secs_f64(SETTINGS_DEBOUNCE_SECS),
                            None => break,
                        };
                        let now = Instant::now();
                        if now >= deadline {
                            *push_at.lock() = None;
                            emit_collect_settings(&app2, &round);
                            break;
                        }
                        tokio::time::sleep(deadline - now).await;
                    }
                }
            });
        }

        let supabase = Arc::new(SupabaseAuth::new(
            &config.supabase_url,
            &config.supabase_anon_key,
        ));

        // Seed the send-filter and sync-mode caches from settings.json so a
        // restart applies them without waiting for a settings pull.
        let (send_filters, sync_mode) = load_local_sync_prefs(&app_data);

        Ok(Self {
            server_url: config.server_url,
            cert_pin: config.server_cert_sha256,
            reset_page_url: config.reset_page_url,
            app,
            app_data,
            db,
            signed: Mutex::new(None),
            signed_starting: tokio::sync::Mutex::new(()),
            reconciling: tokio::sync::Mutex::new(()),
            moving: std::sync::atomic::AtomicBool::new(false),
            supabase,
            umk: Mutex::new(None),
            user: Mutex::new(None),
            http: Mutex::new(None),
            pending_oauth: Mutex::new(None),
            oauth_cancel: Mutex::new(None),
            pending_reset: Mutex::new(None),
            outbox,
            uploads: Arc::new(Semaphore::new(UPLOAD_CONCURRENCY)),
            memory: Arc::new(Semaphore::new(PREPARED_KB as usize)),
            limits: Arc::new(Mutex::new(limits)),
            suspended: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            receipts: Arc::new(Receipts::default()),
            catching_up: std::sync::atomic::AtomicBool::new(false),
            fresh_capture: Mutex::new(None),
            blob_budget: Arc::new(Mutex::new(None)),
            signing_out: AtomicBool::new(false),
            in_flight: Arc::new(Mutex::new(HashSet::new())),
            removed_this_run: Arc::new(Mutex::new(HashMap::new())),
            blob_merges: Arc::new(Mutex::new(HashSet::new())),
            pending_work,
            quitting: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            restore_check_missed: std::sync::atomic::AtomicBool::new(false),
            last_pull_at: std::sync::atomic::AtomicU64::new(0),
            settings_round,
            id_map,
            sync_state,
            ws_stats: Mutex::new(WsStats::default()),
            status,
            groups: Arc::new(Mutex::new(saved)),
            group_keys: Arc::new(Mutex::new(HashMap::new())),
            joined: Arc::new(Mutex::new(None)),
            send_filters: Arc::new(Mutex::new(send_filters)),
            sync_mode: Arc::new(Mutex::new(sync_mode)),
            noted_activity: Arc::new(Mutex::new(HashMap::new())),
            ws_listener: Mutex::new(None),
            restore_retrying: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            restore_lock: tokio::sync::Mutex::new(()),
            flush_lock: tokio::sync::Mutex::new(()),
            settings_lock: tokio::sync::Mutex::new(()),
            key_retrying: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            settings_push_at,
            settings_notify,
            handle,
            runtime: Some(runtime),
        })
    }

    // ── Auth lifecycle ────────────────────────────────────────────

    /// Full login flow against Supabase Auth + our backend:
    ///   1. Stretch the password once and split it ([`PasswordKeys`]).
    ///   2. Supabase password grant with the *auth key* (access + refresh
    ///      tokens, user id). The password itself is not sent.
    ///   3. `POST /auth/bootstrap` → KDF salt + wrapped-UMK envelope.
    ///   4. Derive the KEK from the master + salt, then unwrap the random UMK
    ///      (or generate + wrap one on a brand-new account).
    ///   5. Generate a device keypair and register the device → device_id.
    ///   6. Persist secrets (device key + refresh token) to the OS keychain.
    ///   7. Wire in-memory state and start the WebSocket listener.
    ///
    /// The password itself is never offered, not even when the auth key is
    /// refused: a server could answer that way to be handed it. An account from
    /// before the split that never signed in since needs a password reset with
    /// its recovery code.
    pub async fn perform_login(
        &self,
        email: String,
        password: String,
        device_name: String,
    ) -> Result<SyncUser, String> {
        let keys = PasswordKeys::derive(&password, &email);
        let session = self.supabase.sign_in_password(&email, &keys.auth_key).await?;
        self.finalize_session(session, &email, &keys, device_name, false).await
    }

    /// Register a new account with Supabase, then finalize the session.  When
    /// the project requires email confirmation, no session is issued yet and an
    /// explanatory error is returned so the UI can prompt the user to confirm.
    pub async fn perform_signup(
        &self,
        email: String,
        password: String,
        device_name: String,
    ) -> Result<SyncUser, String> {
        check_password_length(&password)?;
        let keys = PasswordKeys::derive(&password, &email);
        match self.supabase.sign_up(&email, &keys.auth_key).await? {
            SignUpOutcome::Session(session) => {
                self.finalize_session(*session, &email, &keys, device_name, false)
                    .await
            }
            SignUpOutcome::ConfirmationRequired => {
                Err("Account created. Check your email to confirm it, then sign in.".into())
            }
        }
    }

    /// Phase 1 of OAuth sign-in: run the provider handshake in the browser and
    /// determine whether the user needs to *create* or *enter* their account
    /// password.  The authenticated session is stashed until [`Self::complete_oauth`].
    ///
    /// Steps: PKCE pair → loopback redirect server → open browser → exchange the
    /// returned code for a session → bootstrap to learn if an identity key (and
    /// therefore a password) already exists for this account.
    pub async fn begin_oauth(
        self: &Arc<Self>,
        provider: String,
        device_name: String,
    ) -> Result<OAuthBegin, String> {
        // Abandon whatever a previous attempt left listening, so this one can
        // take the port back.
        self.trip_oauth_cancel();
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        *self.oauth_cancel.lock() = Some(Arc::clone(&cancel));

        let (verifier, challenge) = crypto::pkce_pair();

        // Bind the loopback redirect target *before* building the URL so the
        // exact redirect_uri is known.
        let loopback = oauth::bind()?;
        let auth_url = self
            .supabase
            .authorize_url(&provider, &loopback.redirect_uri, &challenge)?;
        oauth::open_browser(&auth_url)?;

        // The accept loop is blocking; run it off the async worker.
        let captured = self
            .handle
            .spawn_blocking(move || loopback.wait_for_code(cancel))
            .await
            .map_err(|e| format!("oauth capture task: {e}"))?;

        // The browser has the foreground at this point and the user is done with
        // it. Bring the app forward either way - a failed sign-in needs to be
        // read in the app too, and the alternative is a tab that says "return to
        // the app" and no app in sight.
        focus_main_window(&self.app);
        let code = captured?;

        let session = self.supabase.exchange_code_pkce(&code, &verifier).await?;
        let email = session.user.email.clone();

        // Probe the account: does it already have a registered identity key?
        let http = SyncHttpClient::new(self.server_url.clone(), Arc::clone(&self.supabase), self.cert_pin);
        http.set_access_token(session.access_token.clone(), session.expires_in);
        http.set_refresh_token(session.refresh_token.clone());
        http.set_user_id(session.user.id.clone());
        let boot = http.bootstrap(None).await?;
        let is_new = boot.wrapped_umk.is_none();

        *self.pending_oauth.lock() = Some(PendingOAuth {
            session,
            email: email.clone(),
            device_name,
            is_new,
        });

        let begin = OAuthBegin { email, is_new };
        // Also announce it: the command's reply can be missed if the window was
        // hidden or reloaded during the browser handshake, and the event lets
        // the UI move on to the password step anyway.
        let _ = self.app.emit("sync:oauth-ready", &begin);
        Ok(begin)
    }

    /// Phase 2 of OAuth sign-in: take the stashed session plus the account
    /// password and finalize.  On first sign-in the password's *auth key* is
    /// also written to Supabase so the account gains a credential usable for
    /// later email+password login; on return the password is verified against
    /// the stored envelope inside [`Self::finalize_session`].
    ///
    /// The stash is *cloned*, and only cleared once everything succeeded. It used
    /// to be taken before the password was checked, so one typo threw the session
    /// away: the retry the UI was still offering answered "no pending sign-in,
    /// start again" and the only way forward was another trip through Google.
    ///
    /// The envelope-before-credential order that a first sign-in needs lives in
    /// `finalize_session`, which does the same for a migrating account.
    pub async fn complete_oauth(&self, password: String) -> Result<SyncUser, String> {
        let pending = self
            .pending_oauth
            .lock()
            .clone()
            .ok_or("This sign-in has expired. Start again with Continue with Google.")?;

        if pending.is_new {
            check_password_length(&password)?;
        }
        let keys = PasswordKeys::derive(&password, &pending.email);
        let user = self
            .finalize_session(
                pending.session,
                &pending.email,
                &keys,
                pending.device_name,
                pending.is_new,
            )
            .await?;

        *self.pending_oauth.lock() = None;
        Ok(user)
    }

    /// The stashed OAuth attempt, if the browser handshake already landed.
    /// Lets a freshly mounted UI pick up a step it may have missed.
    pub fn pending_oauth(&self) -> Option<OAuthBegin> {
        self.pending_oauth.lock().as_ref().map(|p| OAuthBegin {
            email: p.email.clone(),
            is_new: p.is_new,
        })
    }

    /// Discard a stashed OAuth session (user cancelled the password step) and
    /// stop any loopback capture still waiting on the browser.
    pub fn cancel_oauth(&self) {
        *self.pending_oauth.lock() = None;
        self.trip_oauth_cancel();
    }

    /// Signal the in-flight loopback capture, if any, to give up.
    fn trip_oauth_cancel(&self) {
        let flag = self.oauth_cancel.lock().take();
        if let Some(flag) = flag {
            flag.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// Send a Supabase password-reset email.  Restores account *access*; note
    /// that under the E2E envelope model a new password re-derives the KEK, so
    /// existing data only remains decryptable if the UMK is re-wrapped from a
    /// still-signed-in device (a future recovery path).
    pub async fn reset_password(&self, email: String) -> Result<(), String> {
        // The verifier is stored before the mail is sent, not after: if the write
        // fails there is nothing that can redeem the link, and a reset mail the
        // user cannot use is worse than an error here.
        let (verifier, challenge) = crypto::pkce_pair();
        crypto::store_reset_verifier(&verifier).await?;
        // Used verbatim. Supabase only honours a `redirect_to` that matches an
        // entry in the project's Redirect URLs allow-list exactly; anything else
        // is dropped in silence and the mail points at the Site URL instead,
        // which is how a reset breaks without a single error anywhere.
        self.supabase
            .recover(&email, &self.reset_page_url, &challenge)
            .await
    }

    /// Finish the reset the emailed link started: set the new password and keep
    /// the account's encryption key, so previously synced items still decrypt.
    ///
    /// The whole point of this path is that the password is only a *wrapping*
    /// key. Changing it means re-wrapping the same UMK, not minting a new one -
    /// and the UMK has to come from somewhere the server cannot reach. In order:
    ///
    /// 1. the UMK already in memory, if this app is signed in;
    /// 2. this machine's device wrap, which needs only the keychain key;
    /// 3. the recovery code, if one was supplied - the only source that works on a
    ///    machine which has never signed in;
    /// 4. nothing - and then the caller has to choose `start_over`, which mints a
    ///    fresh key and leaves everything synced under the old one unreadable.
    ///
    /// Ends by signing in normally with the new password, so device registration,
    /// key registration and the device wrap all run through the one path that
    /// owns them rather than a second copy here.
    pub async fn complete_password_reset(
        &self,
        code: String,
        new_password: String,
        recovery_code: Option<String>,
        device_name: String,
        start_over: bool,
    ) -> Result<SyncUser, String> {
        // Attempt two and later reuse the session attempt one obtained. Without
        // this, every retry died on a spent verifier against an already-exchanged
        // code, which made the recovery-code field and "start over" - the only two
        // ways out of a lost password - impossible to reach.
        // Cloned out of the lock, not matched on it: the None arm awaits, and a
        // guard held across an await makes the whole command future non-Send.
        let held = self.pending_reset.lock().clone();
        let session = match held {
            Some(session) => session,
            None => {
                let verifier = crypto::load_reset_verifier().ok_or(
                    "This reset link was already used, or it was sent to a different install of the app. Ask for a new one from this app.",
                )?;
                let session = self.supabase.exchange_code_pkce(&code, &verifier).await;
                // The code cannot be exchanged twice, so the verifier is spent
                // either way: keeping it would only leave a capability for a link
                // that is now dead.
                crypto::clear_reset_verifier();
                let session = session?;
                *self.pending_reset.lock() = Some(session.clone());
                session
            }
        };

        let user_id = session.user.id.clone();
        let email = session.user.email.clone();
        let access_token = session.access_token.clone();

        let http = SyncHttpClient::new(self.server_url.clone(), Arc::clone(&self.supabase), self.cert_pin);
        http.set_access_token(session.access_token, session.expires_in);
        http.set_refresh_token(session.refresh_token);
        http.set_user_id(user_id.clone());
        // Without this the device-wrap lookup below goes out with no `X-Device-Id`,
        // the backend answers 400, and a machine that is holding the key is told it
        // never held one. The id is this install's registered device from
        // `sync_state`; its absence is the honest "never signed in here" case.
        if let Some(device) = self.device_id() {
            http.set_device_id(device);
        }

        let boot = http.bootstrap(None).await?;
        let kdf_salt = B64
            .decode(&boot.kdf_salt)
            .map_err(|_| "The server sent a reply the app could not read. Try again.".to_string())?;

        // A supplied recovery code is checked first and its failure is returned:
        // the user typed something specific, and silently falling through to
        // "this device has never held your key" would hide a typo.
        check_password_length(&new_password)?;
        let (umk, fresh_key) = match recovery_code.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
            Some(recovery) => {
                let envelope = boot
                    .recovery_wrapped_umk
                    .as_deref()
                    .ok_or("This account has no recovery code. Sign in on a device you have used, or start over with a new key.")?;
                (crypto::unwrap_umk_recovery(recovery, &kdf_salt, envelope)?, false)
            }
            None => match self.recover_umk_for_reset(&user_id, &http).await {
                Some(umk) => (umk, false),
                // A key nobody holds. The envelope upload below says so
                // (`reset`), which the server accepts only from a reset-link
                // session, and the cleanup that needs the new key's proof -
                // the stale recovery envelope, the other devices - follows it.
                None if start_over => (crypto::random_key(), true),
                None => {
                    return Err(
                        "This device has never held your encryption key, so a new password cannot open what you synced before. Enter your recovery code, sign in on a device you have used, or start over with a new key."
                            .into(),
                    )
                }
            },
        };

        // Order matters. The envelope goes up first: if the password changed and
        // the re-wrap then failed, the account would have a password that opens
        // nothing - signed in, and unable to decrypt. This way a failure leaves
        // the old password working and the user can simply ask again.
        let keys = PasswordKeys::derive(&new_password, &email);
        let wrapped = crypto::wrap_umk(&crypto::derive_kek(&keys.master, &kdf_salt), &umk)?;
        http.set_umk_proof(&umk);
        http.set_wrapped_umk(wrapped, fresh_key).await?;
        if fresh_key {
            // The recovery envelope still holds the key being abandoned, so it
            // has to go: left in place it would hand a later recovery a key
            // that decrypts nothing. Clearing it is also what makes the
            // account screen ask for a fresh code.
            if let Err(e) = http.clear_recovery_wrapped_umk().await {
                log::warn!(target: "sync", "stale recovery envelope not cleared: {e}");
            }
        }
        self.supabase
            .update_password(&access_token, &keys.auth_key)
            .await?;

        let user = self.perform_login(email, new_password, device_name).await?;
        if fresh_key {
            // Every other device still holds a wrap of the old key, and every
            // one of them is a place the old password may have leaked from.
            // Their sessions end here; whoever is really at them signs in
            // with the new password.
            self.revoke_other_devices().await;
        }
        // Only now. A failure anywhere above is one the user can retry from the same
        // panel, and the retry needs this session - the link behind it is dead.
        self.pending_reset.lock().take();
        Ok(user)
    }

    /// Forget a reset that was started and not finished.
    ///
    /// Called when the reset panel closes. The held session is a live credential
    /// for the account, so it does not outlive the flow that needs it.
    pub fn cancel_password_reset(&self) {
        self.pending_reset.lock().take();
    }

    /// Change the password of the account this app is signed into.
    ///
    /// The lossless path, and the one to prefer: the UMK is already in memory, so
    /// nothing has to be recovered and nothing can be lost. Same two steps in the
    /// same order as the reset - envelope first, password second.
    ///
    /// The current password is checked against the envelope on the server before
    /// anything changes. The key in memory would do for the re-wrap alone, but
    /// then any code that reached the webview could pick a password of its own.
    pub async fn change_password(
        &self,
        current_password: String,
        new_password: String,
    ) -> Result<(), String> {
        check_password_length(&new_password)?;
        let http = self.http().ok_or("not signed in")?;
        // Refreshed first: the token is handed to Supabase directly rather than
        // through the client's own retry path, so an expired one here is a plain
        // 401 with no second attempt.
        http.ensure_fresh_access_token().await;
        let boot = http.bootstrap(None).await?;
        let access_token = http.current_access_token().ok_or("not signed in")?;
        let kdf_salt = B64
            .decode(&boot.kdf_salt)
            .map_err(|_| "The server sent a reply the app could not read. Try again.".to_string())?;

        let email = self.current_user().map(|u| u.email).ok_or("not signed in")?;
        let umk = self.verify_password_against_envelope(&current_password, &email, &boot, &kdf_salt)?;
        let keys = PasswordKeys::derive(&new_password, &email);
        let wrapped = crypto::wrap_umk(&crypto::derive_kek(&keys.master, &kdf_salt), &umk)?;
        http.set_umk_proof(&umk);
        http.set_wrapped_umk(wrapped, false).await?;
        self.supabase
            .update_password(&access_token, &keys.auth_key)
            .await?;
        Ok(())
    }

    /// Open the account's envelope with `password`, or say why not.
    ///
    /// Both envelope formats are tried, in the same order as sign-in. The key
    /// that comes out is the same one already in memory; opening the envelope
    /// is the point, the key is a by-product.
    fn verify_password_against_envelope(
        &self,
        password: &str,
        email: &str,
        boot: &crate::sync::client::BootstrapResponse,
        kdf_salt: &[u8],
    ) -> Result<Zeroizing<[u8; 32]>, String> {
        let wrapped = boot
            .wrapped_umk
            .as_deref()
            .ok_or("This account is not set up yet. Sign out and sign in again.")?;
        let keys = PasswordKeys::derive(password, email);
        let kek = crypto::derive_kek(&keys.master, kdf_salt);
        if let Ok(umk) = crypto::unwrap_umk(&kek, wrapped) {
            return Ok(umk);
        }
        let legacy = crypto::derive_legacy_kek(&keys.password, kdf_salt);
        crypto::unwrap_umk_legacy(&legacy, wrapped)
            .map_err(|_| "The current password is wrong.".to_string())
    }

    /// Revoke every device on the account except this one.
    ///
    /// Best effort and logged: a device that could not be revoked is still on
    /// the account screen, where the user can try again by hand.
    async fn revoke_other_devices(&self) {
        let Some(http) = self.http() else { return };
        let mine = http.device_id();
        let devices = match http.list_devices().await {
            Ok(devices) => devices,
            Err(e) => {
                log::warn!(target: "sync", "other devices not listed after start-over: {e}");
                return;
            }
        };
        for device in devices {
            if Some(&device.id) == mine.as_ref() {
                continue;
            }
            if let Err(e) = http.revoke_device(&device.id).await {
                log::warn!(target: "sync", "device {} not revoked after start-over: {e}", device.id);
            }
        }
    }

    /// Mint a recovery code, wrap the account's UMK under it, and store the
    /// envelope. Returns the code - the only time it exists anywhere.
    ///
    /// Generated and wrapped here rather than in the UI because this is key
    /// material: the code never crosses the boundary except as the string the
    /// user is asked to save, and the envelope is all the server ever sees.
    ///
    /// Also how regenerating works. Storing replaces the previous envelope, so
    /// the old code stops opening anything the moment this returns.
    ///
    /// Asks for the password, and for the same reason as a password change: the
    /// code it hands back opens the account from anywhere.
    pub async fn create_recovery_code(&self, password: String) -> Result<String, String> {
        let http = self.http().ok_or("not signed in")?;
        let boot = http.bootstrap(None).await?;
        let kdf_salt = B64
            .decode(&boot.kdf_salt)
            .map_err(|_| "The server sent a reply the app could not read. Try again.".to_string())?;
        let email = self.current_user().map(|u| u.email).ok_or("not signed in")?;
        let umk = self.verify_password_against_envelope(&password, &email, &boot, &kdf_salt)?;
        http.set_umk_proof(&umk);

        let code = crypto::generate_recovery_code();
        let envelope = crypto::wrap_umk_recovery(&code, &kdf_salt, &umk)?;
        // Stored before the code is handed over: a code the user saved that opens
        // nothing is worse than an error they can retry.
        http.set_recovery_wrapped_umk(envelope).await?;
        Ok(code.to_string())
    }

    /// Whether this account has a recovery code saved.
    ///
    /// `None` when there is no session to ask about, which the UI reads as "not
    /// yet known" rather than "no code" - prompting on a guess would put a
    /// blocking panel in front of an account that already has one.
    pub async fn has_recovery_code(&self) -> Option<bool> {
        let http = self.http()?;
        let boot = http.bootstrap(None).await.ok()?;
        Some(boot.recovery_wrapped_umk.is_some())
    }

    /// The UMK, from any source that does not involve the password being reset.
    ///
    /// `None` is not an error worth surfacing per source: each is expected to be
    /// absent in ordinary cases (not signed in; a machine that never registered),
    /// and the caller has one message to give either way.
    async fn recover_umk_for_reset(
        &self,
        user_id: &str,
        http: &Arc<SyncHttpClient>,
    ) -> Option<Zeroizing<[u8; 32]>> {
        // The key in memory belongs to whoever is signed in here, which is not
        // necessarily the account the reset link is for.
        let same_account = self
            .current_user()
            .map(|u| u.user_id == user_id)
            .unwrap_or(false);
        if same_account {
            if let Some(umk) = self.umk.lock().clone() {
                return Some(umk);
            }
        }
        let device_priv = crypto::load_device_private_key(user_id).ok().flatten()?;
        let wrapped = match http.get_device_wrapped_umk().await {
            Ok(crate::sync::client::DeviceWrap::Present(wrapped)) => wrapped,
            // Absent or unreachable are the same to this caller: it has other
            // sources to try, and one message for having exhausted them.
            _ => return None,
        };
        let device_pub = crypto::device_public_key(&device_priv);
        let shared = crypto::x25519_shared_secret(&device_priv, &device_pub).ok()?;
        crypto::unwrap_key(&shared, &wrapped).ok()
    }

    /// Shared post-authentication flow for login, signup and OAuth.
    ///
    /// `write_auth_key` is the caller saying Supabase does not yet hold this
    /// account's auth key, because it has no credential of ours at all (an
    /// OAuth first sign-in). An envelope found in the pre-split format
    /// adds itself to that. In both cases the envelope is settled *first* and the
    /// Supabase credential replaced *second*, so a failure between the two leaves
    /// the old way in still working and the next sign-in simply tries again.
    async fn finalize_session(
        &self,
        session: SupabaseSession,
        email: &str,
        keys: &PasswordKeys,
        device_name: String,
        write_auth_key: bool,
    ) -> Result<SyncUser, String> {
        let user_id = session.user.id.clone();
        let user_email = if session.user.email.is_empty() {
            email.to_string()
        } else {
            session.user.email.clone()
        };

        // 2. Build the authenticated backend client.
        let http = SyncHttpClient::new(self.server_url.clone(), Arc::clone(&self.supabase), self.cert_pin);
        http.set_access_token(session.access_token, session.expires_in);
        http.set_refresh_token(session.refresh_token.clone());
        http.set_user_id(user_id.clone());

        // 3. Bootstrap: fetch the KDF salt and (if the account is set up) the
        //    wrapped-UMK envelope.  The master derives only the wrapping key.
        let boot = http.bootstrap(None).await?;
        let kdf_salt = B64
            .decode(&boot.kdf_salt)
            .map_err(|_| "The server sent a reply the app could not read. Try again.".to_string())?;
        let kek = crypto::derive_kek(&keys.master, &kdf_salt);

        // 4. Establish the User Master Key (envelope model).
        //    - Returning account → unwrap the stored envelope.  A GCM auth
        //      failure here means the password is wrong; we abort before touching
        //      any device/key state.
        //    - An envelope from before the split opens only under the legacy KEK
        //      (Argon2id of the raw password). It is tried second, so a wrong
        //      password costs two derivations on such an account and one on a
        //      migrated one, and its failure is the verdict.
        //    - Brand-new account → generate a fresh random UMK, wrap it under the
        //      KEK, and upload the envelope so every future login/device can
        //      unwrap the *same* key.
        let mut envelope_is_legacy = false;
        let umk = match boot.wrapped_umk.as_deref() {
            Some(wrapped) => match crypto::unwrap_umk(&kek, wrapped) {
                Ok(umk) => umk,
                Err(wrong_password) => {
                    let legacy = crypto::derive_legacy_kek(&keys.password, &kdf_salt);
                    let umk = crypto::unwrap_umk_legacy(&legacy, wrapped)
                        .map_err(|_| wrong_password)?;
                    envelope_is_legacy = true;
                    umk
                }
            },
            None => {
                // The first envelope upload is also what registers the proof
                // of possession with the server, so the proof goes on first.
                let fresh = crypto::random_key();
                let wrapped = crypto::wrap_umk(&kek, &fresh)?;
                http.set_umk_proof(&fresh);
                http.set_wrapped_umk(wrapped, false).await?;
                fresh
            }
        };
        http.set_umk_proof(&umk);

        // 4b. Move a pre-split account over. Envelope first: a failure here is
        //     fatal to the sign-in and changes nothing server-side, so the old
        //     password keeps working. Credential second, and not fatal: the
        //     sign-in has already succeeded, and an account left with a new
        //     envelope and the old credential can reset its password.
        if envelope_is_legacy {
            http.set_wrapped_umk(crypto::wrap_umk(&kek, &umk)?, false).await?;
        }
        if envelope_is_legacy || write_auth_key {
            http.ensure_fresh_access_token().await;
            match http.current_access_token() {
                Some(token) => {
                    match self.supabase.update_password(&token, &keys.auth_key).await {
                        Ok(()) => {}
                        Err(e) => log::warn!(target: "sync", "auth key not stored with Supabase, will retry next sign-in: {e}"
                        ),
                    }
                }
                None => log::warn!(target: "sync", "auth key not stored with Supabase: no access token"),
            }
        }
        let (_identity_priv, identity_pub) = crypto::derive_identity_keypair(&umk);
        let identity_pub_b64 = B64.encode(identity_pub);

        // 5. Register this device.
        //
        //    The device keypair is the identity - its private half is in this
        //    machine's keychain and is the only thing that can decrypt this
        //    device's wrapped UMK - so keep the existing one whenever it is
        //    there. Registration is keyed on the public half server-side and
        //    returns the row that key already has, which is what stops a
        //    re-login minting a duplicate device.
        //
        //    This used to reuse a device id read from sync_state.json and
        //    verified with a `list_devices` round trip. That made the identity
        //    depend on a file in app data: lose it and the install registered
        //    afresh, orphaning the wrap it still needed. The keychain holds the
        //    key either way, so it is the better place to ask.
        let (device_priv, device_pub) = match crypto::load_device_private_key(&user_id) {
            Ok(Some(privk)) => {
                let pubk = crypto::device_public_key(&privk);
                (privk, pubk)
            }
            _ => crypto::generate_device_keypair(),
        };
        //
        //    The name is this machine's own (`device_id::local_device_name`);
        //    the label the UI passed in is only the fallback for a machine with
        //    no readable name.
        let device_id = http
            .register_device(RegisterDeviceRequest {
                device_name: device_id::local_device_name().unwrap_or(device_name),
                platform: std::env::consts::OS.to_string(),
                app_version: env!("CARGO_PKG_VERSION").to_string(),
                device_pubkey: Some(B64.encode(device_pub)),
                // A hint for grouping this machine's rows in the device list,
                // never proof: a revoked row is excluded server-side, so a
                // revoked device registering again correctly gets a new one.
                fingerprint: Some(device_id::fingerprint(&user_id).await),
            })
            .await?
            .device_id;
        http.set_device_id(device_id.clone());

        // 6. Register public keys for E2E group-key exchange.  The identity key
        //    is derived from the UMK (identical on every device).  Best-effort:
        //    a failure here only disables group sharing, not core sync.
        if let Err(e) = http
            .register_keys(client::RegisterKeysRequest {
                identity_pubkey: identity_pub_b64,
                device_pubkey: B64.encode(device_pub),
            })
            .await
        {
            log::warn!(target: "sync", "register_keys failed (group sharing disabled): {e}");
        }

        // 7. Persist secrets to the OS keychain.
        //
        // The token comes from `http`, not from `session`: steps 3-6 each make a
        // request, and any of them can hit a 401 and rotate the token underneath
        // us. Storing the value captured at step 2 would put the spent one back
        // over the live one that `refresh_access_token` already wrote, and the
        // next launch would present a dead token.
        crypto::store_device_private_key(&user_id, &device_priv).await?;
        let live_refresh = http
            .refresh_token()
            .unwrap_or_else(|| session.refresh_token.clone());
        crypto::store_refresh_token(&user_id, &live_refresh).await?;

        // 7b. Store the UMK wrapped for this device so future launches can
        //     restore the session without the password (see
        //     [`Self::try_restore_session`]). X25519 with our own public half
        //     is a valid self-shared secret, same pattern as group keys.
        //
        //     Awaited, and fatal to the login if it never lands. This upload is
        //     the only passwordless copy of the master key, and it used to be
        //     spawned: a login could report success having lost it, and from
        //     then on every launch asked for a password with nothing anywhere
        //     able to repair it. Failing the login instead is recoverable - the
        //     user retries and gets a session that is actually durable - and it
        //     is why this sits above step 8, so a login that cannot promise a
        //     passwordless next launch does not rewrite sync_state.json either.
        {
            let shared = crypto::x25519_shared_secret(&device_priv, &device_pub)?;
            let wrapped = crypto::wrap_key(&shared, &umk)
                .map_err(|e| format!("could not wrap the device key: {e}"))?;
            store_device_wrap(Arc::clone(&http), device_id.clone(), wrapped).await?;
        }

        // 8. Update persisted sync state.
        //
        // A different account than last time means the id map and the cursor
        // describe a server view this session has no claim to, so both go. Only
        // on an actual change: an empty previous id is a first sign-in, where
        // they are either empty or already this account's.
        {
            let mut state = self.sync_state.lock();
            let previous = state.user_id().to_string();
            if !previous.is_empty() && previous != user_id {
                self.id_map.lock().reset();
                self.outbox.lock().reset();
                self.pending_work.lock().reset();
                self.forget_groups();
                signed_sync::reset(&self.db);
                state.reset_for_new_account();
                // Invites and group activity are addressed to a person, so the
                // feed is the previous account's mail. It is refilled from the
                // server for whoever just signed in.
                self.app.state::<crate::state::AppState>().notifications.lock().reset();
            }
            state.set_device_id(&device_id);
            state.set_user_id(&user_id);
            // Every sign-in owes one restore sweep: the cursor only covers what
            // this device pulled, not what went missing here meanwhile.
            state.set_restore_owed(true);
        }

        // 8b. And a copy beside the credentials themselves. sync_state.json is
        //     app data - an uninstall, a reset, or a health quarantine takes it
        //     - and it holds the only pointer to a keychain that is otherwise
        //     still perfectly good, so losing it used to cost a password. Not a
        //     secret; it is here for the storage lifetime, not the protection.
        if let Err(e) = crypto::store_session_pointer(&user_id, &device_id).await {
            log::warn!(target: "sync", "session pointer not stored: {e}");
        }

        // 9. Wire in-memory state.
        let user = SyncUser {
            user_id,
            email: user_email,
            display_name: boot.display_name,
            avatar_url: boot.avatar_url,
        };
        self.mark_suspended(false);
        self.install_hooks(&http);
        // Before the session is in place, so nothing goes out in the old format.
        self.start_signed_sync(&http, &umk, &user.user_id).await?;
        *self.umk.lock() = Some(umk);
        *self.http.lock() = Some(Arc::clone(&http));
        *self.user.lock() = Some(user.clone());

        // One-shot: rebuild who-wrote-what from the server.
        //
        // Records written before bug #8 was fixed were last-write-wins, so any
        // of them may name whoever pushed last instead of the author. Keeping
        // one would now be worse than the original bug: the record is sticky, so
        // a wrong name would refuse the real author's next update as if they
        // were the impostor. Nothing local can tell a good record from a bad
        // one, so all of them go.
        //
        // Rewinding the cursor is what puts them back. Pull returns rows in
        // `server_ts` order, so the earliest row for an entry - the author's,
        // since a rival copy can only be pushed after the original exists -
        // arrives first and establishes them, and the rival is then refused.
        // Nothing else would revisit these rows: both sit below the cursor.
        if !self.sync_state.lock().data.authorship_repaired {
            let cleared = self.id_map.lock().clear_all_entry_owners();
            self.sync_state.lock().rewind_for_authorship_repair(now_ms());
            log::info!(target: "sync", "rebuilding authorship for {cleared} entries from a full pull");
        }

        // 10. Start the realtime listener.  It owns `connected` from here on —
        // setting it true at login made the status pill claim "Synced" for as
        // long as the app ran, even when the socket never came up.
        self.start_ws_listener();

        Ok(user)
    }

    /// Restore the previous session without user interaction.
    ///
    /// Requires all of: stored `user_id`/`device_id` in sync_state.json, the
    /// refresh token and device private key in the OS keychain, and a
    /// device-wrapped UMK on the server (uploaded at login, cleared on device
    /// revocation — so a revoked device cannot restore even with an intact
    /// keychain).
    ///
    /// The error tells the caller whether retrying is worth it: this runs while
    /// the app is still starting (often right after an update, before the
    /// network is back), and treating an unreachable server the same as a
    /// rejected credential is what makes a working login look like a logout.
    /// Nothing is mutated on failure either way.
    pub async fn try_restore_session(&self) -> Result<SyncUser, RestoreError> {
        if self.user.lock().is_some() {
            return self
                .current_user()
                .ok_or_else(|| RestoreError::NoSession("no session".into()));
        }

        // One restore at a time, whatever asks. See `restore_lock`: the stored
        // refresh token is single-use, so a concurrent attempt does not merely
        // duplicate work, it destroys the session.
        let _restoring = self.restore_lock.lock().await;
        // Re-checked inside the lock: whoever we queued behind may have just
        // established the session we were about to spend the token to get.
        if let Some(user) = self.current_user() {
            return Ok(user);
        }

        let (stored_user, stored_device) = {
            let s = self.sync_state.lock();
            (s.data.user_id.clone(), s.data.device_id.clone())
        };
        // Fall back to the keychain copy: sync_state.json can be lost on its own
        // while every credential survives, and that used to read as a sign-out.
        let (stored_user, stored_device) = if stored_user.is_empty() || stored_device.is_empty() {
            match crypto::load_session_pointer() {
                Ok(Some(pair)) => pair,
                Ok(None) => return Err(RestoreError::NoSession("no previous session".into())),
                // The store would not answer. Not "you were never signed in":
                // that verdict is never retried, and this one is exactly the
                // logon-time contention the retry loop exists for.
                Err(e) => {
                    return Err(RestoreError::Unavailable(format!(
                        "keychain unavailable reading the session pointer: {e}"
                    )))
                }
            }
        } else {
            (stored_user, stored_device)
        };
        // An absent entry and an unreachable store are different problems and
        // must not be collapsed. Nothing stored means the user really does have
        // to sign in. A store that would not answer usually means this launch
        // raced the OS - an in-app update relaunches the app immediately, and an
        // autostart entry runs while the user profile is still coming up - so it
        // is transient, and the retry loop gets the session back on its own.
        // Treating that as a dead credential is what made a working login look
        // like a logout, permanently, until the user retyped a password.
        let unreachable =
            |e: String| RestoreError::Unavailable(format!("keychain unavailable: {e}"));
        //
        // Absent is `NoSession`, not `Terminal`. `logout()` clears these entries
        // but leaves `user_id` in sync_state.json - deliberately, so the next
        // login can reuse this install's device row - so "signed out" and
        // "nothing stored" are the same state. Calling it `Terminal` made every
        // launch after an ordinary sign-out write "credentials rejected" to
        // crash.log, which is what sent earlier attempts at this bug off course.
        let refresh = crypto::load_refresh_token(&stored_user)
            .map_err(unreachable)?
            .ok_or_else(|| {
                RestoreError::NoSession(format!("no stored credentials for user {stored_user}"))
            })?;
        let device_priv = crypto::load_device_private_key(&stored_user)
            .map_err(unreachable)?
            .ok_or_else(|| {
                RestoreError::NoSession(format!("no stored device key for user {stored_user}"))
            })?;

        // Fresh tokens from Supabase; the refresh token rotates, so persist it.
        //
        // This rotation is the one most likely to be interrupted: it runs during
        // startup, which is exactly when a relaunch force-kills the previous
        // instance and when the user is most likely to quit again. It also
        // bypasses `refresh_lock` and `token_generation` entirely, so nothing in
        // `client.rs` can see it - hence the guard here as well as there.
        let _rotating = crate::sync::client::RotationGuard::enter();
        let session = self
            .supabase
            .refresh(&refresh)
            .await
            .map_err(RestoreError::from_auth)?;
        // The refresh token has now been spent and rotated. The replacement must
        // reach the keychain, and be readable again afterwards: if the old one
        // is left in place, the next launch presents a spent token, Supabase
        // reuse detection revokes the whole family, and the account needs a
        // password. Writing is not enough to know it landed - `set_password`
        // can report success for a value a later read does not return - so this
        // one secret is read back.
        //
        // None of those three failures may abort the restore, and this is the
        // one place where getting that wrong is unrecoverable. The rotated token
        // exists nowhere but this stack frame until `http` is built below, so
        // returning here destroys the only live credential the account has:
        // the keychain keeps the spent one, every later launch presents it, and
        // the user needs a password forever. Carrying on costs nothing - the
        // token is handed to `http` a few lines down and the session works - and
        // it degrades the *next* launch at worst. `refresh_access_token`
        // (client.rs) already handles the identical moment this way, and says
        // why in as many words.
        // The token came from this install's keychain under `stored_user`, and
        // the session it bought must be that account's: everything below scopes
        // the key wrap, the id map and the cursor by it.
        if session.user.id != stored_user {
            return Err(RestoreError::Terminal(format!(
                "stored session belongs to another account ({} is not {stored_user}), log in again",
                session.user.id
            )));
        }
        if let Err(e) = crypto::store_refresh_token(&stored_user, &session.refresh_token).await {
            note_token_at_risk("rotated refresh token not stored", &e);
        } else {
            match crypto::load_refresh_token(&stored_user) {
                Ok(Some(stored)) if stored == session.refresh_token => {}
                Ok(_) => note_token_at_risk(
                    "rotated refresh token did not survive the write",
                    "a read back did not return the value just written",
                ),
                Err(e) => note_token_at_risk("rotated refresh token unreadable", &e),
            }
        }

        let http = SyncHttpClient::with_timeout(
            self.server_url.clone(),
            Arc::clone(&self.supabase),
            RESTORE_TIMEOUT_SECS,
            self.cert_pin,
        );
        http.set_access_token(session.access_token, session.expires_in);
        http.set_refresh_token(session.refresh_token);
        http.set_user_id(stored_user.clone());
        http.set_device_id(stored_device.clone());

        // Neither needs the other's answer, so they go out together.
        let (boot, wrapped) = tokio::join!(http.bootstrap(None), http.get_device_wrapped_umk());
        let boot = boot.map_err(RestoreError::from_api_restore)?;

        // Recover the UMK from the device wrap — no password involved.
        //
        // Only an explicit `Absent` is terminal. Every other unhappy answer -
        // an unmarked 404, a 401 from a backend that could not reach Supabase,
        // a 403 from a proxy - is retryable (see `from_api_restore`), so an
        // outage or a half-finished deploy costs this attempt and not the
        // session: the keychain still holds working credentials, and the retry
        // loop uses them.
        let wrapped = match wrapped.map_err(RestoreError::from_api_restore)? {
            crate::sync::client::DeviceWrap::Present(wrapped) => wrapped,
            crate::sync::client::DeviceWrap::Absent => {
                return Err(RestoreError::Terminal(
                    "no device key wrap (revoked or never stored), log in again".into(),
                ))
            }
        };
        let device_pub = crypto::device_public_key(&device_priv);
        let shared = crypto::x25519_shared_secret(&device_priv, &device_pub)
            .map_err(RestoreError::Terminal)?;
        let umk = crypto::unwrap_key(&shared, &wrapped).map_err(RestoreError::Terminal)?;
        http.set_umk_proof(&umk);

        let user = SyncUser {
            user_id: stored_user.clone(),
            email: session.user.email.clone(),
            display_name: boot.display_name,
            avatar_url: boot.avatar_url,
        };
        // Put back whatever the fallback above stood in for, so the rest of the
        // app - which scopes the id map and the cursor by these - is not running
        // against an empty state file for the whole session.
        {
            let mut state = self.sync_state.lock();
            if state.data.user_id.is_empty() {
                state.set_user_id(&stored_user);
            }
            if state.data.device_id.is_empty() {
                state.set_device_id(&stored_device);
            }
        }

        self.mark_suspended(false);
        self.install_hooks(&http);
        // Before the session is in place, so nothing goes out in the old format.
        self.start_signed_sync(&http, &umk, &stored_user).await.map_err(RestoreError::from_api_restore)?;

        // A restore can run for minutes, and `perform_login` does not queue
        // behind `restore_lock` - deliberately, so pressing Sign in is never
        // blocked by a restore that is still waiting on a sleeping backend. That
        // leaves this window: the user signed in by hand while we were away, and
        // the three installs below would tear the two sessions into one, an
        // `http` from theirs and a `umk` from ours. Theirs is the one the user
        // is looking at, so it wins and this attempt is thrown away.
        if let Some(live) = self.current_user() {
            log::info!(target: "sync", "restore finished behind a manual sign-in; keeping the live session");
            return Ok(live);
        }

        *self.umk.lock() = Some(umk);
        *self.http.lock() = Some(Arc::clone(&http));
        *self.user.lock() = Some(user.clone());
        self.start_ws_listener();
        self.refresh_device_record(
            Arc::clone(&http),
            stored_user,
            stored_device,
            B64.encode(device_pub),
        );

        Ok(user)
    }

    /// Bring this device's row up to date with the machine it is running on.
    ///
    /// A restore skips registration, so a row's name and app version are only
    /// as fresh as the last password sign-in - and a row registered by a build
    /// that named every device "Orange CP - Win32" would keep that name for as
    /// long as the session lasted. Registering again under the same device key
    /// returns the same row with its name, platform and version rewritten; the
    /// server never mints a second row for a key it already has.
    ///
    /// Best-effort and off the restore path: a failure costs a stale label,
    /// nothing else. Skipped when the machine has no readable name, since
    /// there is nothing better to write than what is there.
    fn refresh_device_record(
        &self,
        http: Arc<SyncHttpClient>,
        user_id: String,
        device_id: String,
        device_pub_b64: String,
    ) {
        let Some(device_name) = device_id::local_device_name() else {
            return;
        };
        tauri::async_runtime::spawn(async move {
            let req = RegisterDeviceRequest {
                device_name,
                platform: std::env::consts::OS.to_string(),
                app_version: env!("CARGO_PKG_VERSION").to_string(),
                device_pubkey: Some(device_pub_b64),
                fingerprint: Some(device_id::fingerprint(&user_id).await),
            };
            match http.register_device(req).await {
                Ok(res) if res.device_id != device_id => log::warn!(
                    target: "sync",
                    "device refresh answered with another row ({}, stored {device_id}); leaving the stored one",
                    res.device_id
                ),
                Ok(_) => {}
                Err(e) => log::warn!(target: "sync", "device refresh failed (name may be stale): {e}"),
            }
        });
    }

    /// Point the HTTP client's hooks at [`Self::end_session_revoked`] and
    /// [`Self::suspend`].
    ///
    /// Through the app handle rather than an `Arc<Self>`, because the session
    /// setup paths hold a plain `&self`.
    fn install_hooks(&self, http: &Arc<SyncHttpClient>) {
        self.signing_out.store(false, Ordering::SeqCst);
        let app = self.app.clone();
        http.set_suspended_hook(Arc::new(move |why| {
            let sync = app.state::<crate::state::AppState>().sync_client.lock().clone();
            if let Some(sync) = sync {
                match why {
                    None => sync.suspend(),
                    Some(message) => sync.stop_syncing(message),
                }
            }
        }));
        let app = self.app.clone();
        http.set_revoked_hook(Arc::new(move || {
            let sync = app.state::<crate::state::AppState>().sync_client.lock().clone();
            if let Some(sync) = sync {
                sync.end_session_revoked();
            }
        }));
    }

    /// This install's device row was revoked from another device: forget the
    /// session and say so.
    ///
    /// Reached from inside an HTTP retry or the socket's own task, so the
    /// teardown runs on a thread of its own rather than under whichever locks
    /// the caller holds.
    pub(crate) fn end_session_revoked(self: &Arc<Self>) {
        if self.signing_out.load(Ordering::SeqCst) {
            return;
        }
        let me = Arc::clone(self);
        std::thread::spawn(move || {
            log::warn!(target: "sync", "this device was revoked; signing out");
            me.logout();
            let _ = me.app.emit("sync:device-revoked", serde_json::Value::Null);
        });
    }

    /// The server suspended or closed this account: stop asking it for anything.
    ///
    /// The session, the history and the outbox all stay. The account can be
    /// restored, and then everything goes on from here.
    pub(crate) fn suspend(&self) {
        if !self.mark_suspended(true) {
            return;
        }
        log::warn!(target: "sync", "the account is suspended; syncing stopped");
        self.halt();
    }

    /// Syncing cannot go on, for a reason the user has to read. Like a
    /// suspension, except that only a restart or a new sign-in tries again.
    pub(crate) fn stop_syncing(&self, message: &'static str) {
        {
            let mut status = self.status.lock();
            if status.stopped.is_some() {
                return;
            }
            status.stopped = Some(message.into());
        }
        log::warn!(target: "sync", "syncing stopped: {message}");
        self.suspended.store(true, std::sync::atomic::Ordering::SeqCst);
        self.halt();
    }

    fn halt(&self) {
        self.receipts.clear();
        self.set_connected(false);
        self.stop_ws_listener();
    }

    /// Returns whether that was news.
    fn mark_suspended(&self, on: bool) -> bool {
        let mut status = self.status.lock();
        status.suspended = on;
        status.stopped = None;
        self.suspended.swap(on, std::sync::atomic::Ordering::SeqCst) != on
    }

    /// Why nothing syncs, while nothing does.
    fn halted(&self) -> Option<String> {
        let stopped = self.status.lock().stopped.clone();
        self.is_suspended().then(|| stopped.unwrap_or_else(|| client::SUSPENDED_MESSAGE.into()))
    }

    pub fn is_suspended(&self) -> bool {
        self.suspended.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Ask once whether a suspended account is back, and go on if it is. Run
    /// when the user asks for a sync, and now and then from the reminder sweep:
    /// nothing else talks to the server meanwhile.
    pub async fn check_suspension(&self) {
        if !self.is_suspended() || self.status.lock().stopped.is_some() {
            return;
        }
        let Some(http) = self.http() else { return };
        if http.account().await.is_ok() {
            log::info!(target: "sync", "the account is back; syncing again");
            self.mark_suspended(false);
            self.start_ws_listener();
        }
    }

    /// Whether this install has anything to restore from, answered without a
    /// single network call.
    ///
    /// The startup command needs this before it can say anything useful, and it
    /// has to be able to say it *immediately*. "Nothing is stored" is a real
    /// sign-out and the password field is the right thing to draw; "something is
    /// stored" means the session is on its way and drawing that field is what
    /// makes a user sign in again over a session that was fine.
    ///
    /// A store that will not answer counts as yes. Guessing wrong that way costs
    /// a "Reconnecting" card that turns into the sign-in form a few seconds
    /// later; guessing wrong the other way is the bug this exists to fix.
    pub fn has_stored_session(&self) -> bool {
        let stored_user = self.sync_state.lock().data.user_id.clone();
        let user = if stored_user.is_empty() {
            match crypto::load_session_pointer() {
                Ok(Some((user, _))) => user,
                Ok(None) => return false,
                Err(_) => return true,
            }
        } else {
            stored_user
        };
        match crypto::load_refresh_token(&user) {
            Ok(Some(_)) => true,
            Ok(None) => false,
            Err(_) => true,
        }
    }

    /// Run the startup restore in the background, reporting through the same two
    /// events the retry loop uses.
    ///
    /// Deliberately not awaited by the command that starts it. A restore can
    /// take minutes in the ordinary case - a backend that spins down when idle,
    /// a network still coming up after a reboot, three timeouts and two
    /// transport retries stacked end to end - and for every second of it the
    /// account screen had no way to know a restore was even running, so it drew
    /// "Welcome back" and a password field over a live session. Users signed in,
    /// which minted a second session and abandoned a perfectly good refresh
    /// token. That is the shape of this whole bug: nothing was ever rejected,
    /// the app just did not wait to be told.
    pub fn spawn_session_restore(self: Arc<Self>) {
        let handle = self.handle.clone();
        handle.spawn(async move {
            match self.try_restore_session().await {
                Ok(user) => {
                    Arc::clone(&self).trigger_initial_sync();
                    let _ = self.app.emit("sync:session-restored", &user);
                }
                Err(e) if e.is_transient() => {
                    // The credentials are good and only the server is out of
                    // reach - very common right after an update, when the app
                    // autostarts before the network is back.
                    log::warn!(target: "sync", "session restore deferred, will retry: {e}");
                    self.note_restore_suspended(&e);
                    Arc::clone(&self).spawn_session_restore_retry();
                }
                Err(e) => {
                    // We only got here because `has_stored_session` said there
                    // was something to restore, so every non-transient answer is
                    // a real sign-out and worth recording. This is the line that
                    // says why, on a build that prints nowhere.
                    log::warn!(target: "sync", "session restore refused: {e}");
                    crate::health::note("sync restore: refused", e.message());
                    self.forget_groups_if_signed_out();
                    let _ = self.app.emit("sync:restore-gave-up", serde_json::Value::Null);
                }
            }
        });
    }

    /// Say on screen why a restore is waiting, when it is for a suspension.
    fn note_restore_suspended(&self, e: &RestoreError) {
        if matches!(e, RestoreError::TooOld) {
            return self.stop_syncing(client::TOO_OLD_MESSAGE);
        }
        if self.mark_suspended(matches!(e, RestoreError::Suspended)) {
            let _ = self.app.emit("sync:status-changed", serde_json::json!({ "connected": false }));
        }
    }

    /// Keep retrying a session restore that failed for a transient reason,
    /// backing off up to a minute between attempts and continuing for as long
    /// as the failures stay transient.
    ///
    /// This is what stops "the app was launched before the network came back"
    /// from reading as a logout: the stored credentials were fine all along, so
    /// the session comes back on its own instead of waiting for the user to
    /// retype a password. Emits `sync:session-restored` on success, the same
    /// event the immediate path uses, so the UI needs no special case.
    ///
    /// At most one loop runs at a time, and it stops as soon as a session
    /// exists — including one the user established by logging in manually.
    pub fn spawn_session_restore_retry(self: Arc<Self>) {
        use std::sync::atomic::Ordering;
        if self
            .restore_retrying
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return; // a loop is already running
        }

        let handle = self.handle.clone();
        handle.spawn(async move {
            let mut attempt = 0usize;
            // Counted apart from `attempt`, so a long network outage does not
            // spend a capped class's budget. Reset when an unbounded class
            // answers instead, since that is evidence the earlier fault cleared.
            let mut capped = 0usize;
            loop {
                let delay = if self.is_suspended() {
                    SUSPENDED_RETRY_SECS
                } else {
                    RESTORE_RETRY_BACKOFF_SECS[attempt.min(RESTORE_RETRY_BACKOFF_SECS.len() - 1)]
                };
                tokio::time::sleep(Duration::from_secs(delay)).await;
                attempt += 1;

                // The user may have signed in by hand while we were asleep.
                if self.user.lock().is_some() {
                    break;
                }

                match self.try_restore_session().await {
                    Ok(user) => {
                        log::info!(target: "sync", "session restored after {attempt} retries");
                        Arc::clone(&self).trigger_initial_sync();
                        let _ = self.app.emit("sync:session-restored", &user);
                        break;
                    }
                    Err(e) => {
                        // A capped class is one that will not fix itself: a
                        // launch can outrun the credential store, but a store
                        // that is simply broken would otherwise be polled for the
                        // life of the process, never telling the user, and
                        // pinning the client (and its runtime) alive through the
                        // `Arc` this task holds.
                        let budget = e.retry();
                        capped = match budget {
                            Retry::Capped(_) => capped + 1,
                            Retry::Unbounded => 0,
                            Retry::No => capped,
                        };
                        let done = match budget {
                            Retry::No => true,
                            Retry::Capped(limit) => capped >= limit,
                            Retry::Unbounded => false,
                        };
                        if !done {
                            log::warn!(target: "sync", "session restore retry {attempt} failed: {e}");
                            self.note_restore_suspended(&e);
                            continue;
                        }
                        // Recorded durably: a release build is a Windows GUI
                        // binary, so nothing printed here reaches a user machine,
                        // and this is the one line that says why they were
                        // signed out.
                        log::warn!(target: "sync", "session restore gave up: {e}");
                        crate::health::note(
                            "sync restore: gave up",
                            &format!("after {attempt} retries: {e}"),
                        );
                        self.forget_groups_if_signed_out();
                        // The Account screen is showing "reconnecting" on the
                        // strength of this loop. Say when it stops, or that is
                        // where the screen stays and the user is left with no
                        // way to sign in.
                        let _ = self.app.emit("sync:restore-gave-up", serde_json::Value::Null);
                        break;
                    }
                }
            }
            self.restore_retrying.store(false, Ordering::SeqCst);
        });
    }

    /// The user signs out: take this device off the account, then forget the
    /// session. Signing out never waits long for a server that does not answer.
    pub async fn sign_out(&self) {
        self.remove_this_device().await;
        self.logout();
    }

    /// Remove this device's row from the account. Signing out deletes the key
    /// the row is known by, so the next sign-in could only add another one.
    async fn remove_this_device(&self) {
        let Some(http) = self.http().filter(|h| h.is_authenticated()) else { return };
        let Some(device) = http.device_id() else { return };
        self.signing_out.store(true, Ordering::SeqCst);
        self.stop_ws_listener();
        match tokio::time::timeout(SIGN_OUT_WAIT, http.revoke_device(&device)).await {
            Ok(Ok(())) => {}
            Ok(Err(e)) => log::warn!(target: "sync", "this device stays in the account's list: {e}"),
            Err(_) => log::warn!(target: "sync", "this device stays in the account's list: no answer"),
        }
    }

    /// Clear all in-memory state and delete keychain entries.
    pub fn logout(&self) {
        // UMK is zeroed by Zeroizing::drop
        *self.umk.lock() = None;

        // What it saved goes too: the next sign-in reads the account again.
        if self.signed.lock().take().is_some() {
            signed_sync::reset(&self.db);
        }

        // Before the keyrings, so a push that is still running holds instead
        // of reading every group as one we left.
        *self.joined.lock() = None;

        // Group keyrings are key material like the UMK — scrub, then drop.
        {
            use zeroize::Zeroize;
            let mut keyrings = self.group_keys.lock();
            for ring in keyrings.values_mut() {
                for key in ring.iter_mut() {
                    key.zeroize();
                }
            }
            keyrings.clear();
        }
        self.forget_groups();

        let user_id = self
            .user
            .lock()
            .as_ref()
            .map(|u| u.user_id.clone())
            .unwrap_or_default();
        if !user_id.is_empty() {
            crypto::delete_keychain_entries(&user_id);
        }
        // The pointer outlives sync_state.json by design, so it has to be
        // cleared explicitly - otherwise the next launch tries to restore the
        // account the user just deliberately left.
        crypto::clear_session_pointer();

        // Half-finished sign-ins are live credentials too.
        self.pending_reset.lock().take();
        self.pending_oauth.lock().take();
        crypto::clear_reset_verifier();

        let http = self.http.lock().take();
        if let Some(http) = http {
            // Told to Supabase as well, so the refresh token family dies with
            // the session instead of staying valid until it expires.
            if let Some(token) = http.current_access_token() {
                let supabase = Arc::clone(&self.supabase);
                tauri::async_runtime::spawn(async move {
                    if let Err(e) = supabase.sign_out(&token).await {
                        log::warn!(target: "sync", "supabase sign-out: {e}");
                    }
                });
            }
            http.logout();
        }

        *self.user.lock() = None;
        self.stop_ws_listener();
        self.receipts.clear();
        self.mark_suspended(false);
        {
            let mut status = self.status.lock();
            status.connected = false;
            status.plan = None;
        }
        // Distinct from `status-changed { connected: false }`, which means "signed
        // in but the socket is down". Without it the sidebar kept whatever the
        // connection last was and read "Connected" while signed out.
        let _ = self.app.emit("sync:signed-out", serde_json::Value::Null);
    }

    // ── WS management ─────────────────────────────────────────────

    /// Record whether the realtime socket is up.  Called by the WS listener on
    /// every connect and drop — it is the only writer, so the status pill and
    /// the actual connection can no longer disagree.
    pub(crate) fn set_connected(&self, connected: bool) {
        let was = std::mem::replace(&mut self.status.lock().connected, connected);
        let mut stats = self.ws_stats.lock();
        let now = now_ms();
        if connected && !was {
            stats.connections += 1;
            stats.connected_since = Some(now);
        } else if !connected && was {
            stats.connected_since = None;
            stats.last_disconnect = Some(now);
        }
    }

    /// A copy of the socket's history this run.
    pub fn ws_stats(&self) -> WsStats {
        self.ws_stats.lock().clone()
    }

    /// The pull cursor: the server timestamp the next delta pull starts from.
    pub fn cursor(&self) -> Option<u64> {
        self.sync_state.lock().data.last_server_ts
    }

    /// Entry keys with a push running right now.
    pub fn in_flight_count(&self) -> usize {
        self.in_flight.lock().len()
    }

    /// Uploads and downloads recorded as started and not finished.
    pub fn pending_work_count(&self) -> usize {
        self.pending_work.lock().keys().len()
    }

    pub fn cert_pin(&self) -> Option<[u8; 32]> {
        self.cert_pin
    }

    fn start_ws_listener(&self) {
        if self.is_suspended() {
            return;
        }
        let current = self.http.lock().clone();
        let http = match current {
            Some(h) => h,
            None => return,
        };
        let listener = WsListener::new(self.app.clone(), http);
        listener.clone().connect(&self.handle);
        *self.ws_listener.lock() = Some(listener);
        // Sign-in and session restore both end here. Every settings sync
        // starts with a pull, so the account's values land before any push.
        self.schedule_settings_sync();
    }

    /// Drop the live connection and open a new one now, skipping whatever is
    /// left of the reconnect backoff (up to a minute). For the offline bar's
    /// Retry. `false` when signed out: there is nothing to connect to.
    pub fn reconnect_now(&self) -> bool {
        if self.http.lock().is_none() {
            return false;
        }
        if self.is_suspended() {
            return true; // the next check brings the connection back
        }
        self.stop_ws_listener();
        self.start_ws_listener();
        true
    }

    fn stop_ws_listener(&self) {
        let listener = self.ws_listener.lock().take();
        if let Some(listener) = listener {
            listener.disconnect();
        }
        let _ = self
            .app
            .emit("sync:status-changed", serde_json::json!({ "connected": false }));
    }

    // ── Settings sync debounce ────────────────────────────────────

    /// Schedule a settings sync (pull, merge, push) 2 seconds from now.
    /// Repeated calls within the 2-second window reset the timer.  Thread-safe
    /// — can be called from any sync command handler.
    pub fn schedule_settings_sync(&self) {
        *self.settings_push_at.lock() = Some(Instant::now());
        self.settings_notify.notify_one();
    }

    /// The roaming settings as of this device's last settings sync.
    pub(crate) fn settings_base(&self) -> Option<serde_json::Map<String, serde_json::Value>> {
        self.sync_state.lock().data.settings_base.clone()
    }

    pub(crate) fn set_settings_base(&self, base: serde_json::Map<String, serde_json::Value>) {
        self.sync_state.lock().set_settings_base(base);
    }

    // ── Entry sync hooks ──────────────────────────────────────────
    //
    // These are called from sync clipboard / notes command handlers.
    // They are synchronous from the caller's perspective; the actual
    // HTTP work is spawned onto the background runtime.

    pub fn on_new_clipboard_entry(&self, entry: ClipboardEntry) {
        let key = format!("clipboard:{}", entry.id);
        // Off the store, not the caller's copy: autosave has added its label.
        let labels = {
            let state = self.app.state::<crate::state::AppState>();
            let history = state.history.lock();
            history.find(&entry.id).map_or(entry.labels, |e| e.labels.clone())
        };
        *self.fresh_capture.lock() = Some(entry.id);
        self.apply_send_rules(&key, &labels, entry.kind.label(), SendFilter::includes_clipboard);
        self.queue_push(&key, PushOrigin::Automatic, false, self.captured(&key));
    }

    /// Labels set in the copy popup, on the entry it opened for. The popup is
    /// part of making that entry, so its labels count for the send rules too.
    /// On any other entry this is an ordinary edit, which rules never look at.
    pub fn on_capture_labels(&self, entry: ClipboardEntry) {
        if self.fresh_capture.lock().as_deref() == Some(entry.id.as_str()) {
            let key = format!("clipboard:{}", entry.id);
            self.apply_send_rules(&key, &entry.labels, entry.kind.label(), SendFilter::includes_clipboard);
        }
        self.on_update_clipboard_entry(entry);
    }

    /// Log a new item, and return the trace id its first push will carry.
    fn captured(&self, key: &str) -> uuid::Uuid {
        let trace = uuid::Uuid::new_v4();
        if self.umk.lock().is_some() {
            trace::step(Step::Captured, trace, key, Action::Upsert, None);
        }
        trace
    }

    /// "Upload to cloud" on an item the user picked, as opposed to one that has
    /// just been captured. Goes out even in manual mode - see [`PushOrigin`].
    pub fn on_manual_push_clipboard_entry(&self, entry: ClipboardEntry) {
        self.queue_upsert(&format!("clipboard:{}", entry.id), PushOrigin::UserInitiated);
    }

    pub fn on_update_clipboard_entry(&self, entry: ClipboardEntry) {
        self.queue_upsert(&format!("clipboard:{}", entry.id), PushOrigin::Automatic);
    }

    /// The user removed these items. An item another member wrote is dropped
    /// from this device and leaves a placeholder in the group; its tombstone
    /// reaches only this account's devices, because the row belongs to its
    /// author.
    ///
    /// Each `Option<u64>` is the item's own timestamp, which the caller has to
    /// read before it drops the copy - by the time this runs there is nothing
    /// local left to read it from, and the placeholder would then sort by the
    /// removal instead of by the item it stands for.
    pub fn delete_entries(&self, entry_type: EntryType, items: Vec<(String, Option<u64>)>) {
        self.spawn_deletes(entry_type, RemovalScope::ThisItem, items);
    }

    /// A sweep over everything this account has on the server, keeping the
    /// local copies.
    ///
    /// Separate from [`Self::delete_entries`] so the scope is part of the call
    /// rather than something the caller had to remember to filter for: an item
    /// another member wrote is not this account's to remove, and
    /// [`Self::spawn_deletes`] refuses to touch one under this scope even if a
    /// caller puts it in the list.
    pub fn unpush_owned(&self, entry_type: EntryType, ids: Vec<String>) {
        // No timestamps needed: this scope leaves the local copy alone, so it
        // is still there to be read.
        let items = ids.into_iter().map(|id| (id, None)).collect();
        self.spawn_deletes(entry_type, RemovalScope::OwnedOnly, items);
    }

    pub fn on_new_note(&self, note: Note) {
        let key = format!("note:{}", note.id);
        self.apply_send_rules(&key, &note.labels, "note", SendFilter::includes_notes);
        self.queue_push(&key, PushOrigin::Automatic, false, self.captured(&key));
    }

    pub fn on_update_note(&self, note: Note) {
        self.queue_upsert(&format!("note:{}", note.id), PushOrigin::Automatic);
    }

    /// "Upload to cloud" on a note the user picked, as opposed to a note that
    /// has just been written.
    pub fn on_manual_push_note(&self, note: Note) {
        self.queue_upsert(&format!("note:{}", note.id), PushOrigin::UserInitiated);
    }

    /// The user picked exactly these groups for an item. The record is written
    /// first and the push reads it: added groups gain a wrapped key, removed
    /// ones lose theirs, and one whose key has not arrived waits for it.
    pub fn choose_shares(&self, key: &str, group_ids: &[String]) {
        let taken_out =
            self.id_map.lock().choose_shares(key, group_ids, |s| self.has_group_key(s));
        // Each of those keeps a placeholder, so the feed there says the item was
        // pulled back rather than losing the row without a word.
        if !taken_out.is_empty() {
            self.mark_unshared(key, taken_out);
        }
        self.queue_push(key, PushOrigin::Automatic, true, uuid::Uuid::new_v4());
    }

    // ── Sending ───────────────────────────────────────────────────

    /// Send rules look at an item once, here, as it is created on this device.
    /// What they decide is recorded, and from then on only the user changes it:
    /// an edit never shares an item, and an item taken out stays out.
    fn apply_send_rules(&self, key: &str, labels: &[String], kind: &str, want: fn(&SendFilter) -> bool) {
        // Send rules never share a secret; only a share the user made by hand
        // does.
        if self.umk.lock().is_none() || crate::clipboard::secret::is_secret_labels(labels) {
            return;
        }
        let targets: Vec<String> = {
            let joined = self.joined.lock().clone();
            self.send_filters
                .lock()
                .iter()
                .filter(|(sid, f)| {
                    f.enabled
                        && want(f)
                        && (f.kinds.is_empty() || f.kinds.iter().any(|k| k == kind))
                        && (f.labels.is_empty() || f.labels.iter().any(|g| labels.contains(g)))
                        && joined.as_ref().is_none_or(|j| j.contains(*sid))
                })
                .map(|(sid, _)| sid.clone())
                .collect()
        };
        if !targets.is_empty() {
            self.id_map.lock().share_by_rule(key, &targets, |s| self.has_group_key(s));
        }
    }

    fn queue_upsert(&self, key: &str, origin: PushOrigin) {
        self.queue_push(key, origin, false, uuid::Uuid::new_v4());
    }

    /// Note that this item needs sending, and send it if nothing is sending it
    /// already. `groups_chosen` says its groups were picked just now.
    fn queue_push(&self, key: &str, origin: PushOrigin, groups_chosen: bool, trace: uuid::Uuid) {
        // Not logged in, or someone else wrote it. Rows are keyed by owner, so
        // pushing a received item would not update theirs - it would insert a
        // second row under the same client_id and hand every member a rival copy.
        if self.umk.lock().is_none() || self.is_remote_key(key) {
            return;
        }
        if self.skips_automatic_push(origin, key) {
            return;
        }
        {
            let mut id_map = self.id_map.lock();
            let mut outbox = self.outbox.lock();
            // Removed from the cloud and wanted there again before the removal
            // went out. The removal took it out of its groups too, so sending it
            // now must not put it back into them.
            if outbox.is_delete(key) && !groups_chosen {
                id_map.end_shares(key);
            }
            outbox.enqueue_as(key, Action::Upsert, now_ms(), trace);
        }
        trace::step(Step::Queued, trace, key, Action::Upsert, None);
        emit_queued(&self.app, key);
        self.send(key);
    }

    /// Start sending what the outbox holds for `key`. `None` when a task for it
    /// is already running, which picks up any newer version itself, or when
    /// nothing may start: signed out, or the app is quitting.
    fn send(&self, key: &str) -> Option<tokio::task::JoinHandle<()>> {
        if self.quitting.load(std::sync::atomic::Ordering::SeqCst) || self.is_suspended() {
            return None;
        }
        let umk = self.umk.lock().clone()?;
        let ctx = self.push_ctx(umk);
        let flight = InFlightGuard::claim(&self.in_flight, key, &self.app)?;
        Some(self.handle.spawn(send_entry(ctx, key.to_string(), flight)))
    }

    /// Clone the shared handles a spawned task needs.
    fn push_ctx(&self, umk: Zeroizing<[u8; 32]>) -> PushCtx {
        PushCtx {
            http: self.http.lock().clone(),
            signed: self.signed(),
            umk,
            outbox: Arc::clone(&self.outbox),
            id_map: Arc::clone(&self.id_map),
            group_keys: Arc::clone(&self.group_keys),
            joined: Arc::clone(&self.joined),
            status: Arc::clone(&self.status),
            app: self.app.clone(),
            uploads: Arc::clone(&self.uploads),
            memory: Arc::clone(&self.memory),
            limits: Arc::clone(&self.limits),
            suspended: Arc::clone(&self.suspended),
            budget: Arc::clone(&self.blob_budget),
            in_flight: Arc::clone(&self.in_flight),
            quitting: Arc::clone(&self.quitting),
        }
    }

    /// Whether manual mode drops this push on the floor.
    ///
    /// Manual mode makes no push of its own: an item reaches the cloud when the
    /// user picks it, from the item menu or the bulk bar, and not before. It is
    /// not queued in the meantime - a queue implies it is on its way, which is
    /// what left every capture sitting on "waiting to upload" with only a
    /// hidden bulk upload behind the Sync button to clear it.
    ///
    /// Three things are still not the app acting on its own, and go out anyway:
    ///
    /// - Anything addressed to a group. Someone is publishing it to other
    ///   people, and holding it would leave them looking at a group that
    ///   silently lost an item. A group whose key has not arrived cannot be
    ///   sent to yet, so it does not count until then.
    /// - A change to an item already in the outbox, which is going out anyway.
    /// - An edit to an item already on the server. The choice to publish that
    ///   one was made when it was uploaded; skipping the edit would leave the
    ///   server holding an older pin, label set or note body while the card
    ///   still reads "Synced" - a badge that says up to date about a copy that
    ///   is not.
    fn skips_automatic_push(&self, origin: PushOrigin, key: &str) -> bool {
        if origin != PushOrigin::Automatic || *self.sync_mode.lock() != SyncMode::Manual {
            return false;
        }
        let (on_server, shares) = {
            let id_map = self.id_map.lock();
            (id_map.get_server_id(key).is_some(), id_map.share_states(key))
        };
        let addressed = shares.iter().any(|(sid, state)| match state {
            ShareState::Shared => true,
            ShareState::Waiting => self.has_group_key(sid),
            ShareState::Removed => false,
        });
        !on_server && !addressed && self.outbox.lock().ticket(key).is_none()
    }

    /// Remove a batch of entries: markers first, then every deletion into the
    /// outbox in one write, then one task per tombstone.
    fn spawn_deletes(
        &self,
        entry_type: EntryType,
        scope: RemovalScope,
        items: Vec<(String, Option<u64>)>,
    ) {
        let type_str = entry_type.as_str();
        // Gone from here, so a restore sweep must not bring any of it back. All
        // of the batch at once, before the per-item work below: the copies are
        // already out of the store, and a sweep page landing while a large
        // Clear all works through its id_map writes would otherwise re-add the
        // items not reached yet. Not for OwnedOnly, whose local copies stay.
        if scope == RemovalScope::ThisItem {
            let now = Instant::now();
            let mut removed = self.removed_this_run.lock();
            for (client_id, _) in &items {
                removed.insert(format!("{type_str}:{client_id}"), now);
            }
        }
        let mut keys = Vec::with_capacity(items.len());
        for (client_id, entry_ts) in items {
            let map_key = format!("{type_str}:{client_id}");
            let (group_ids, is_remote, owner_id) = {
                let map = self.id_map.lock();
                (
                    map.shares_for(&map_key),
                    map.is_remote(&map_key),
                    map.owner_of(&map_key),
                )
            };

            // An account-wide action has no business here at all. Rows are keyed
            // by owner, so this account has no server copy of someone else's item
            // to take down - the only thing a sweep could do is drop the local
            // copy, which is not what "remove my things from the cloud" asks for
            // and is not something the user chose for this item. Refusing at the
            // sink means a caller that builds its list wrongly does nothing,
            // instead of quietly taking items away; `owned_keys` is how the list
            // should be built, and this is the backstop for when it is not.
            if scope == RemovalScope::OwnedOnly && is_remote {
                debug_assert!(
                    false,
                    "account-wide removal reached {map_key}, which another member wrote"
                );
                continue;
            }

            // A removal in a group leaves a placeholder, so the item does not just
            // disappear from under the other members.
            if !group_ids.is_empty() {
                // Whatever the caller read before it dropped the copy, else the
                // copy itself - the scopes that keep it leave it there to be read.
                let entry_ts = entry_ts.or_else(|| self.local_entry_ts(type_str, &client_id));
                self.id_map.lock().mark_deleted(
                    &map_key,
                    crate::sync::id_map::DeletedMarker {
                        group_ids: group_ids.clone(),
                        owner_id,
                        deleted_at: now_ms(),
                        by_author: !is_remote,
                        content_gone: true,
                        local_only: is_remote,
                        entry_ts,
                        removed_by: self.self_user_id(),
                        earlier: Vec::new(),
                    },
                );
            }

            // Someone else wrote this one. Deleting it is "remove from my devices"
            // for a received item: it must reach this account's other devices, but
            // never the group. So forget our copy and fall through to push a
            // tombstone under OUR account with NO group ids (the record of its
            // groups goes with the copy). Rows are keyed by
            // (user_id, client_id, entry_type), so this inserts a row we own — it
            // never touches the author's — and the server fans it out on
            // `user:{id}` only. Our devices drop their copy while every member
            // keeps theirs; our other devices accept it through the self-hide path
            // in `merge_pulled`. The local_only marker written above is what stops
            // the author's live row handing it straight back on the next pull.
            //
            // Authorship is kept: `forget_received_copy` drops the copy but not the
            // record of who wrote it, so the entry can never be mistaken later for
            // an unsynced local one and published under this account.
            if is_remote {
                self.id_map.lock().forget_received_copy(&map_key);
            }
            keys.push(map_key);
        }
        if keys.is_empty() {
            return;
        }

        {
            // What this removal means, written down with the deletion itself.
            //
            // A tombstone is the only wire shape a removal has, so "take it off
            // the server, keep it here" and "delete it everywhere" are the same
            // message and come back indistinguishable. The intent has to be
            // recorded on the device that had it. Under one lock with the
            // outbox row, so a push of the same item that is answered right now
            // cannot land in between and clear it (see `settle_upsert`).
            let mut id_map = self.id_map.lock();
            for key in &keys {
                match scope {
                    RemovalScope::OwnedOnly => id_map.mark_unpushed(key),
                    // A real deletion. Clears any earlier "keep it here" so the
                    // entry is deletable again after having been unpushed.
                    RemovalScope::ThisItem => id_map.clear_unpushed(key),
                }
            }
            // Write-ahead: every deletion is in the outbox before the first
            // tombstone leaves, in one write. A quit mid fan-out then sends the
            // rest on the next flush, instead of leaving rows on the server that
            // read as missing here and come back in a restore.
            self.outbox.lock().enqueue_many(
                keys.iter().map(String::as_str),
                Action::Delete,
                now_ms(),
            );
        }
        let queued: Vec<_> = {
            let outbox = self.outbox.lock();
            keys.iter().filter_map(|k| Some((k, outbox.ticket(k)?.trace))).collect()
        };
        for (key, trace) in queued {
            trace::step(Step::Queued, trace, key, Action::Delete, None);
        }
        // Sent in every mode, manual included: a removal is something the user
        // did, from the item menu or the bulk bar, so it is never the app
        // acting on its own. Offline or signed out, the row waits for a flush.
        for key in &keys {
            self.send(key);
        }
    }

    // ── Pull merge ────────────────────────────────────────────────

    /// Decrypt a batch of pulled entries and merge them into the local stores.
    ///
    /// Writes **directly** to the history / notes stores (never through the
    /// command hooks) so a merge never echoes back as a new push.  Tombstones
    /// remove the local entry; live entries upsert by id (which is the shared
    /// `client_id`).
    ///
    /// `src` says where the rows came from. `Live` (WebSocket delivery) gates
    /// two behaviors: manual mode skips live *personal* entries (the cursor
    /// only advances on pull, so Sync now picks them up),
    /// and auto-copy fires only for live group entries - never for a pull or a
    /// sweep. `Sweep` merges only rows missing here; see [`MergeSource`].
    pub(crate) fn merge_pulled(
        &self,
        entries: &[crate::sync::client::PulledEntry],
        src: MergeSource<'_>,
    ) -> RestoreOutcome {
        use std::sync::atomic::Ordering;
        let live = matches!(src, MergeSource::Live);
        let keep_out = match src {
            MergeSource::Sweep(k) => Some(k),
            _ => None,
        };
        let mut out = RestoreOutcome::default();
        let Some(umk) = self.umk_clone() else {
            return out;
        };
        let state = self.app.state::<crate::state::AppState>();
        let my_device = self.sync_state.lock().data.device_id.clone();
        // Manual holds personal entries back from live application; Sync now
        // fetches them.
        let hold_personal = *self.sync_mode.lock() == SyncMode::Manual;

        let mut clip_changed = false;
        let mut notes_changed = false;
        // Copies kept of notes that were rewritten on both sides.
        let mut spares: Vec<String> = Vec::new();
        // Keys with a removal queued or in flight, read once and only if needed.
        let mut removing: Option<HashSet<String>> = None;

        // Read before the merge writes the rows: a batch of only known rows is
        // edits or items sent again, not new ones.
        let known = {
            let id_map = self.id_map.lock();
            entries
                .iter()
                .filter(|e| {
                    let kind = if e.entry_type == "note" { "note" } else { "clipboard" };
                    id_map.get_server_id(&format!("{kind}:{}", e.client_id)).is_some()
                })
                .count()
        };

        let signed = self.signed();
        for e in entries {
            // The id becomes a path under app data when a blob lands (see
            // `spawn_blob_files_merge`), and it is chosen by whoever pushed the
            // row. Anything but a canonical UUID is refused before any use: a
            // member who could pick `..\..\Startup` as an id could empty and
            // repopulate any folder on every other member's machine.
            if !is_canonical_uuid(&e.client_id) {
                log::warn!(target: "sync", "pulled row with a malformed id refused");
                continue;
            }
            let is_note = e.entry_type == "note";
            let find_local = || {
                if is_note {
                    state.notes.lock().find(&e.client_id).is_some()
                } else {
                    state.history.lock().find(&e.client_id).is_some()
                }
            };

            let key = format!(
                "{}:{}",
                if is_note { "note" } else { "clipboard" },
                e.client_id
            );

            if let Some(keep_out) = keep_out {
                // A sweep only fills gaps: it never touches a local copy, and
                // never brings back what is queued, in flight, or removed this
                // run. This is the only place the same-device skip is lifted,
                // and only for rows missing here.
                let has_local = find_local();
                let admitted =
                    sweep_admits(&key, has_local, keep_out, &self.removed_this_run.lock());
                if !admitted {
                    if has_local && !keep_out.contains(&key) {
                        self.adopt_own_row(&key, e);
                    }
                    continue;
                }
            } else if !my_device.is_empty()
                && e.device_id.as_deref() == Some(my_device.as_str())
                && (live || signed.is_none())
            {
                // Skip entries this device originated (echoed back over the
                // user channel); they are already present locally.
                continue;
            } else if e.deleted_at.is_none()
                && removing
                    .get_or_insert_with(|| self.restore_keep_out())
                    .contains(&key)
            {
                // A live row read before this device's own tombstone for it
                // landed. With no local copy, a queued or in-flight key can only
                // be a removal (a push always has one), and a personal item
                // leaves no marker to stop the row coming back.
                if !find_local() {
                    continue;
                }
            }
            // How this row ended here, for its sender. Past the skip of this
            // device's own rows, which nobody is waiting to hear about.
            let report = |outcome, reason| {
                self.receipts.note(e.trace_id.as_deref(), &key, outcome, reason, now_ms());
            };
            // Manual: personal entries are not applied live. Group entries
            // always are — groups are realtime by definition.
            if live && hold_personal && e.group_ids.is_empty() {
                report(Outcome::Skipped, Some(Reason::ManualMode));
                continue;
            }

            // In v3 everything below goes by what the vault read from the
            // signatures, in a row of its own.
            let judged = match &signed {
                None => Judged::Unsigned,
                Some(signed) => {
                    if keep_out.is_some() {
                        signed.not_here(&key);
                    }
                    signed.judge(self, &key, e)
                }
            };
            let (e, opened) = match &judged {
                // This device's own, let through above for the vault to see.
                Judged::Unsigned if signed.is_some() && keep_out.is_none() && e.device_id.as_deref() == Some(my_device.as_str()) => continue,
                Judged::Unsigned => (e, None),
                Judged::Row(row, opened) => (&**row, opened.as_ref()),
                Judged::Groups(groups) => {
                    let gone = self.id_map.lock().deleted_marker(&key).is_some_and(|m| m.content_gone);
                    if !gone {
                        let base = self.id_map.lock().base_of(&key).cloned().map(|mut b| {
                            b.ts = e.server_ts;
                            b.groups = groups.clone();
                            b
                        });
                        record_row(&self.id_map, &self.outbox, &self.in_flight, &key, &e.server_id, groups, false, None, base);
                        clip_changed |= !is_note;
                        notes_changed |= is_note;
                    }
                    report(Outcome::Applied, None);
                    continue;
                }
                Judged::Done(receipt) => {
                    if let Some((outcome, reason)) = receipt {
                        report(*outcome, Some(*reason));
                    }
                    continue;
                }
            };

            // A tombstone this account pushed for an item another member wrote:
            // this user hiding a received entry across their own devices
            // ("remove from my devices"). It carries no group ids — it never
            // reached the group, so every member still has theirs — and it names
            // us, not the author, so the authority guard below would otherwise
            // drop it as a rival row. Apply it as a local removal that keeps
            // blocking re-merge (a local_only marker, like the device the delete
            // happened on writes), never as the author taking the item down.
            let self_hide = e.deleted_at.is_some()
                && e.group_ids.is_empty()
                && e.user_id.is_some()
                && e.user_id == self.self_user_id()
                && self.id_map.lock().is_remote(&key);
            if self_hide {
                let gone = if is_note {
                    state.notes.lock().delete(&e.client_id)
                } else {
                    state.history.lock().remove(&e.client_id)
                };
                if is_note {
                    notes_changed |= gone;
                } else {
                    clip_changed |= gone;
                }
                self.note_removed(&key);
                let mut id_map = self.id_map.lock();
                let local_groups = id_map.shares_for(&key);
                let owner_id = id_map.owner_of(&key);
                id_map.mark_deleted(
                    &key,
                    crate::sync::id_map::DeletedMarker {
                        group_ids: local_groups,
                        owner_id,
                        deleted_at: e.deleted_at.unwrap_or_else(now_ms),
                        // We hid it; the author did not remove it from the group.
                        by_author: false,
                        content_gone: true,
                        // Keeps the resurrect guard blocking the author's live
                        // row: a local decision that says nothing about the group.
                        local_only: true,
                        entry_ts: Some(e.created_at),
                        removed_by: e.user_id.clone(),
                        earlier: Vec::new(),
                    },
                );
                id_map.forget_received_copy(&key);
                report(Outcome::Applied, None);
                continue;
            }

            // Live delivery, so this is the moment the item reached this
            // machine. Recorded because the timestamp it carries is the
            // *sender's* wall clock, and two machines rarely agree: a sender
            // running thirty seconds slow makes a freshly copied item read
            // "30s ago" the instant it appears, and keeps it thirty seconds too
            // old forever after. A backfill pull is deliberately left out -
            // those items really are old, and stamping them with now would
            // report a week of history as having just happened.
            if live {
                let now = now_ms();
                if now.saturating_sub(e.created_at) < ARRIVAL_SKEW_GRACE_MS {
                    self.id_map.lock().record_arrival(&key, now);
                }
            }

            // One entry, one author. A row naming anybody else is a rival copy
            // and is dropped whole - content, tombstone and all.
            //
            // Rows are keyed server-side by `(user_id, client_id, entry_type)`,
            // so a device that pushes an entry it did not write does not update
            // the original: it inserts a second row carrying the same
            // `client_id` under its own account, and every member then pulls
            // both. Merging collapses them onto one local key, so before this
            // guard the later row won on arrival order - renaming the entry to
            // whoever pushed last and overwriting the author's text with theirs.
            //
            // The push guards (`queue_push`, `push_item`)
            // stop this device creating such a row. This is the receiving half:
            // rows already on the server, or written by a device that has not
            // been updated, must not be able to take an entry over.
            if !self.row_is_authoritative(&key, e) {
                report(Outcome::Rejected, Some(Reason::UnknownAuthor));
                continue;
            }

            // The version this device and the server last agreed on. An older one
            // was overtaken on its way here, by this device's own push or by the
            // same row over the other route.
            let known_base = self.id_map.lock().base_of(&key).cloned();
            let known_ts = known_base.as_ref().map_or(0, |b| b.ts);
            if e.server_ts < known_ts {
                report(Outcome::Skipped, Some(Reason::AlreadyHave));
                continue;
            }
            // This very version, reported when it came the first time.
            if e.server_ts == known_ts && find_local() {
                continue;
            }

            // Tombstone → remove locally.
            if e.deleted_at.is_some() {
                // Unless this device is the one that took it off the server and
                // asked to keep its copy. Without this the app deletes the
                // user's own data on the next pull, which is the exact opposite
                // of what "Remove from cloud" says it does. The id_map row is
                // already gone, so there is nothing else to clean up here.
                if self.id_map.lock().is_unpushed(&key) {
                    report(Outcome::Skipped, Some(Reason::LocalNewer));
                    continue;
                }
                if self.outlives_deletion(&umk, &key, e, known_base.as_ref()) {
                    report(Outcome::Skipped, Some(Reason::LocalNewer));
                    continue;
                }
                let had_local = self.apply_tombstone(&key, e);
                notes_changed |= had_local && is_note;
                clip_changed |= had_local && !is_note;
                if had_local {
                    report(Outcome::Applied, None);
                } else {
                    report(Outcome::Skipped, Some(Reason::AlreadyHave));
                }
                continue;
            }

            // Already removed here. Re-merging would resurrect an item the user
            // took out, which is exactly what a member's local removal must not
            // do — the server still holds it, so every pull would offer it.
            //
            // Unless it was put back. A group removal strips the group id from
            // the row, and pull only matches rows that still carry one of our
            // groups — so a row arriving with a group we removed it from is the
            // author sharing it again, not the old copy coming round. Dropping
            // a record only this device made (`local_only`) says nothing about
            // the group, so those keep blocking.
            {
                let mut id_map = self.id_map.lock();
                match id_map.deleted_marker(&key) {
                    Some(m) if m.content_gone => {
                        // Somebody else's item only comes to us through a group
                        // that has it now, also one it was never taken out of.
                        let reshared = !m.local_only
                            && e.group_ids.iter().any(|s| m.owner_id.is_some() || m.names(s));
                        if !reshared {
                            report(Outcome::Skipped, Some(Reason::HiddenHere));
                            continue;
                        }
                        id_map.back_in(&key, &e.group_ids);
                    }
                    _ => {}
                }
            }

            // A format this build cannot read. Left alone rather than guessed at.
            if opened.is_none() && e.format.is_some_and(|f| f > ROW_FORMAT) {
                log::warn!(target: "sync", "merge: {} needs a newer version of the app", e.client_id);
                report(Outcome::Rejected, Some(Reason::UnsupportedFormat));
                continue;
            }

            // Unwrap the per-entry CEK: "personal" under the UMK for our own
            // entries, else through a carried group's keyring.
            let (content_key, from_group, mut content, meta) = if let (Some(signed), Some((content, meta))) = (&signed, opened) {
                let key = FileKey::Vault { signed: Arc::clone(signed), author: e.user_id.clone().unwrap_or_default() };
                (key, e.user_id != self.self_user_id(), content.clone(), meta.clone())
            } else {
                let Some((content_key, from_group)) = self.unwrap_cek(&umk, e) else {
                    log::warn!(target: "sync", "merge: no usable key for {}", e.client_id);
                    // A group row that arrived before its key. The cursor moves past
                    // it all the same, so only a sweep can pick it up later.
                    if keep_out.is_none() && !e.group_ids.is_empty() {
                        self.sync_state.lock().set_restore_owed(true);
                    }
                    report(Outcome::Rejected, Some(Reason::KeyMissing));
                    continue;
                };
                let Ok(content) = crypto::decrypt(&content_key, &e.encrypted_content, &e.client_id)
                else {
                    log::warn!(target: "sync", "merge: decrypt content failed for {}", e.client_id);
                    report(Outcome::Rejected, Some(Reason::DecryptFailed));
                    continue;
                };
                let meta: serde_json::Value = e
                    .encrypted_metadata
                    .as_ref()
                    .and_then(|m| crypto::decrypt(&content_key, m, &e.client_id).ok())
                    .and_then(|s| serde_json::from_str(&s).ok())
                    .unwrap_or(serde_json::Value::Null);
                (FileKey::Content(content_key), from_group, content, meta)
            };
            let mut meta = meta;
            crate::storage::renames::metadata(&mut meta);
            let mut labels: Vec<String> = meta
                .get("labels")
                .and_then(|g| serde_json::from_value(g.clone()).ok())
                .unwrap_or_default();
            let field = |name: &str| meta.get(name).and_then(|v| v.as_str()).unwrap_or_default().to_string();
            let theirs = View {
                pinned: e.pinned,
                labels: labels.clone(),
                name: field("name"),
                title: field("title"),
                text: if is_note { content.clone() } else { String::new() },
            };
            let base = Base::of(&umk, &e.client_id, e.server_ts, e.group_ids.clone(), &theirs);
            if !from_group && keep_out.is_none() {
                if let Some(split) = self.merge_change(&umk, &key, e, &theirs, known_base.as_ref(), &base) {
                    notes_changed |= is_note;
                    clip_changed |= !is_note;
                    report(Outcome::Applied, None);
                    spares.extend(split);
                    continue;
                }
            }
            // Autosave marks what arrives, not only what this device copies:
            // an entry from another member is the one thing here nobody can
            // get back, and a clear takes out everything not Saved. The
            // sender's own label list is theirs, so "Saved" may already be in
            // it.
            if !is_note
                && from_group
                && state.autosave.load(Ordering::Relaxed)
                && !labels.iter().any(|g| g == "Saved")
            {
                labels.push("Saved".to_string());
            }
            // Checked again after the decrypt: a removal can land while it runs.
            if keep_out.is_some() && self.removed_this_run.lock().contains_key(&key) {
                continue;
            }

            // Blob rows record theirs when the download lands.
            let write_row = || {
                let owner = e.user_id.as_deref();
                record_row(&self.id_map, &self.outbox, &self.in_flight, &key, &e.server_id, &e.group_ids, from_group, owner, Some(base.clone()));
            };

            if is_note {
                write_row();
                let mut notes = state.notes.lock();
                // Nothing here is waiting to go out, so the server's version is
                // the one to have, whatever the two devices' clocks say. Without
                // a record of the last version, the times are all there is.
                let floor = notes.find(&e.client_id).filter(|_| known_base.is_some()).map_or(0, |n| n.updated_at);
                notes.upsert_synced(Note {
                    id: e.client_id.clone(),
                    title: theirs.title.clone(),
                    content,
                    created_at: e.created_at,
                    updated_at: e.updated_at.max(floor),
                    pinned: e.pinned,
                    labels,
                    encrypted: false,
                });
                drop(notes);
                notes_changed = true;
                out.restored += 1;
                report(Outcome::Applied, None);
            } else {
                let kind = EntryKind::from_label(e.kind.as_deref().unwrap_or("text"));
                let name = meta.get("name").and_then(|l| l.as_str()).map(str::to_string);
                // A small v3 image is in the item itself.
                let mut stored = false;
                if kind == EntryKind::Image && opened.is_some() {
                    let failed = match inline_image(&content) {
                        Ok((_, None)) if e.blob_key.is_some() => None,
                        Ok((mime, Some(bytes))) => {
                            let saved = self.images_dir().and_then(|dir| store_image(&dir, &e.client_id, &mime, &bytes));
                            match saved {
                                Some(path) => {
                                    content = path.to_string_lossy().to_string();
                                    stored = true;
                                    None
                                }
                                None => Some(Reason::StoreFailed),
                            }
                        }
                        _ => Some(Reason::DecryptFailed),
                    };
                    if let Some(why) = failed {
                        report(Outcome::Rejected, Some(why));
                        continue;
                    }
                }
                // Image bodies live in a blob: download + decrypt + materialize
                // asynchronously (this fn is sync).  `content` here is the small
                // descriptor `{"mime":...}` we stored inline at push time.
                if kind == EntryKind::Image && !stored {
                    if let Some(blob_key) = e.blob_key.clone() {
                        let http = self.http.lock().clone();
                        // A download already running for this key covers a sweep
                        // row. A pull or live row runs anyway, unclaimed, so its
                        // newer metadata lands. Only a claimed pull or live row
                        // owes a sweep if its download fails; a sweep's own
                        // failure waits for the next trigger.
                        let owe = keep_out.is_none();
                        let claim = http.as_ref().and_then(|_| self.claim_blob(&key, owe));
                        let http = http.filter(|_| owe || claim.is_some());
                        let work = http.as_ref().and_then(|_| self.begin_work(key.clone(), WorkKind::Download));
                        if let (Some(http), Some(work)) = (http, work) {
                            let mime = serde_json::from_str::<serde_json::Value>(&content)
                                .ok()
                                .and_then(|v| v.get("mime").and_then(|m| m.as_str()).map(String::from))
                                .unwrap_or_else(|| "image/png".into());
                            out.downloading += usize::from(claim.is_some());
                            self.spawn_blob_image_merge(
                                http,
                                content_key,
                                claim,
                                work,
                                ImageMergeMeta {
                                    client_id: e.client_id.clone(),
                                    server_id: e.server_id.clone(),
                                    blob_key,
                                    mime,
                                    name,
                                    labels,
                                    group_ids: e.group_ids.clone(),
                                    created_at: e.created_at,
                                    pinned: e.pinned,
                                    autocopy: live && self.autocopy_enabled(&e.group_ids),
                                    remote: from_group,
                                    owner_id: e.user_id.clone(),
                                    base: base.clone(),
                                    trace_id: e.trace_id.clone(),
                                },
                            );
                        }
                    }
                    // Who wrote this is known now and has nothing to do with the
                    // blob, so it is recorded before the download rather than
                    // after it. Until this lands the entry looks like ours: the
                    // ownership guards all read `is_remote`, so it could be
                    // edited, pushed and shared, and a removal arriving mid
                    // download rendered as "You stopped sharing this". A failed
                    // download made that permanent.
                    if from_group {
                        let mut id_map = self.id_map.lock();
                        id_map.mark_entry_remote(&key);
                        if let Some(owner) = e.user_id.as_deref() {
                            id_map.set_entry_owner(&key, owner);
                        }
                    }
                    continue;
                }
                // File bodies live in a blob too: download + decrypt + extract
                // the archive to a local dir asynchronously, then upsert the
                // entry pointing at the extracted paths. A file entry from before
                // file sync was wired has no blob_key; nothing to materialize, so
                // it stays local-only on the sender as it always did.
                if kind == EntryKind::File {
                    if let Some(blob_key) = e.blob_key.clone() {
                        let http = self.http.lock().clone();
                        // Claimed like the image branch above.
                        let owe = keep_out.is_none();
                        let claim = http.as_ref().and_then(|_| self.claim_blob(&key, owe));
                        let http = http.filter(|_| owe || claim.is_some());
                        let work = http.as_ref().and_then(|_| self.begin_work(key.clone(), WorkKind::Download));
                        if let (Some(http), Some(work)) = (http, work) {
                            out.downloading += usize::from(claim.is_some());
                            self.spawn_blob_files_merge(
                                http,
                                content_key,
                                claim,
                                work,
                                FilesMergeMeta {
                                    client_id: e.client_id.clone(),
                                    server_id: e.server_id.clone(),
                                    blob_key,
                                    name,
                                    labels,
                                    group_ids: e.group_ids.clone(),
                                    created_at: e.created_at,
                                    pinned: e.pinned,
                                    autocopy: live && self.autocopy_enabled(&e.group_ids),
                                    remote: from_group,
                                    owner_id: e.user_id.clone(),
                                    base: base.clone(),
                                    trace_id: e.trace_id.clone(),
                                },
                            );
                        }
                    }
                    // Ownership is known now and independent of the download, so
                    // record it up front — same reasoning as the image branch.
                    if from_group {
                        let mut id_map = self.id_map.lock();
                        id_map.mark_entry_remote(&key);
                        if let Some(owner) = e.user_id.as_deref() {
                            id_map.set_entry_owner(&key, owner);
                        }
                    }
                    continue;
                }
                let merged = ClipboardEntry {
                    id: e.client_id.clone(),
                    kind,
                    content,
                    timestamp: e.created_at,
                    pinned: e.pinned,
                    labels,
                    name,
                    encrypted: false,
                    content_hash: None,
                };
                // Auto-copy: only live group entries, per the receiving
                // device's per-group toggle. Backfill never touches the
                // clipboard, and neither does an entry the merge below is about
                // to refuse for its size.
                let autocopy = live
                    && crate::clipboard::history::fits(&merged)
                    && self.autocopy_enabled(&e.group_ids);
                if autocopy {
                    crate::clipboard::commands::copy_entry_suppressed(&self.app, &merged);
                }
                write_row();
                if state.history.lock().upsert_synced(merged) {
                    clip_changed = true;
                    out.restored += 1;
                    report(Outcome::Applied, None);
                } else {
                    report(Outcome::Rejected, Some(Reason::StoreFailed));
                }
            }

        }

        if let Some(signed) = signed.filter(|_| !entries.is_empty()) {
            signed.save();
        }
        if clip_changed {
            state.history.lock().sort_recent();
            let _ = self.app.emit("sync:history-merged", serde_json::Value::Null);
        }
        if notes_changed {
            state.notes.lock().sort_recent();
            let _ = self.app.emit("sync:notes-merged", serde_json::Value::Null);
        }
        if clip_changed || notes_changed {
            log::info!(target: "sync", "merged {}", batch_summary(entries, known, &src));
            if live {
                self.note_synced();
            }
        }
        for key in spares {
            self.queue_upsert(&key, PushOrigin::Automatic);
        }
        out
    }

    /// Another device changed an item of ours that also has a change of our own.
    /// Put the two together (see [`conflict`]), and send the result if it is not
    /// what the server has already. `None` when there is no change here, so the
    /// row is simply taken.
    ///
    /// Returns the key of the copy kept of a note both sides rewrote.
    fn merge_change(
        &self,
        umk: &[u8; 32],
        key: &str,
        e: &crate::sync::client::PulledEntry,
        theirs: &View,
        old: Option<&Base>,
        new: &Base,
    ) -> Option<Option<String>> {
        // Read before the copy it stands for: a change made after this has a
        // later version of the row, which stays due.
        let (waiting, ticket) = {
            let outbox = self.outbox.lock();
            (outbox.contains(key) && !outbox.is_delete(key), outbox.ticket(key))
        };
        // Without a record of the last version, both sides count as changed
        // throughout, and nothing is dropped.
        let unknown = Base::of(umk, &e.client_id, 0, Vec::new(), &View::default());
        let old = old.or(waiting.then_some(&unknown))?;

        let state = self.app.state::<crate::state::AppState>();
        let id = &e.client_id;
        let (ours, spare) = if e.entry_type == "note" {
            merge_note(&mut state.notes.lock(), umk, id, old, theirs, e.updated_at, waiting)?
        } else {
            let mut history = state.history.lock();
            let mine = history.find(id).filter(|_| waiting)?.clone();
            let merged = old.combine(umk, id, &View::from(&mine), theirs);
            history.upsert_synced(ClipboardEntry {
                pinned: merged.view.pinned,
                labels: merged.view.labels,
                name: Some(merged.view.name).filter(|l| !l.is_empty()),
                ..mine
            });
            (merged.ours, None)
        };
        let resend = settle_merge(&self.id_map, &self.outbox, key, e, &old.groups, new.clone(), ours, ticket);
        if let Some(copy) = &spare {
            log::info!(target: "sync", "{key} was rewritten on two devices; kept this one's text as note:{copy}");
            let _ = self.app.emit("sync:note-split", serde_json::json!({ "id": id, "copy_id": copy }));
        }
        // Does nothing when a push of it is running: that one sees the new row.
        if waiting && resend {
            self.send(key);
        }
        Some(spare.map(|copy| format!("note:{copy}")))
    }

    /// Whether a note stays although another device deleted it, because its text
    /// changed here since. It then goes out again, or stays on this device alone
    /// when it was not waiting to go out.
    fn outlives_deletion(
        &self,
        umk: &[u8; 32],
        key: &str,
        e: &crate::sync::client::PulledEntry,
        base: Option<&Base>,
    ) -> bool {
        if self.edited_note(umk, key, base).is_none() {
            return false;
        }
        settle_kept(&self.id_map, &self.outbox, key, e.server_ts, e.updated_at);
        emit_queued(&self.app, key);
        self.send(key);
        true
    }

    /// The user's own note behind `key`, if its text changed here since it synced.
    fn edited_note(&self, umk: &[u8; 32], key: &str, base: Option<&Base>) -> Option<Note> {
        let id = key.strip_prefix("note:")?;
        let note = self.app.state::<crate::state::AppState>().notes.lock().find(id)?.clone();
        (base?.text_changed(umk, id, &View::from(&note)) && !self.is_remote_key(key)).then_some(note)
    }

    // ── Manual sync trigger ───────────────────────────────────────

    /// Flush the outbox and do a delta pull.  Called by `sync_now`.
    ///
    /// Serialised, because several things trigger it - a manual Sync now, login,
    /// a socket reconnect, the background tick (every non-manual mode), and a
    /// window refocus - and two at once share one starting cursor. They then
    /// walk the same pages, race
    /// each other writing `last_server_ts`, and re-download the same blobs off a
    /// metered quota. Queuing the second caller costs it the first one's
    /// duration and gives it the newer cursor, which is the answer it wanted.
    ///
    /// After each one that succeeds, work the last run left unfinished goes
    /// out: only then, so a delete another device made meanwhile has landed
    /// here first and is never undone by a re-sent upload. A launch whose own
    /// flush failed skipped its restore check; the first flush that succeeds
    /// after it runs that check, once the lock is free.
    pub async fn flush_and_pull(&self) -> Result<(), String> {
        self.flush_and_pull_locked().await?;
        self.redrive_recovered_work();
        if self.restore_check_missed.swap(false, std::sync::atomic::Ordering::SeqCst) {
            self.restore_if_owed().await;
        }
        self.move_account_soon();
        Ok(())
    }

    async fn flush_and_pull_locked(&self) -> Result<(), String> {
        use std::sync::atomic::Ordering;
        let _flushing = self.flush_lock.lock().await;
        if let Some(why) = self.halted() {
            return Err(why);
        }
        // Nothing new starts while the app quits. What is queued stays on disk
        // for the next launch.
        if self.quitting.load(Ordering::SeqCst) {
            return Err("the app is closing".into());
        }
        let http = self.http.lock().clone().ok_or("not authenticated")?;
        if !http.is_authenticated() {
            return Err("not authenticated".into());
        }

        // Before anything is sent, so a change queued for an item that was
        // deleted meanwhile does not bring it back.
        self.sync_state.lock().owe_if_long_away(now_ms());
        self.full_pull_if_owed(&http).await?;
        self.flush_outbox().await;

        let signed = self.signed();
        let pull = signed.as_ref().map(|signed| signed.pull_started());

        // Delta pull
        let after_ts = self.sync_state.lock().data.last_server_ts;
        let mut cursor = after_ts;
        // Only a pull that reached the end counts as synced.
        let mut caught_up = false;
        loop {
            // The cursor only moves past a page that landed, so stopping here
            // loses nothing: the next launch pulls from the same point.
            if self.quitting.load(Ordering::SeqCst) {
                break;
            }
            match http.pull_entries(cursor, 200).await {
                Ok(pull) => {
                    if let Some(signed) = &signed {
                        signed.meet_signers(&pull.entries, &pull.removals).await;
                    }
                    // Written down before the cursor moves past the page that
                    // said so: the next one will not say it again.
                    if pull.removals_incomplete {
                        self.sync_state.lock().owe_full_pull(now_ms());
                    }
                    // Removals first. An entry that was withdrawn and later
                    // re-shared carries a `server_ts` newer than its own removal
                    // record, so applying the withdrawal and then the entry
                    // lands on the live copy; the other order deletes something
                    // that is currently shared.
                    self.take_removals(&pull.removals, None);
                    self.merge_pulled(&pull.entries, MergeSource::Pull);

                    // The watermark has to cover both streams. It used to be the
                    // last entry's timestamp alone, so a page carrying only
                    // removals left the cursor untouched and re-delivered the
                    // same withdrawals on every sync for the life of the install.
                    //
                    // `next_cursor` is the server's own answer and is already
                    // clamped to the point both streams are complete to, so it
                    // wins whenever it is set - even when that means standing
                    // further back than the newest entry received. Only once the
                    // server says there is nothing left is the newest row seen a
                    // safe place to stand.
                    let watermark = pull.next_cursor.or_else(|| {
                        let newest_entry = pull.entries.last().map(|e| e.server_ts);
                        let newest_removal = pull.removals.iter().map(|r| r.server_ts).max();
                        newest_entry.max(newest_removal)
                    });
                    if let Some(ts) = watermark {
                        // What this page merged is in the database already: the
                        // stores write through as they change, so the cursor
                        // can never run ahead of a page a crash would lose.
                        self.sync_state.lock().set_last_server_ts(ts);
                        let _ = http.advance_cursor(ts).await;
                    }
                    if pull.next_cursor.is_none() {
                        caught_up = true;
                        break;
                    }
                    cursor = pull.next_cursor;
                }
                Err(e) => {
                    log::warn!(target: "sync", "pull failed: {e}");
                    break;
                }
            }
        }

        self.last_pull_at.store(now_ms(), Ordering::SeqCst);
        if caught_up {
            if let (Some(signed), Some(pull)) = (&signed, pull) {
                signed.pull_finished(pull);
            }
            self.note_synced();
            // The server can ask for one too, when this device's clock is wrong.
            if let Err(e) = self.full_pull_if_owed(&http).await {
                log::warn!(target: "sync", "{e}");
            }
        }
        Ok(())
    }

    async fn full_pull_if_owed(&self, http: &SyncHttpClient) -> Result<(), String> {
        if !self.sync_state.lock().data.full_pull_owed {
            return Ok(());
        }
        self.full_pull_locked(http).await.map_err(|e| format!("full pull failed, will try again: {e}"))?;
        self.sync_state.lock().full_pull_done(now_ms());
        Ok(())
    }

    /// Read the account from the start, then drop the items that were synced and
    /// are no longer in it. The caller holds `flush_lock`.
    ///
    /// For a device that was away longer than the server keeps its records of
    /// removals and deletions: an item that went meanwhile is missing from the
    /// answer, with nothing to say so. Missing means gone only when every page
    /// arrived, so any failure ends this before the drop. An item that never
    /// synced stays, and so does a note edited here since.
    async fn full_pull_locked(&self, http: &SyncHttpClient) -> Result<(), String> {
        let joined = self.joined.lock().clone().ok_or("the groups are not known yet")?;
        // Taken before the walk: an item that arrives during it is not missing.
        let had: Vec<(String, Vec<String>)> = {
            let id_map = self.id_map.lock();
            let local = id_map.remote_entries();
            local.into_iter().map(|k| (id_map.shares_for(&k), k)).map(|(s, k)| (k, s)).collect()
        };
        let owned = self.id_map.lock().owned_keys();
        let me = self.self_user_id();
        let umk = self.umk_clone().ok_or("not signed in")?;
        let mut any_of_mine = false;
        let mut back = HashSet::new();
        let mut cursor: Option<u64> = None;
        loop {
            if self.quitting.load(std::sync::atomic::Ordering::SeqCst) {
                return Err("the app is closing".into());
            }
            // Rows this app cannot open count as well: they are not gone.
            let page = http.pull_any_format(cursor, 500).await?;
            any_of_mine |= page.entries.iter().any(|e| e.user_id == me);
            back.extend(page.entries.iter().filter(|e| e.deleted_at.is_none()).map(|e| {
                format!("{}:{}", if e.entry_type == "note" { "note" } else { "clipboard" }, e.client_id)
            }));
            match page.next_cursor {
                None => break,
                next if next == cursor => return Err("the server repeated a page".into()),
                next => cursor = next,
            }
        }
        for (key, group) in withdrawn(&had, &back, &joined) {
            let (entry_type, client_id) = key.split_once(':').unwrap_or(("clipboard", key));
            // Who withdrew it is not known any more, so the placeholder names nobody.
            self.drop_group_entry(group, client_id, entry_type, None, None);
            if let Some(signed) = self.signed() {
                signed.not_here(key);
                signed.save();
            }
        }
        // A server with nothing of this account at all has lost it, or was set up
        // anew. Then this device may hold the only copy.
        if any_of_mine {
            self.drop_deleted(&umk, owned.iter().filter(|key| !back.contains(*key)));
        }
        Ok(())
    }

    /// The user deleted these on another device, and the server has forgotten the
    /// deletions since. Do what the tombstones would have done.
    ///
    /// A note edited here since stays, as a new note: every other device knows the
    /// old id as deleted, at a version this one never saw.
    fn drop_deleted<'a>(&self, umk: &[u8; 32], keys: impl Iterator<Item = &'a String>) {
        let mut dropped = 0;
        for key in keys {
            let (kind, id) = key.split_once(':').unwrap_or(("clipboard", key));
            let base = self.id_map.lock().base_of(key).cloned();
            let edited = self.edited_note(umk, key, base.as_ref());
            let waiting = self.outbox.lock().ticket(key).is_some_and(|t| t.action == Action::Upsert);
            let now = now_ms();
            let tombstone = client::PulledEntry {
                client_id: id.to_string(),
                user_id: self.self_user_id(),
                entry_type: kind.to_string(),
                created_at: self.local_entry_ts(kind, id).unwrap_or(now),
                updated_at: now,
                server_ts: base.as_ref().map_or(0, |b| b.ts),
                deleted_at: Some(now),
                ..Default::default()
            };
            // Before the old one goes, so a crash in between loses nothing.
            if let Some(note) = edited {
                let again = Note { id: uuid::Uuid::new_v4().to_string(), ..note };
                let key = format!("note:{}", again.id);
                self.app.state::<crate::state::AppState>().notes.lock().upsert_synced(again);
                if waiting {
                    self.queue_upsert(&key, PushOrigin::UserInitiated);
                }
            }
            self.apply_tombstone(key, &tombstone);
            self.outbox.lock().forget(key);
            if let Some(signed) = self.signed() {
                signed.not_here(key);
                signed.save();
            }
            dropped += 1;
        }
        if dropped > 0 {
            log::info!(target: "sync", "{dropped} items were deleted while this device was away");
            let _ = self.app.emit("sync:history-merged", serde_json::Value::Null);
            let _ = self.app.emit("sync:notes-merged", serde_json::Value::Null);
        }
    }

    /// The author deleted this item. Whether there was a copy here to remove.
    fn apply_tombstone(&self, key: &str, e: &client::PulledEntry) -> bool {
        let state = self.app.state::<crate::state::AppState>();
        let had_local = if e.entry_type == "note" {
            state.notes.lock().delete(&e.client_id)
        } else {
            state.history.lock().remove(&e.client_id)
        };
        self.note_removed(key);
        let mut id_map = self.id_map.lock();
        // Groups come off the id_map row rather than the tombstone: the
        // payload carries them too, but the local record is what this
        // device actually saw the item in.
        let local_groups = id_map.shares_for(key);
        // A placeholder explains a row that disappeared from *this*
        // device's feed. Someone who joins a group still gets served the
        // tombstones of everything deleted before they arrived, and
        // falling back to the payload's group list turned every one of
        // those into a placeholder for an item they never saw - a new
        // member's whole feed reading "Removed this item". No local trace
        // of the item means there is nothing to explain.
        let knew_it = had_local
            || !local_groups.is_empty()
            || id_map.get_server_id(key).is_some();
        let group_ids = if local_groups.is_empty() {
            e.group_ids.clone()
        } else {
            local_groups
        };
        if knew_it && !group_ids.is_empty() {
            let owner_id = id_map.owner_of(key);
            id_map.mark_deleted(
                key,
                crate::sync::id_map::DeletedMarker {
                    group_ids,
                    owner_id,
                    deleted_at: e.deleted_at.unwrap_or_else(now_ms),
                    by_author: true,
                    content_gone: true,
                    local_only: false,
                    // The tombstone carries the item's own time, so
                    // nothing had to be kept locally to know it.
                    entry_ts: Some(e.created_at),
                    // A tombstone is only ever its author deleting.
                    removed_by: e.user_id.clone(),
                    earlier: Vec::new(),
                },
            );
        }
        id_map.remove_entry(key);
        had_local
    }

    /// The server says its live updates may have missed something. Pull, after a
    /// moment of this device's own choosing, because it told everybody at once.
    pub(crate) fn catch_up_soon(self: &Arc<Self>) {
        use std::sync::atomic::Ordering;
        if self.catching_up.swap(true, Ordering::SeqCst) {
            return;
        }
        let sync = Arc::clone(self);
        self.handle.spawn(async move {
            tokio::time::sleep(CATCH_UP_SPREAD.mul_f64(spread())).await;
            // Before the pull, so an event during it asks for another.
            sync.catching_up.store(false, Ordering::SeqCst);
            if sync.sync_mode() != SyncMode::Manual {
                if let Err(e) = sync.flush_and_pull().await {
                    log::warn!(target: "sync", "catch-up failed: {e}");
                }
            }
        });
    }

    /// The server's settings or this account's plan changed.
    pub(crate) fn refresh_server_info_soon(self: &Arc<Self>) {
        let sync = Arc::clone(self);
        self.handle.spawn(async move {
            tokio::time::sleep(CONFIG_SPREAD.mul_f64(spread())).await;
            sync.refresh_server_info().await;
        });
    }

    /// Read the plan and the limits this account gets. A server without the
    /// account route is asked for its public settings instead, and one that has
    /// neither leaves the defaults. When nothing answers, the last known stand.
    pub(crate) async fn refresh_server_info(&self) {
        let Some(http) = self.http().filter(|h| h.is_authenticated()) else {
            return;
        };
        let info = match http.account().await {
            Ok(Some(info)) => info,
            Ok(None) => match http.server_settings().await {
                Ok(info) => info,
                Err(_) => return,
            },
            Err(_) => return,
        };
        let limits = Limits::default().with(&info.settings);
        *self.limits.lock() = limits;
        self.sync_state.lock().set_limits(limits);
        self.status.lock().plan = info.plan;
        let _ = self.app.emit("sync:account-changed", serde_json::Value::Null);
        self.start_signed_sync_late(&http, &info.settings).await;
    }

    fn signed(&self) -> Option<Arc<SignedSync>> {
        self.signed.lock().clone()
    }

    /// The largest image that syncs inside its item and so takes no storage.
    /// Zero while the account syncs the old way, which uploads every image.
    pub(crate) fn inline_image_bytes(&self) -> u64 {
        self.signed().map_or(0, |_| signed_sync::INLINE_IMAGE_BYTES as u64)
    }

    /// v3, for what goes into this group. `None` as well while the group still
    /// works the old way.
    fn signed_in(&self, group_id: &str) -> Option<Arc<SignedSync>> {
        self.signed().filter(|signed| !signed.group_is_old(group_id))
    }

    /// How many v3 rows wait for a person or a key.
    pub(crate) fn rows_waiting(&self) -> usize {
        self.signed().map_or(0, |signed| signed.waiting_count())
    }

    /// Use v3 from here on if the server and this account are on it.
    async fn start_signed_sync(&self, http: &Arc<SyncHttpClient>, umk: &[u8; 32], user_id: &str) -> Result<(), client::ApiError> {
        let signed = match SignedSync::start(&self.db, http, umk, user_id).await? {
            Started::Off => None,
            Started::Stopped(message) => {
                self.stop_syncing(message);
                None
            }
            Started::On { signed, fresh } => {
                if fresh {
                    self.sync_state.lock().rewind(now_ms());
                }
                Some(signed)
            }
        };
        *self.signed.lock() = signed;
        Ok(())
    }

    /// The server's setting was read again. Start v3 when it has come on, for an
    /// account another device moved.
    async fn start_signed_sync_late(&self, http: &Arc<SyncHttpClient>, settings: &serde_json::Map<String, serde_json::Value>) {
        if settings.get("v3_enabled") != Some(&true.into()) {
            return;
        }
        let _starting = self.signed_starting.lock().await;
        if self.signed().is_some() {
            return;
        }
        let (Some(umk), Some(me)) = (self.umk_clone(), self.self_user_id()) else { return };
        if let Err(e) = self.start_signed_sync(http, &umk, &me).await {
            log::warn!(target: "sync", "v3 did not start: {e}");
        }
        if self.signed().is_some() {
            // The open socket was not told that this device reads the new format.
            self.reconnect_now();
        }
    }

    /// Send receipts in batches, away from the send path. Best effort: one that
    /// fails is dropped, and the server then shows the device as not heard from.
    pub fn spawn_receipt_loop(self: &Arc<Self>) {
        let weak = Arc::downgrade(self);
        let receipts = Arc::clone(&self.receipts);
        self.handle.spawn(async move {
            loop {
                receipts.wake.notified().await;
                loop {
                    let Some(every) = weak.upgrade().map(|s| s.limits.lock().receipt_seconds) else { return };
                    tokio::time::sleep(Duration::from_secs(every)).await;
                    let batch = receipts.take(now_ms());
                    if batch.is_empty() {
                        break;
                    }
                    let Some(sync) = weak.upgrade() else { return };
                    let http = sync.http().filter(|h| h.is_authenticated() && !sync.is_suspended());
                    drop(sync);
                    if let Some(http) = http {
                        if let Err(e) = http.send_receipts(&batch).await {
                            log::warn!(target: "sync", "{} receipts not sent: {e}", batch.len());
                        }
                    }
                }
            }
        });
    }

    /// Send everything the outbox holds, oldest first, and wait for the answers,
    /// so the pull that follows sees the account with this device's work in it.
    ///
    /// Images and files are started and not waited for: one slow upload would
    /// otherwise hold up everything the pull has to bring. A task that was
    /// already running is not waited for either; the merge leaves its key alone.
    async fn flush_outbox(&self) {
        // A refused item the exit flush has since dropped has nothing to retry.
        let refused = self.outbox.lock().refused();
        for r in refused.iter().filter(|r| r.action == Action::Upsert) {
            if matches!(find_item(&self.app, &r.key), Found::Gone) {
                self.outbox.lock().forget(&r.key);
            }
        }
        let due = self.outbox.lock().due();
        let mut sends = Vec::new();
        for key in due {
            let (has_blob, _) = item_size(&self.app, &key);
            if let Some(task) = self.send(&key).filter(|_| !has_blob) {
                sends.push(task);
            }
        }
        for task in sends {
            let _ = task.await;
        }
    }

    /// Something really went to or came from the server just now.
    pub(crate) fn note_synced(&self) {
        self.status.lock().last_synced_at = Some(now_ms());
    }

    /// When the last flush and pull ended, 0 before the first.
    pub fn last_pull_at(&self) -> u64 {
        self.last_pull_at.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Keys a restore must not bring back: work in the outbox (a deletion above
    /// all) and anything a task is pushing or removing right now.
    fn restore_keep_out(&self) -> HashSet<String> {
        let mut out: HashSet<String> =
            self.outbox.lock().keep_out().into_iter().collect();
        out.extend(self.in_flight.lock().iter().cloned());
        out
    }

    /// Walk the whole account, merging only rows missing here. Never moves the
    /// cursor. The caller holds `flush_lock`.
    ///
    /// A delta pull asks for `server_ts > cursor`, so a row that was on the
    /// server before this device caught up, or that this device lost since, is
    /// behind it for good: an owner opening a group's back catalogue, a key that
    /// arrived after its rows, a history file that did not survive.
    async fn sweep_locked(&self, http: &SyncHttpClient) -> Result<RestoreOutcome, String> {
        let keep_out = self.restore_keep_out();
        // Cleared before the walk, not after it, so an owe raised while the walk
        // runs (a download that fails meanwhile, say) survives it.
        let was_owed = {
            let mut state = self.sync_state.lock();
            let owed = state.data.restore_owed;
            state.set_restore_owed(false);
            owed
        };
        let mut out = RestoreOutcome::default();
        let mut cursor: Option<u64> = None;
        // Same bound as `server_entries`: rows pushed in the same millisecond
        // share a server_ts, so a cursor that stops advancing ends the walk.
        for _ in 0..200 {
            // A failed page fails the sweep, so whatever owed it stays owed.
            let page = match http.pull_entries(cursor, 500).await {
                Ok(page) => page,
                Err(e) => {
                    if was_owed {
                        self.sync_state.lock().set_restore_owed(true);
                    }
                    return Err(e);
                }
            };
            let got = self.merge_pulled(&page.entries, MergeSource::Sweep(&keep_out));
            out.restored += got.restored;
            out.downloading += got.downloading;
            match page.next_cursor {
                Some(c) if Some(c) != cursor => cursor = Some(c),
                _ => break,
            }
        }
        // The counts the sweep leaves behind, so only a later rise sweeps again.
        let (missing, gap) = self.restore_counts().await;
        {
            let mut state = self.sync_state.lock();
            let old_gap = state.data.restore_mark.1;
            state.set_restore_mark((missing, gap.unwrap_or(old_gap)));
        }
        Ok(out)
    }

    /// Entry keys with a local copy, as `"clipboard:{id}"` / `"note:{id}"`.
    fn local_keys(&self) -> HashSet<String> {
        let state = self.app.state::<crate::state::AppState>();
        let mut keys: HashSet<String> = state
            .history
            .lock()
            .all()
            .iter()
            .map(|e| format!("clipboard:{}", e.id))
            .collect();
        keys.extend(state.notes.lock().all().iter().map(|n| format!("note:{}", n.id)));
        keys
    }

    /// The two restore counts, from one look at what is present here (a local
    /// copy, or a download in progress).
    ///
    /// - missing: rows this device has on record in the cloud but no copy of,
    ///   leaving out the ones that are not supposed to be here: removed (a
    ///   content-gone marker), queued or in flight.
    /// - gap: how many of this account's own rows the server holds beyond the
    ///   ones present here. The account-wide half of the trigger: a row this
    ///   device never pulled is not in the id map, so only the server can count
    ///   it. `None` when the server cannot be asked.
    async fn restore_counts(&self) -> (usize, Option<usize>) {
        let total = self.cloud_breakdown().await.ok().flatten().map(|b| b.total);
        let mut present = self.local_keys();
        let downloading: HashSet<String> = self.blob_merges.lock().iter().cloned().collect();
        present.extend(downloading.iter().cloned());
        let (known, gone, own_downloading): (Vec<String>, HashSet<String>, usize) = {
            let map = self.id_map.lock();
            let gone = map
                .deleted_markers()
                .into_iter()
                .filter(|(_, m)| m.content_gone)
                .map(|(k, _)| k)
                .collect();
            // A download has no id_map row until it lands, so the owned keys
            // below miss it. Counted here, or every sweep that starts downloads
            // leaves a gap mark inflated by them, and a later real loss of that
            // size never reads as a rise.
            let own_downloading = downloading
                .iter()
                .filter(|k| map.get_server_id(k).is_none() && !map.is_remote(k))
                .count();
            (map.entry_keys(), gone, own_downloading)
        };
        let keep_out = self.restore_keep_out();
        let missing = known
            .iter()
            .filter(|k| !present.contains(*k) && !gone.contains(*k) && !keep_out.contains(*k))
            .count();
        let gap = total.map(|total| {
            restore_gap(total, &self.owned_entry_keys(), &present, own_downloading)
        });
        (missing, gap)
    }

    /// "Restore from cloud": sweep the account now, whatever is owed.
    pub async fn restore_sweep(&self) -> Result<RestoreOutcome, String> {
        let _flushing = self.flush_lock.lock().await;
        let http = self
            .http()
            .filter(|h| h.is_authenticated())
            .ok_or("not signed in")?;
        self.sweep_locked(&http).await
    }

    /// One-shot repair for bug #39: placeholders a second delivery of a removal
    /// rewrote as the user's own withdrawal, put back from the server's record.
    ///
    /// The broken ones have a shape no correct marker has: they claim the item
    /// is ours and still here (`content_gone` false, no owner), yet there is no
    /// local copy, no `id_map` row and no item date - a placeholder for our own
    /// item is written while we hold it, so it always has the last two. The
    /// server keeps one removal record per (group, entry) with its author, which
    /// is everything the original placeholder said except where it sat: the
    /// item's own date went with the copy, so the repaired row sits at the time
    /// of the removal.
    ///
    /// Reads removals only. A cursor rewind would also work, but it redelivers
    /// every removal and would reset the date on every placeholder for our own
    /// items. Runs once per install, found or not. The caller holds
    /// `flush_lock`.
    async fn repair_placeholders_once(&self, http: &SyncHttpClient) {
        if self.sync_state.lock().data.placeholders_repaired {
            return;
        }
        let Some(me) = self.self_user_id() else {
            return;
        };
        let local = self.local_keys();
        let broken: HashMap<String, crate::sync::id_map::DeletedMarker> = {
            let id_map = self.id_map.lock();
            id_map
                .deleted_markers()
                .into_iter()
                .filter(|(key, m)| {
                    !m.local_only
                        && !m.content_gone
                        && m.owner_id.is_none()
                        && m.entry_ts.is_none()
                        && !local.contains(key)
                        && id_map.get_server_id(key).is_none()
                })
                .collect()
        };
        if broken.is_empty() {
            self.sync_state.lock().set_placeholders_repaired();
            return;
        }

        let mut found: HashMap<String, crate::sync::client::RemovedEntry> = HashMap::new();
        let mut cursor: Option<u64> = None;
        // Same bound as the restore sweep: a cursor that stops advancing ends it.
        for _ in 0..200 {
            let page = match http.pull_entries(cursor, 500).await {
                Ok(page) => page,
                // Not marked done, so the next sync tries again.
                Err(e) => {
                    log::warn!(target: "sync", "placeholder repair failed: {e}");
                    return;
                }
            };
            for r in page.removals {
                let key = format!("{}:{}", r.entry_type, r.client_id);
                if broken.get(&key).is_some_and(|m| m.group_ids.contains(&r.group_id)) {
                    found.insert(key, r);
                }
            }
            if found.len() == broken.len() {
                break;
            }
            match page.next_cursor {
                Some(c) if Some(c) != cursor => cursor = Some(c),
                _ => break,
            }
        }

        let mut fixed = 0;
        {
            let mut id_map = self.id_map.lock();
            for (key, r) in &found {
                // Our own item: the marker was right all along.
                if r.author_id == me || r.removal.is_some() {
                    continue;
                }
                let Some(old) = broken.get(key) else { continue };
                id_map.mark_deleted(
                    key,
                    crate::sync::id_map::DeletedMarker {
                        group_ids: old.group_ids.clone(),
                        owner_id: Some(r.author_id.clone()),
                        deleted_at: r.server_ts,
                        by_author: r.author_id == r.removed_by,
earlier: Vec::new(),
                        content_gone: true,
                        local_only: false,
                        entry_ts: None,
                        removed_by: Some(r.removed_by.clone()),
                    },
                );
                fixed += 1;
            }
        }
        self.sync_state.lock().set_placeholders_repaired();
        if fixed > 0 {
            log::info!(target: "sync", "repaired {fixed} group placeholders");
            let _ = self.app.emit("sync:history-merged", serde_json::Value::Null);
            let _ = self.app.emit("sync:notes-merged", serde_json::Value::Null);
        }
    }

    /// Sweep only when something says rows went missing here: a sweep is owed,
    /// or either count has risen past the mark the last sweep left.
    pub(crate) async fn restore_if_owed(&self) {
        let _flushing = self.flush_lock.lock().await;
        let Some(http) = self.http().filter(|h| h.is_authenticated()) else {
            return;
        };
        self.repair_placeholders_once(&http).await;
        let (owed, mark) = {
            let state = self.sync_state.lock();
            (state.data.restore_owed, state.data.restore_mark)
        };
        let (missing, gap) = self.restore_counts().await;
        if !restore_due(owed, missing, gap, mark) {
            // Counts that came down (rows restored some other way, or removed)
            // lower the mark, so the next rise is measured from here.
            let lowered = (mark.0.min(missing), gap.map_or(mark.1, |g| mark.1.min(g)));
            self.sync_state.lock().set_restore_mark(lowered);
            return;
        }
        match self.sweep_locked(&http).await {
            Ok(out) => {
                if out.restored + out.downloading > 0 {
                    log::info!(target: "sync", "restore merged {} entries, {} downloading",
                        out.restored, out.downloading
                    );
                }
            }
            Err(e) => log::warn!(target: "sync", "restore sweep failed: {e}"),
        }
    }

    // ── Status / accessors ────────────────────────────────────────

    pub fn current_user(&self) -> Option<SyncUser> {
        self.user.lock().clone()
    }

    /// This install's server-assigned device id, if it has one.
    pub fn device_id(&self) -> Option<String> {
        let id = self.sync_state.lock().data.device_id.clone();
        if id.is_empty() { None } else { Some(id) }
    }

    pub fn status_info(&self) -> SyncStatusInfo {
        let mut info = self.status.lock().clone();
        // A worker that panicked leaves `connected` stuck true, so the pill would
        // claim everything is synced while nothing is running. Report the truth.
        if crate::health::is_degraded() {
            info.connected = false;
        }
        let refused = {
            let outbox = self.outbox.lock();
            let in_flight = self.in_flight.lock();
            // What is on its way right now is not waiting.
            info.pending_count = outbox.due().iter().filter(|k| !in_flight.contains(*k)).count();
            outbox.refused()
        };
        let mut shown = refused.into_iter().filter(|r| !r.dismissed);
        info.skipped = shown
            .by_ref()
            .take(SKIPPED_HISTORY_LIMIT)
            .map(|r| SkippedEntry {
                client_id: r.key.split_once(':').map_or("", |(_, id)| id).to_string(),
                label: label_for(&self.app, &r.key),
                code: r.reason.code().to_string(),
                reason: r.reason.message(r.action).to_string(),
                at: r.at,
            })
            .collect();
        info.skipped_count = info.skipped.len() + shown.count();
        info
    }

    /// Everything this account still has on the server, as entry keys.
    ///
    /// "Remove from cloud" worked off this device's id_map, which only knows
    /// what this device pushed or pulled. A row another device wrote, or one
    /// this device has since forgotten, stayed on the server with nothing in
    /// the UI able to reach it — and an image row kept holding its storage,
    /// which is what made a cleared account still report bytes in use.
    ///
    /// Rows belonging to other members are skipped: entries are keyed by owner,
    /// so a tombstone of ours would not remove theirs, it would insert one
    /// carrying the same groups and take the item down for everybody.
    pub async fn server_entry_keys(&self) -> Result<Vec<String>, String> {
        Ok(self
            .server_entries()
            .await?
            .into_iter()
            .map(|(key, _)| key)
            .collect())
    }

    /// Account-wide counts by kind from the server's aggregate route, or `None`
    /// when the server is too old to have it - the caller then falls back to
    /// counting [`Self::server_entries`]. This is the fast path: one query on the
    /// server instead of paging every row down just to tally it here.
    pub async fn cloud_breakdown(&self) -> Result<Option<client::BreakdownResponse>, String> {
        let http = self
            .http
            .lock()
            .clone()
            .filter(|h| h.is_authenticated())
            .ok_or("not signed in")?;
        http.account_breakdown().await.map_err(String::from)
    }

    /// The same sweep, keeping each row's `kind` so the account screen can show
    /// what is in the cloud by type the way it does for this device.
    ///
    /// `kind` is one of the plaintext wire labels (`"text"`, `"image"`,
    /// `"file"`, `"html"`, `"note"`) - it is metadata the server routes on, not
    /// content, so counting by it costs no decryption. It is coarser than the
    /// local bar, which derives URL, document and folder from the content this
    /// device can read; the server cannot tell those apart and must not.
    pub async fn server_entries(&self) -> Result<Vec<(String, String)>, String> {
        let http = self
            .http
            .lock()
            .clone()
            .filter(|h| h.is_authenticated())
            .ok_or("not signed in")?;
        let me = self.current_user().map(|u| u.user_id);
        let mut after: Option<u64> = None;
        let mut keys: Vec<(String, String)> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        // Rows pushed in the same millisecond share a server_ts, and the cursor
        // is exclusive, so a page that cannot advance it would loop forever.
        for _ in 0..200 {
            let page = http.pull_entries(after, 500).await?;
            let next = page.next_cursor;
            for e in page.entries {
                if e.deleted_at.is_some() {
                    continue;
                }
                if let (Some(me), Some(owner)) = (me.as_deref(), e.user_id.as_deref()) {
                    if owner != me {
                        continue;
                    }
                }
                let kind = if e.entry_type == "note" {
                    "note"
                } else {
                    "clipboard"
                };
                let key = format!("{kind}:{}", e.client_id);
                if seen.insert(key.clone()) {
                    let label = e
                        .kind
                        .clone()
                        .filter(|k| !k.is_empty())
                        .unwrap_or_else(|| if kind == "note" { "note" } else { "text" }.to_string());
                    keys.push((key, label));
                }
            }
            match next {
                Some(c) if Some(c) != after => after = Some(c),
                _ => break,
            }
        }
        Ok(keys)
    }

    // ── Pending work and quitting ─────────────────────────────────

    /// Record `key` as having `kind` work running and return the guard that
    /// clears it, or `None` while the app quits: the work is then recorded for
    /// the next launch and not started.
    fn begin_work(&self, key: String, kind: WorkKind) -> Option<WorkGuard> {
        if self.quitting.load(std::sync::atomic::Ordering::SeqCst) {
            self.pending_work.lock().defer(&key, kind);
            return None;
        }
        Some(WorkGuard::begin(&self.pending_work, key, kind))
    }

    /// Every entry key the exit flush must keep with Keep history off: in the
    /// cloud or a group by this device's record, in the outbox, being pushed, or
    /// named by the pending-work record. `None` when
    /// one of those records would not read at load, which keeps everything.
    ///
    /// The caller holds the history lock, so no entry can land between this
    /// read and the write it feeds.
    pub fn keep_keys(&self) -> Option<HashSet<String>> {
        let mut keys = self.id_map.lock().keep_keys();
        keys.extend(self.outbox.lock().keep_keys());
        keys.extend(self.in_flight.lock().iter().cloned());
        keys.extend(self.pending_work.lock().keys());
        Some(keys)
    }

    /// Whether an upload or a blob download is running now.
    pub fn work_running(&self) -> bool {
        self.pending_work.lock().active() || !self.in_flight.lock().is_empty()
    }

    /// The app is quitting or restarting: start nothing new. An upload that
    /// comes due stays in the outbox, and a download is recorded for the next
    /// launch.
    pub fn begin_quit(&self) {
        self.quitting.store(true, std::sync::atomic::Ordering::SeqCst);
    }

    /// The quit did not happen after all (an update that failed to install).
    /// What was deferred meanwhile goes out with the next flush.
    pub fn end_quit(&self) {
        self.quitting.store(false, std::sync::atomic::Ordering::SeqCst);
    }

    /// Run the work the record names with no task behind it: left by the last
    /// run, or deferred while this one was quitting.
    ///
    /// A download is a row the cursor may already have passed, so it becomes a
    /// restore owed. Uploads are no longer recorded here; one left by an older
    /// build goes into the outbox as the user's own push.
    fn redrive_recovered_work(&self) {
        let (uploads, downloads) = {
            let work = self.pending_work.lock();
            (work.recovered(WorkKind::Upload), work.recovered(WorkKind::Download))
        };
        if !downloads.is_empty() {
            self.sync_state.lock().set_restore_owed(true);
            let mut work = self.pending_work.lock();
            for key in &downloads {
                work.forget(key, WorkKind::Download);
            }
        }
        if uploads.is_empty() {
            return;
        }
        if self.umk.lock().is_none() {
            return;
        }
        for key in uploads {
            let here = !matches!(find_item(&self.app, &key), Found::Gone);
            if here && !self.outbox.lock().contains(&key) {
                self.queue_upsert(&key, PushOrigin::UserInitiated);
            }
            self.pending_work.lock().forget(&key, WorkKind::Upload);
        }
    }

    /// A sweep found one of the account's own live rows already here, with no
    /// id_map row naming it: the map was lost or wiped, and the copy here is
    /// that row. Record it, so the entry is kept with Keep history off and the
    /// restore gap counts it as present instead of missing. Nothing else is
    /// taken from the row: the local copy is not touched.
    ///
    /// Only a row this account wrote and nothing here removed. A received
    /// row's authorship is settled by a real merge, which needs its group key.
    fn adopt_own_row(&self, key: &str, e: &crate::sync::client::PulledEntry) {
        if e.deleted_at.is_some() {
            return;
        }
        let Some(me) = self.self_user_id() else {
            return;
        };
        if e.user_id.as_deref() != Some(me.as_str()) {
            return;
        }
        if self.removed_this_run.lock().contains_key(key) {
            return;
        }
        let known = {
            let id_map = self.id_map.lock();
            id_map.get_server_id(key).is_some()
                || id_map.is_remote(key)
                || id_map.is_unpushed(key)
                || id_map.deleted_marker(key).is_some_and(|m| m.content_gone)
        };
        if known {
            return;
        }
        record_row(&self.id_map, &self.outbox, &self.in_flight, key, &e.server_id, &e.group_ids, false, None, None);
    }

    /// The settings round now running. See `commands::sync_settings`.
    pub fn settings_round(&self) -> u64 {
        self.settings_round.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// A settings round finished: snapshots taken before now are stale.
    pub fn bump_settings_round(&self) {
        self.settings_round.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }

    /// Ask React for a fresh settings snapshot, stamped with the current round.
    pub fn request_settings_snapshot(&self) {
        emit_collect_settings(&self.app, &self.settings_round);
    }

    /// Per-entry sync state keyed `"clipboard:{id}"` / `"note:{id}"`, for the
    /// cloud badge on entry cards.  Work in the outbox wins over an earlier ack:
    /// an entry that synced and then got edited offline is pending, not synced,
    /// and one whose last change the server would not take is refused.
    pub fn entry_states(&self) -> HashMap<String, &'static str> {
        let mut states: HashMap<String, &'static str> = self
            .id_map
            .lock()
            .entry_keys()
            .into_iter()
            .map(|key| (key, "synced"))
            .collect();
        let outbox = self.outbox.lock();
        states.extend(outbox.due().into_iter().map(|key| (key, "pending")));
        states.extend(outbox.refused().into_iter().map(|r| (r.key, "refused")));
        states
    }

    /// Why each refused item was refused, in the user's words, keyed like
    /// [`Self::entry_states`].
    pub fn refusal_reasons(&self) -> HashMap<String, &'static str> {
        let refused = self.outbox.lock().refused();
        refused.into_iter().map(|r| (r.key, r.reason.message(r.action))).collect()
    }

    /// Server label ids per entry, for the Sync screen's feed matching.
    pub fn entry_shares(&self) -> HashMap<String, Vec<String>> {
        self.id_map.lock().entry_shares()
    }

    /// When each item was shared into each group, keyed like [`Self::entry_shares`].
    /// One still waiting to go out counts from when the user shared it.
    pub fn share_times(&self) -> HashMap<String, HashMap<String, u64>> {
        let Some(signed) = self.signed() else { return HashMap::new() };
        let mut times = signed.share_times();
        // Not both locks at once: `record_row` takes them the other way round.
        let shares = self.entry_shares();
        let outbox = self.outbox.lock();
        for (key, groups) in shares {
            let Some(ticket) = outbox.ticket(&key) else { continue };
            let known = times.entry(key).or_default();
            for group in groups {
                known.entry(group).or_insert(ticket.touched_at);
            }
        }
        times
    }

    /// Entry keys another member wrote, for the direction glyph on group rows.
    pub fn remote_entries(&self) -> Vec<String> {
        self.id_map.lock().remote_entries()
    }

    /// Which account wrote each received entry, for the sender badge on group
    /// rows.
    pub fn entry_owners(&self) -> HashMap<String, String> {
        self.id_map.lock().entry_owners()
    }

    /// When each entry that arrived over the socket reached this device, by
    /// this machine's clock. See `IdMapData::entry_arrivals`.
    pub fn entry_arrivals(&self) -> HashMap<String, u64> {
        self.id_map.lock().entry_arrivals()
    }

    /// Whether another member wrote this entry. Anything that edits content has
    /// to ask first: a copy shared into a group is theirs, not ours to rewrite.
    /// Whether an incoming row speaks for the entry it names.
    ///
    /// True when it comes from the entry's author, or when nobody is on record
    /// yet and this row gets to establish them. False for a rival row - the same
    /// `client_id` under a different account - which is then dropped rather than
    /// merged.
    ///
    /// Rows that carry no `user_id` are always accepted: they predate the field,
    /// and refusing them would strand entries this device already holds.
    fn row_is_authoritative(&self, key: &str, e: &crate::sync::client::PulledEntry) -> bool {
        accepts_row(self.author_of(key).as_deref(), e.user_id.as_deref())
    }

    /// Who this device believes wrote `key`, or `None` when that is still open.
    ///
    /// Repairs one impossible state on the way past: this account recorded as
    /// the author of an entry also flagged as having arrived from someone else.
    /// Both cannot be true, and it is the fingerprint of the old last-write-wins
    /// behaviour - our own stray row landing after the author's and taking their
    /// name off it. The remote flag is the half that was never wrong (it is
    /// sticky, and only a group-key decrypt sets it), so the owner is the half
    /// that gets dropped, letting the author's next row put the right name back.
    fn author_of(&self, key: &str) -> Option<String> {
        // Read before taking the id_map lock: nothing else nests these two, and
        // this is the one place that would want both.
        let self_id = self.user.lock().as_ref().map(|u| u.user_id.clone());
        let mut id_map = self.id_map.lock();
        let recorded = id_map.owner_of(key);
        let author = resolve_author(
            recorded.as_deref(),
            id_map.is_remote(key),
            id_map.get_server_id(key).is_some(),
            self_id.as_deref(),
        );
        // Released as impossible: drop it from the record too, so the author's
        // next row can put the right name back rather than being refused by the
        // stale one.
        if author.is_none() && recorded.is_some() {
            id_map.clear_entry_owner(key);
        }
        author
    }

    pub fn is_remote_entry(&self, entry_type: &str, client_id: &str) -> bool {
        self.id_map.lock().is_remote(&format!("{entry_type}:{client_id}"))
    }

    /// The same question for a key that is already `"{kind}:{id}"`, which is
    /// the shape account-wide lists are built in.
    pub fn is_remote_key(&self, key: &str) -> bool {
        self.id_map.lock().is_remote(key)
    }

    /// Keys of the entries this account wrote, of the ones this device knows
    /// about. What every account-wide action builds its list from - see
    /// `IdMap::owned_keys`.
    pub fn owned_entry_keys(&self) -> Vec<String> {
        self.id_map.lock().owned_keys()
    }

    /// Record that our own entry was pulled back out of these groups, so each
    /// one keeps a placeholder where the item used to be. The entry itself is
    /// untouched: it is still ours, and still in whatever groups remain.
    pub fn mark_unshared(&self, key: &str, groups: Vec<String>) {
        let (entry_type, client_id) = key.split_once(':').unwrap_or(("clipboard", key));
        let entry_ts = self.local_entry_ts(entry_type, client_id);
        self.id_map.lock().mark_deleted(
            key,
            crate::sync::id_map::DeletedMarker {
                group_ids: groups,
                owner_id: None,
                deleted_at: now_ms(),
                by_author: true,
                content_gone: false,
                local_only: false,
                entry_ts,
                removed_by: self.self_user_id(),
                earlier: Vec::new(),
            },
        );
    }

    /// Items removed from a group, for the feed's placeholders.
    ///
    /// Fills in `entry_ts` on a record written before it was kept, whenever the
    /// item is still here to read it from - which is every removal that only
    /// took something out of a group rather than deleting it. Without this the
    /// placeholders already on disk keep sitting under the day they were removed
    /// while new ones sit with their items, and the feed reads as though the fix
    /// only half happened.
    ///
    /// On read rather than as a one-off rewrite: the value is derived from the
    /// entry, so there is nothing worth persisting, and a record whose copy has
    /// gone has no answer to persist anyway - those keep falling back to
    /// `deleted_at`, which is the only time they have.
    pub fn deleted_markers(&self) -> HashMap<String, crate::sync::id_map::DeletedMarker> {
        let mut markers = self.id_map.lock().deleted_markers();
        for (key, marker) in markers.iter_mut() {
            if marker.entry_ts.is_some() {
                continue;
            }
            let (entry_type, client_id) =
                key.split_once(':').unwrap_or(("clipboard", key.as_str()));
            marker.entry_ts = self.local_entry_ts(entry_type, client_id);
        }
        markers
    }

    /// When the local copy of this item says it is from, so a placeholder can
    /// take the item's place in the feed rather than the removal's.
    ///
    /// The fields are the ones the feed sorts on - `timestamp` for a clipboard
    /// entry, `updated_at` for a note - because a placeholder has to sort where
    /// the row it replaces did. `None` once the copy has gone, which is why
    /// every caller reads this while it is still here.
    fn local_entry_ts(&self, entry_type: &str, client_id: &str) -> Option<u64> {
        let state = self.app.state::<crate::state::AppState>();
        if entry_type == "note" {
            state.notes.lock().find(client_id).map(|n| n.updated_at)
        } else {
            state.history.lock().find(client_id).map(|e| e.timestamp)
        }
    }

    /// This account's id, for the removals it performs itself.
    fn self_user_id(&self) -> Option<String> {
        self.current_user().map(|u| u.user_id)
    }

    /// An entry left a group — taken down by the group owner, or un-shared by
    /// whoever posted it. Either way the group stops carrying it.
    ///
    /// What that means depends on whose entry it is. Ours: it only leaves the
    /// group and the copy in our own history is untouched. Someone else's: the
    /// local copy goes too.
    ///
    /// Either way the group feed keeps a placeholder. Our own item leaving used
    /// to disappear without trace, so a group could not answer "what happened
    /// to the thing I posted here" — the row simply was not there any more.
    ///
    /// `removed_by` is the account that took it out. It is the one fact this
    /// side cannot know on its own, and everything the placeholder says is built
    /// from it: compared with our own id it gives "You", and compared with the
    /// author of the copy we hold it gives whether the author withdrew their own
    /// post or somebody moderated it.
    ///
    /// That second comparison is made *here*, not upstream. `by_author` arrives
    /// on the wire as `author_id == removed_by`, and neither half of that pair
    /// is trustworthy: the event omits a field on older servers, which reads as
    /// "not the author", and the server's removal record has one row per (group,
    /// entry) so it names a single author while rows are keyed per account -
    /// meaning an owner clearing several accounts' rows under one `client_id`
    /// may have the removal recorded against somebody else's. Either way the
    /// reader was told a group owner had moderated something they took down
    /// themselves. This device holds exactly one copy and knows who wrote it, so
    /// it can answer the question about the copy actually in front of the user.
    /// The parameter survives as the fallback for when there is nothing to
    /// compare - no `removed_by`, or no session to name ourselves with.
    /// A member joined, left, was removed, or the group was deleted.
    ///
    /// Owns the reconcile as well as the notification because the two are
    /// ordered: the cached group list is what turns ids into names, and it is
    /// stale until reconcile has run. Names are read on both sides of it - a
    /// joiner is not in the cache yet, and a group that was left or deleted is
    /// gone from it afterwards - and the fresher answer wins.
    pub(crate) fn handle_membership_changed(
        self: &Arc<Self>,
        group_id: String,
        action: String,
        actor_id: String,
    ) {
        let before = self.membership_names(&group_id, &actor_id);
        let this = Arc::clone(self);
        tokio::runtime::Handle::current().spawn(async move {
            this.reconcile_groups().await;
            let after = this.membership_names(&group_id, &actor_id);
            this.note_membership_change(&group_id, &action, &actor_id, before, after);
        });
    }

    /// `(group name, that member's display name)` as currently cached.
    fn membership_names(&self, group_id: &str, user_id: &str) -> (Option<String>, Option<String>) {
        let groups = self.groups.lock();
        let Some(group) = groups.iter().find(|s| s.id == group_id) else {
            return (None, None);
        };
        let member = group
            .members
            .iter()
            .find(|m| m.user_id == user_id)
            .map(|m| m.display_name.clone());
        (Some(group.name.clone()), member)
    }

    fn note_membership_change(
        &self,
        group_id: &str,
        action: &str,
        actor_id: &str,
        before: (Option<String>, Option<String>),
        after: (Option<String>, Option<String>),
    ) {
        let group_name = after.0.or(before.0).unwrap_or_else(|| "a group".into());
        let actor_name = after.1.or(before.1).unwrap_or_else(|| "Someone".into());
        let me = self.current_user().map(|u| u.user_id).unwrap_or_default();
        let by_me = actor_id == me;

        // Doing it yourself is not news - you watched it happen and the screen
        // already changed under you. Losing your own membership is the one
        // exception, and it is the case this exists for.
        let (title, body) = match (action, by_me) {
            ("joined", false) => (
                format!("{actor_name} joined \"{group_name}\""),
                format!("They can now see what is shared in \"{group_name}\"."),
            ),
            ("left", true) => (
                format!("You are no longer in \"{group_name}\""),
                format!("Nothing new arrives from \"{group_name}\". Copies you already have stay on this device."),
            ),
            ("left", false) => (
                format!("{actor_name} left \"{group_name}\""),
                format!("They stop receiving anything new shared in \"{group_name}\"."),
            ),
            ("deleted", false) => (
                format!("\"{group_name}\" was deleted"),
                format!("The owner deleted \"{group_name}\". Copies you already have stay on this device."),
            ),
            _ => return,
        };

        // Each occurrence is its own row, so the id carries the time. One
        // change can still arrive twice - the same event reaches this device
        // down the group channel and the personal one - so a repeat within the
        // window below is the same news, not a second event.
        let key = format!("{group_id}:{action}:{actor_id}");
        let now = now_ms();
        {
            let mut noted = self.noted_activity.lock();
            if noted.get(&key).is_some_and(|at| now.saturating_sub(*at) < ACTIVITY_REPEAT_MS) {
                return;
            }
            noted.retain(|_, at| now.saturating_sub(*at) < ACTIVITY_REPEAT_MS);
            noted.insert(key, now);
        }
        crate::notifications::raise(
            &self.app,
            crate::notifications::Notification::new(
                format!("group-activity:{group_id}:{action}:{actor_id}:{now}"),
                crate::notifications::NotificationKind::GroupActivity,
                title,
            )
            .with_body(body)
            .with_data("group_id", group_id.to_string()),
        );
    }

    /// A group owner removed something this user had shared there.
    fn note_entry_taken_down(&self, group_id: &str, client_id: &str, entry_type: &str) {
        let group_name = self
            .groups
            .lock()
            .iter()
            .find(|s| s.id == group_id)
            .map(|s| s.name.clone())
            .unwrap_or_else(|| "a group".into());
        let what = if entry_type == "note" { "note" } else { "item" };
        crate::notifications::raise(
            &self.app,
            crate::notifications::Notification::new(
                // Keyed on the entry, so a repeat of the event cannot report the
                // same removal twice.
                format!("group-removed:{group_id}:{entry_type}:{client_id}"),
                crate::notifications::NotificationKind::GroupActivity,
                format!("A group owner removed your {what} from \"{group_name}\""),
            )
            .with_body("You still have your copy. It is only out of that group.")
            .with_data("group_id", group_id.to_string()),
        );
    }

    /// Someone accepted or declined an invite this user sent.
    ///
    /// Only the sender is told: on the receiving side the invite's own row is
    /// the record, and it is retired by `notifications_refresh`.
    pub(crate) fn note_invite_answered(&self, invite_id: &str, status: &str, group_id: &str) {
        let verb = match status {
            "accepted" => "accepted",
            "declined" => "declined",
            _ => return,
        };
        let group_name = self
            .groups
            .lock()
            .iter()
            .find(|s| s.id == group_id)
            .map(|s| s.name.clone())
            .unwrap_or_else(|| "a group".into());
        crate::notifications::raise(
            &self.app,
            crate::notifications::Notification::new(
                // One row per invite: the server sends a final answer once, and
                // a reconnect that replays it must not add a second line.
                format!("invite-answered:{invite_id}"),
                crate::notifications::NotificationKind::GroupActivity,
                format!("Your invite to \"{group_name}\" was {verb}"),
            )
            .with_data("group_id", group_id.to_string()),
        );
    }

    /// An item left one group. Returns whether anything changed here: a second
    /// delivery of the same removal finds nothing to do.
    pub fn drop_group_entry(
        &self,
        group_id: &str,
        client_id: &str,
        entry_type: &str,
        author_id: Option<&str>,
        removed_by: Option<String>,
    ) -> bool {
        use crate::state::app_state::AppState;

        let key = format!("{entry_type}:{client_id}");
        let is_remote = self.id_map.lock().is_remote(&key);
        // Read before either branch, because the remote one drops the copy.
        let entry_ts = self.local_entry_ts(entry_type, client_id);

        // A removal can arrive twice: live over the socket, then again from the
        // next pull, whose cursor has not passed it yet. The first delivery of
        // someone else's item drops our copy together with the record of who
        // wrote it, so the second finds an entry that is neither remote nor
        // authored by anyone else - and the branch below would take it for one
        // of ours and rewrite the placeholder as "You stopped sharing this item
        // here". With no copy here and nothing on record there is nothing left
        // to change, and the placeholder already written is the right one.
        if !is_remote
            && entry_ts.is_none()
            && self.id_map.lock().get_server_id(&key).is_none()
        {
            return false;
        }

        // Who wrote the copy this device holds: recorded for one we received,
        // and ourselves for one we wrote. That against `removed_by` is what
        // "the author took it down" means locally - see the note above on why
        // the wire's answer is not used when there is anything to compare.
        // Someone else's item with no author on record is never taken for ours:
        // the server's answer is the one left.
        let author = match is_remote {
            true => self.id_map.lock().owner_of(&key).or_else(|| author_id.map(str::to_string)),
            false => self.self_user_id(),
        };
        let by_author = removed_by.is_some() && removed_by == author;

        if !is_remote {
            let mut id_map = self.id_map.lock();
            id_map.taken_out_of(&key, group_id);
            // Ours, so no owner id: the badge reads "You", the same as it does
            // on a live card we posted. Only this group is named - the item is
            // still in every other group it was shared into.
            id_map.mark_deleted(
                &key,
                crate::sync::id_map::DeletedMarker {
                    group_ids: vec![group_id.to_string()],
                    owner_id: None,
                    deleted_at: now_ms(),
                    by_author,
                    content_gone: false,
                    local_only: false,
                    entry_ts,
                    removed_by,
                    earlier: Vec::new(),
                },
            );
            drop(id_map);
            log::info!(target: "sync", "merged a group removal: {key}, kept here");
            // Ours and not us: a group owner took it down. The Groups feed
            // shows a placeholder where it was, but only while the user happens
            // to be looking at that group - this is what tells them otherwise.
            if !by_author {
                self.note_entry_taken_down(group_id, client_id, entry_type);
            }
            let _ = self.app.emit(
                if entry_type == "note" {
                    "sync:notes-merged"
                } else {
                    "sync:history-merged"
                },
                serde_json::Value::Null,
            );
            return true;
        }

        // Another group of ours may still carry it. Then the copy stays, and only
        // this group gets a placeholder.
        let shares = self.id_map.lock().shares_for(&key);
        let elsewhere = still_shared(&shares, group_id, self.joined.lock().as_ref());
        if elsewhere {
            let mut id_map = self.id_map.lock();
            if !shares.iter().any(|s| s == group_id)
                && id_map.deleted_marker(&key).is_some_and(|m| m.names(group_id))
            {
                return false; // the same removal, delivered again
            }
            id_map.taken_out_of(&key, group_id);
        } else {
            let state = self.app.state::<AppState>();
            if entry_type == "note" {
                state.notes.lock().delete(client_id);
            } else {
                state.history.lock().remove(client_id);
            }
        }

        {
            let mut id_map = self.id_map.lock();
            id_map.mark_deleted(
                &key,
                crate::sync::id_map::DeletedMarker {
                    group_ids: vec![group_id.to_string()],
                    owner_id: author,
                    deleted_at: now_ms(),
                    by_author,
                    content_gone: !elsewhere,
                    local_only: false,
                    entry_ts,
                    removed_by,
                    earlier: Vec::new(),
                },
            );
            if !elsewhere {
                id_map.remove_entry(&key);
            }
        }

        log::info!(target: "sync", "merged a group removal: {key}");
        // Emitted even when nothing local changed: the Groups feed still gains
        // a placeholder row, and it refreshes off these two events.
        if entry_type == "note" {
            let _ = self.app.emit("sync:notes-merged", serde_json::Value::Null);
        } else {
            let _ = self.app.emit("sync:history-merged", serde_json::Value::Null);
        }
        true
    }

    /// The receipt for a removal that arrived over the socket.
    pub(crate) fn note_removal(&self, trace_id: Option<&str>, entry_type: &str, client_id: &str, changed: bool) {
        let (outcome, reason) = match changed {
            true => (Outcome::Applied, None),
            false => (Outcome::Skipped, Some(Reason::AlreadyHave)),
        };
        self.receipts.note(trace_id, &format!("{entry_type}:{client_id}"), outcome, reason, now_ms());
    }

    /// Forget the placeholders for one group. Returns how many went.
    pub fn clear_removed_in_group(&self, group_id: &str) -> usize {
        self.id_map.lock().clear_deleted_in_group(group_id)
    }

    /// Record the storage the account has left, from a fresh quota check.
    /// Clears the "full" latch when space has been freed.
    pub fn set_blob_budget(&self, used_bytes: u64, quota_bytes: u64) {
        *self.blob_budget.lock() = Some(quota_bytes.saturating_sub(used_bytes));
    }

    /// Forget the remaining-storage figure, so the next image asks the server
    /// again.  Called when the user retries by hand: they may have just freed
    /// group, and a stale zero would refuse every image without trying.
    pub fn invalidate_blob_budget(&self) {
        *self.blob_budget.lock() = None;
    }

    /// How many pushes are talking to the server right now.  A bulk upload
    /// looks stalled from the outside during a long image transfer, so the UI
    /// asks this before deciding nothing is happening.
    pub fn pushes_in_flight(&self) -> usize {
        self.in_flight.lock().len()
    }

    /// Send the refused items again. A deletion is retried even once dismissed:
    /// its item is gone from this device, so nothing else can ask for it. An
    /// item that is refused again is listed again.
    pub fn retry_refused(&self) -> usize {
        // The user may have freed space since these were refused.
        self.invalidate_blob_budget();
        let mut again = self.outbox.lock().refused();
        again.retain(|r| !r.dismissed || r.action == Action::Delete);
        // Before anything is sent, or an item refused again at once would be
        // cleared with the old list.
        self.clear_skipped();
        for r in &again {
            self.outbox.lock().enqueue(&r.key, r.action, now_ms());
            emit_queued(&self.app, &r.key);
            self.send(&r.key);
        }
        again.len()
    }

    /// Clear the list of refused items after the user has read it. The items
    /// stay marked as not synced.
    pub fn clear_skipped(&self) {
        self.outbox.lock().dismiss_refused();
        // The rolling row quotes that count, so leaving it behind would have
        // the centre reporting items the Account screen says no longer exist.
        let state = self.app.state::<crate::state::AppState>();
        let changed = state.notifications.lock().dismiss("sync-skipped");
        crate::notifications::commands::commit(&self.app, changed);
    }

    /// The cached group list (refreshed by [`Self::reconcile_groups`]).
    pub fn groups(&self) -> Vec<Group> {
        let mut groups = self.groups.lock().clone();
        // Until the server has answered this is the last run's list, and so is
        // its `has_key`: no key is held yet, which does not mean one is missing.
        if self.joined.lock().is_some() {
            self.stamp_keys(&mut groups);
        }
        groups
    }

    /// Drop the group list, here and on disk: nobody is signed in to see it.
    fn forget_groups(&self) {
        saved_groups::clear(&self.db);
        if !std::mem::take(&mut *self.groups.lock()).is_empty() {
            let _ = self.app.emit("group:list-changed", serde_json::Value::Null);
        }
    }

    /// For a restore that ended without a session. The user may have signed in
    /// by hand meanwhile, and that list is not this one's to drop.
    pub(crate) fn forget_groups_if_signed_out(&self) {
        if self.current_user().is_none() {
            self.forget_groups();
        }
    }

    /// Refresh `has_key` against the keyrings held right now.
    ///
    /// Not stored on the cached list: a key can land between two reads (the
    /// owner's app comes back, the retry loop succeeds), and a stale `false`
    /// would keep the UI refusing writes that would now work.
    fn stamp_keys(&self, groups: &mut [Group]) {
        let signed = self.signed();
        let rings = self.group_keys.lock();
        for group in groups.iter_mut() {
            group.has_key = match &signed {
                Some(signed) if !signed.group_is_old(&group.id) => signed.group_ready(&group.id),
                _ => matches!(rings.get(&group.id), Some(ring) if !ring.is_empty()),
            };
            for member in &mut group.members {
                member.security = signed.as_ref().and_then(|s| s.security(&member.user_id)).map(|p| p.state);
            }
        }
    }

    /// Flip a member's presence across every cached group they appear in,
    /// then tell the UI.  Driven by the `user:presence` WS event.
    pub(crate) fn apply_member_presence(&self, user_id: &str, online: bool) {
        let mut changed = false;
        {
            let mut groups = self.groups.lock();
            for group in groups.iter_mut() {
                for member in group.members.iter_mut() {
                    if member.user_id == user_id && member.online != online {
                        member.online = online;
                        changed = true;
                    }
                }
            }
        }
        if changed {
            let _ = self.app.emit(
                "group:presence-changed",
                serde_json::json!({ "user_id": user_id, "online": online }),
            );
        }
    }

    /// Mirror our own socket state onto our row in every cached group.
    ///
    /// Our presence reaches other members as a `user:presence` event, but our
    /// own copy of the member list came from a REST snapshot taken around the
    /// same moment the socket came up — so whichever landed last won, and it
    /// was routinely the snapshot saying we were offline while we sat there
    /// connected. This is the one presence fact this device knows for certain,
    /// so it stops asking the server for it.
    pub(crate) fn apply_self_presence(&self, online: bool) {
        let user_id = self.current_user().map(|u| u.user_id);
        if let Some(user_id) = user_id {
            self.apply_member_presence(&user_id, online);
        }
    }

    /// Spawn a background flush + delta pull on the sync runtime, then a restore
    /// sweep if one is due.  Called right after login so a freshly-signed-in
    /// device catches up without blocking the `sync_login` command's return.
    pub fn trigger_initial_sync(self: Arc<Self>) {
        let handle = self.handle.clone();
        handle.spawn(async move {
            // Recover group keyrings *before* pulling: they are memory-only, so
            // without this the first pull after a restart could not decrypt any
            // shared entry.
            self.reconcile_groups().await;
            // Groups are recovered either way — they are not what manual mode
            // holds. The personal half is: flushing here would send the very
            // queue the mode exists to keep, so it waits for Sync now.
            if *self.sync_mode.lock() == SyncMode::Manual {
                return;
            }
            if let Err(e) = self.flush_and_pull().await {
                log::warn!(target: "sync", "initial sync failed: {e}");
                // The restore check below is what brings back rows lost here,
                // so it must not wait for the next sign-in.
                self.restore_check_missed
                    .store(true, std::sync::atomic::Ordering::SeqCst);
                return;
            }
            self.restore_if_owed().await;
        });
    }

    /// Pull server-authored announcements and put them in the notification
    /// centre.
    ///
    /// The watermark is what makes dismissing stick. The server keeps no
    /// per-user read state - it answers "what is newer than this" - so a refresh
    /// that asked for the same window again would hand back rows the user had
    /// already cleared, and they would reappear on every reconnect.
    pub async fn pull_announcements(&self) {
        let Some(http) = self.http() else { return };
        let since = self.sync_state.lock().data.announcements_cursor;
        let Ok(list) = http.list_announcements(since).await else { return };

        let mut newest = since;
        for item in list.announcements {
            newest = newest.max(item.created_at);
            crate::notifications::raise_announcement(&self.app, item);
        }
        // Only after the rows are in the store: a crash between the two would
        // otherwise skip messages the user never saw.
        self.sync_state.lock().set_announcements_cursor(newest);
    }

    /// Start the reminder sweep: every half hour, look at the account's
    /// standing state and raise anything the user would want a nudge about.
    ///
    /// Unlike every other notification source, nothing *happens* to trigger
    /// these - they are true for as long as the user leaves them true, which is
    /// exactly what makes them worth a reminder and also what would make them
    /// nag. Each check buckets its notification id by day, so a condition that
    /// holds for a week produces seven rows at most, and the count inside a row
    /// stays current without alerting again (upsert keeps the read flag).
    ///
    /// Holds a `Weak` for the same reason the pull loop does: the sweep must
    /// not keep a signed-out client alive.
    pub fn spawn_reminder_loop(self: &Arc<Self>) {
        let weak = Arc::downgrade(self);
        self.handle.spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(REMINDER_SWEEP_INTERVAL_SECS)).await;
                let Some(sync) = weak.upgrade() else { break };
                if sync.user.lock().is_none() {
                    continue;
                }
                sync.check_suspension().await;
                if sync.is_suspended() {
                    continue;
                }
                sync.remind_manual_queue_waiting();
                sync.remind_storage_nearly_full().await;
            }
        });
    }

    /// Manual mode only sends when asked, so a queue can sit indefinitely with
    /// nothing on screen saying so unless the user opens the Account screen.
    fn remind_manual_queue_waiting(&self) {
        if *self.sync_mode.lock() != SyncMode::Manual {
            return;
        }
        let waiting = self.status_info().pending_count;
        if waiting == 0 {
            return;
        }
        let noun = if waiting == 1 { "item is" } else { "items are" };
        crate::notifications::raise(
            &self.app,
            crate::notifications::Notification::new(
                reminder_id("manual-queue"),
                crate::notifications::NotificationKind::Reminder,
                format!("{waiting} {noun} waiting to sync"),
            )
            .with_body("Automatic sync is off, so they stay on this device until you sync."),
        );
    }

    /// Running out of storage stops image sync, and the first sign of it is
    /// otherwise an entry that quietly never sends.
    async fn remind_storage_nearly_full(&self) {
        let Some(http) = self.http() else { return };
        let Ok(quota) = http.blob_quota().await else { return };
        if quota.quota_bytes == 0 {
            return;
        }
        // Refills the image-upload precheck too, so the request is not spent
        // only on this.
        self.set_blob_budget(quota.used_bytes, quota.quota_bytes);
        let used = quota.used_bytes as f64 / quota.quota_bytes as f64;
        if used < STORAGE_WARN_RATIO {
            return;
        }
        crate::notifications::raise(
            &self.app,
            crate::notifications::Notification::new(
                reminder_id("storage"),
                crate::notifications::NotificationKind::Reminder,
                format!("Storage is {}% full", (used * 100.0).round() as u64),
            )
            .with_body("Files and larger images stop syncing once it fills. Removing some of them from the cloud makes room."),
        );
    }

    /// Start the background pull loop: every 5 minutes, in any mode that syncs
    /// on its own, run a flush + delta pull. Holds only a `Weak` so the loop
    /// cannot keep a logged-out client
    /// (and its runtime) alive; it ends when the client is dropped.
    ///
    /// Realtime leans on the socket for both halves, but
    /// the socket only delivers what arrives while it is up: a push that queued
    /// on a transient failure, or an entry another device sent during a gap the
    /// reconnect handler did not cover, would otherwise wait for the user to
    /// refocus the window. A delta pull from `last_server_ts` is one request and
    /// returns nothing when the socket already kept up, so the cost of running
    /// it in realtime too is a single no-op request per interval. Manual is the
    /// only mode held back - it goes up only on an explicit Sync now.
    pub fn spawn_background_pull_loop(self: &Arc<Self>) {
        let weak = Arc::downgrade(self);
        self.handle.spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(BACKGROUND_PULL_INTERVAL_SECS)).await;
                let Some(sync) = weak.upgrade() else { break };
                let due = *sync.sync_mode.lock() != SyncMode::Manual
                    && sync.user.lock().is_some()
                    && !sync.is_suspended();
                if due {
                    if let Err(e) = sync.flush_and_pull().await {
                        log::warn!(target: "sync", "background pull: {e}");
                    }
                }
            }
        });
    }

    // ── Sync mode & send filters ──────────────────────────────────

    pub fn sync_mode(&self) -> SyncMode {
        *self.sync_mode.lock()
    }

    /// Update the in-memory mode (the command persists it to settings.json).
    pub fn set_sync_mode(&self, mode: SyncMode) {
        *self.sync_mode.lock() = mode;
    }

    pub fn send_filters(&self) -> HashMap<String, SendFilter> {
        self.send_filters.lock().clone()
    }

    /// Update one group's send filter in memory (the command persists the map).
    pub fn set_send_filter(&self, group_id: &str, filter: SendFilter) {
        self.send_filters
            .lock()
            .insert(group_id.to_string(), filter);
    }

    /// Re-read the filter map and mode from settings.json — called after a
    /// settings pull lands roamed filter values on disk.
    pub fn reload_local_sync_prefs(&self) {
        let (filters, mode) = load_local_sync_prefs(&self.app_data);
        *self.send_filters.lock() = filters;
        *self.sync_mode.lock() = mode;
    }

    /// Whether any of `group_ids` has this device's auto-copy toggle on.
    /// Read from settings.json each time — merges are rare and the toggle can
    /// be flipped from the UI at any moment.
    fn autocopy_enabled(&self, group_ids: &[String]) -> bool {
        if group_ids.is_empty() {
            return false;
        }
        let Ok(map) = crate::settings_file::read_map(&self.app_data.join("settings.json")) else {
            return false;
        };
        group_ids.iter().any(|sid| {
            map.get(&format!("group_autocopy:{sid}"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false)
        })
    }

    // ── Group key exchange ────────────────────────────────────────

    /// Derive this user's identity keypair `(private, public)` from the
    /// in-memory UMK.  Identical on every device; `None` when logged out.
    pub fn identity_keypair(&self) -> Option<(Zeroizing<[u8; 32]>, [u8; 32])> {
        let umk = self.umk_clone()?;
        Some(crypto::derive_identity_keypair(&umk))
    }

    /// Whether this device can encrypt for a group. The one gate on writing:
    /// commands refuse rather than push something the group cannot read.
    pub fn has_group_key(&self, group_id: &str) -> bool {
        match self.signed_in(group_id) {
            Some(signed) => signed.group_ready(group_id),
            None => self.group_current_key(group_id).is_some(),
        }
    }

    /// The current (newest) key for a group, if we hold its keyring.
    fn group_current_key(&self, group_id: &str) -> Option<[u8; 32]> {
        self.group_keys
            .lock()
            .get(group_id)
            .and_then(|ring| ring.first().copied())
    }

    /// Unwrap a pulled entry's CEK.  Our own entries carry a `"personal"` wrap
    /// under the UMK; group entries are tried against each carried group's
    /// keyring, newest key first (an AES-GCM auth failure just means "wrong
    /// key", so trial decryption is safe and epoch-free).
    /// Returns the entry's content key and whether it had to come from a group
    /// keyring. Our own entries always carry a "personal" wrap, so the group
    /// path means another member wrote this one — that flag is the direction
    /// the Groups rows show.
    fn unwrap_cek(
        &self,
        umk: &Zeroizing<[u8; 32]>,
        e: &crate::sync::client::PulledEntry,
    ) -> Option<(Zeroizing<[u8; 32]>, bool)> {
        let wraps: HashMap<String, String> = serde_json::from_str(&e.wrapped_keys).ok()?;
        // A personal wrap is only ours when the row is. Every member receives
        // our shared rows with their wraps intact, and one re-pushed under
        // another account would otherwise open as our own, non-remote item -
        // a replay of our content with their name on the row.
        let me = self.current_user().map(|u| u.user_id);
        let own_row = e.user_id.is_some() && e.user_id == me;
        if let (Some(w), true) = (wraps.get("personal"), own_row) {
            if let Ok(cek) = crypto::unwrap_key(umk, w) {
                return Some((cek, false));
            }
        }
        let keyrings = self.group_keys.lock();
        for sid in &e.group_ids {
            let (Some(w), Some(ring)) = (wraps.get(sid), keyrings.get(sid)) else {
                continue;
            };
            for key in ring {
                if let Ok(cek) = crypto::unwrap_key(key, w) {
                    return Some((cek, true));
                }
            }
        }
        None
    }

    // ── Group comments ────────────────────────────────────────────
    //
    // Comments are fetched when a thread is opened rather than merged into
    // local storage: they are small, only ever read in one place, and skipping
    // the local copy means a delete needs no tombstone and no merge rule.

    /// What a comment's ciphertext is bound to.
    ///
    /// The comment id would be the obvious binding, but the server assigns it
    /// after the write, so it does not exist yet at encrypt time. The thread
    /// does: a ciphertext lifted onto another entry, or into another group,
    /// fails to open.
    fn comment_aad(group_id: &str, client_id: &str, entry_type: &str) -> String {
        format!("{group_id}:{client_id}:{entry_type}")
    }

    /// Pull the user ids out of `@[Name](user-id)` spans.
    ///
    /// The markup lives inside the encrypted body, so this runs on this device
    /// and the server never learns who was tagged. The display name is carried
    /// along with the id deliberately: a comment is a record of what was said,
    /// so it keeps the name that was used, even after a rename.
    fn extract_mentions(body: &str) -> Vec<String> {
        let mut ids = Vec::new();
        let bytes = body.as_bytes();
        let mut i = 0;
        while let Some(at) = body[i..].find("@[") {
            let open = i + at;
            let Some(close) = body[open..].find("](") else {
                break;
            };
            let id_start = open + close + 2;
            let Some(end) = body[id_start..].find(')') else {
                break;
            };
            let id = &body[id_start..id_start + end];
            if !id.is_empty() && !ids.iter().any(|k: &String| k == id) {
                ids.push(id.to_string());
            }
            i = id_start + end + 1;
            if i >= bytes.len() {
                break;
            }
        }
        ids
    }

    /// Open one stored comment with the group keyring, newest key first.
    ///
    /// Returns `None` when no key in the ring opens it, which is what a member
    /// who joined after a rekey and never received the older key would see. One
    /// unreadable comment is dropped rather than failing the whole thread.
    pub(crate) async fn decrypt_comment(&self, c: &CommentOut) -> Option<GroupComment> {
        let body = if c.format == Some(3) {
            self.signed()?.open_comment(c).await?
        } else {
            let aad = Self::comment_aad(&c.group_id, &c.client_id, &c.entry_type);
            let ring = self.group_keys.lock().get(&c.group_id).cloned()?;
            ring.iter().find_map(|key| {
                let cek = crypto::unwrap_key(key, &c.wrapped_key).ok()?;
                crypto::decrypt(&cek, &c.encrypted_body, &aad).ok()
            })?
        };
        let mentions = Self::extract_mentions(&body);
        let is_mine = self
            .current_user()
            .is_some_and(|u| u.user_id == c.author_id);
        Some(GroupComment {
            id: c.id.clone(),
            group_id: c.group_id.clone(),
            client_id: c.client_id.clone(),
            entry_type: c.entry_type.clone(),
            author_id: c.author_id.clone(),
            body,
            mentions,
            created_at: c.created_at,
            is_mine,
        })
    }

    /// Post a comment on an entry in a group.
    pub async fn add_group_comment(
        &self,
        group_id: &str,
        client_id: &str,
        entry_type: &str,
        body: &str,
    ) -> Result<GroupComment, String> {
        let http = self
            .http
            .lock()
            .clone()
            .ok_or_else(|| "Not signed in".to_string())?;
        if let Some(signed) = self.signed_in(group_id) {
            let key = format!("{entry_type}:{client_id}");
            let author = self.id_map.lock().owner_of(&key).or_else(|| self.self_user_id());
            let out = signed.comment(group_id, &author.unwrap_or_default(), client_id, entry_type, body).await?;
            return self.decrypt_comment(&out).await.ok_or_else(|| "Could not read back the comment".to_string());
        }
        let group_key = self
            .group_current_key(group_id)
            .ok_or_else(|| {
                "This group has not handed you its key yet, so you cannot post here.".to_string()
            })?;

        // Same envelope as an entry: a fresh key per comment, wrapped under the
        // Group Key, so a rotation never strands what was written before it.
        let cek = crypto::random_key();
        let aad = Self::comment_aad(group_id, client_id, entry_type);
        let req = CreateCommentRequest {
            client_id: client_id.to_string(),
            entry_type: entry_type.to_string(),
            encrypted_body: crypto::encrypt(&cek, body, &aad)?,
            wrapped_key: crypto::wrap_key(&group_key, &cek)?,
        };
        let out = http.add_group_comment(group_id, &req).await?;
        self.decrypt_comment(&out)
            .await
            .ok_or_else(|| "Could not read back the comment".to_string())
    }

    /// One entry's thread, oldest first.
    pub async fn list_group_comments(
        &self,
        group_id: &str,
        client_id: &str,
        entry_type: &str,
    ) -> Result<Vec<GroupComment>, String> {
        let http = self
            .http
            .lock()
            .clone()
            .ok_or_else(|| "Not signed in".to_string())?;
        let rows = http
            .list_group_comments(group_id, client_id, entry_type)
            .await?;
        let mut thread = Vec::with_capacity(rows.len());
        for row in &rows {
            thread.extend(self.decrypt_comment(row).await);
        }
        Ok(thread)
    }

    /// Comment tallies for a whole group, for the chips on the feed.
    pub async fn group_comment_counts(
        &self,
        group_id: &str,
    ) -> Result<Vec<GroupCommentCount>, String> {
        let http = self
            .http
            .lock()
            .clone()
            .ok_or_else(|| "Not signed in".to_string())?;
        Ok(http
            .group_comment_counts(group_id)
            .await?
            .into_iter()
            .map(|c| GroupCommentCount {
                client_id: c.client_id,
                entry_type: c.entry_type,
                count: c.count,
                latest_at: c.latest_at,
            })
            .collect())
    }

    /// Delete a comment. The server decides whether this account may: its
    /// author, or the group owner.
    pub async fn delete_group_comment(
        &self,
        group_id: &str,
        comment_id: &str,
    ) -> Result<(), String> {
        let http = self
            .http
            .lock()
            .clone()
            .ok_or_else(|| "Not signed in".to_string())?;
        http.delete_group_comment(group_id, comment_id).await
    }

    /// Push again everything that was shared into a group before its key
    /// arrived.
    ///
    /// A group's key arrived: send what was waiting for it, and what a push held
    /// back because that key was missing.
    ///
    /// The wait is a state in the share record, so it survives a restart. Only
    /// entries we wrote: a received one never waits.
    ///
    /// Returns how many entries were waiting, so the arrival notification can
    /// say what actually moved rather than only that a key turned up.
    pub(crate) fn flush_pending_shares(self: &Arc<Self>, group_id: &str) -> usize {
        let waiting = self.id_map.lock().waiting_for(group_id);
        let mut sent = 0usize;
        for key in &waiting {
            if matches!(find_item(&self.app, key), Found::Gone) {
                continue;
            }
            {
                let mut outbox = self.outbox.lock();
                let due = outbox.ticket(key);
                // A refused row waits for the user, or it would be tried on
                // every launch, and a deletion has no use for the key.
                if outbox.contains(key) && due.is_none_or(|t| t.action == Action::Delete) {
                    continue;
                }
                // A new version even when one is due: a push already in the air
                // left this group out, and its answer must not clear the row.
                outbox.enqueue(key, Action::Upsert, now_ms());
            }
            emit_queued(&self.app, key);
            self.send(key);
            sent += 1;
        }
        sent
    }

    /// Send the shared entries still in the outbox. Run when the keys or the
    /// groups this device knows about changed: a push that found one missing is
    /// waiting for exactly that.
    fn send_held_shares(&self) {
        let due = self.outbox.lock().due();
        for key in due {
            if !self.id_map.lock().shares_for(&key).is_empty() {
                self.send(&key);
            }
        }
    }

    /// A group became readable. Worth a notification and not only the toast,
    /// because the wait is exactly the situation where the user is somewhere
    /// else: a toast fired while the window is hidden is a toast nobody saw, and
    /// the only other sign is a notice quietly disappearing.
    ///
    /// One row per group (`group-key:{id}`), so a later rekey - which is not the
    /// user becoming able to read anything - cannot raise a second one.
    fn note_group_readable(&self, group_id: &str, flushed: usize) {
        let group_name = self
            .groups()
            .into_iter()
            .find(|s| s.id == group_id)
            .map(|s| s.name)
            .unwrap_or_else(|| "a group".to_string());
        let body = match flushed {
            0 => "You can read it now, and share into it.".to_string(),
            1 => "You can read it now. The item you shared there has gone out.".to_string(),
            n => format!("You can read it now. {n} items you shared there have gone out."),
        };
        crate::notifications::raise_cued(
            &self.app,
            crate::notifications::Notification::new(
                format!("group-key:{group_id}"),
                crate::notifications::NotificationKind::GroupActivity,
                format!("\"{group_name}\" is ready"),
            )
            .with_body(body)
            .with_data("group_id", group_id.to_string()),
            Some(crate::notifications::Cue::Unlocked),
        );
    }

    /// A keyring we were handed did not match the fingerprint the owner
    /// published, so it was refused.
    ///
    /// A warning rather than activity, and durable rather than a toast: the
    /// group stays unreadable until somebody acts, and nothing the user does in
    /// the app will change it. Keyed on the group so repeated reconciles report
    /// it once.
    fn note_group_key_rejected(&self, group_id: &str, wrapped_by: &str) {
        let groups = self.groups();
        let group = groups.iter().find(|s| s.id == group_id);
        let group_name = group.map(|s| s.name.clone()).unwrap_or_else(|| "a group".to_string());
        let sender = group
            .and_then(|s| s.members.iter().find(|m| m.user_id == wrapped_by))
            .map(|m| m.display_name.clone())
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| "another member".to_string());
        crate::notifications::raise(
            &self.app,
            crate::notifications::Notification::new(
                format!("group-key-rejected:{group_id}"),
                crate::notifications::NotificationKind::SyncWarning,
                format!("Refused the key sent for \"{group_name}\""),
            )
            .with_body(format!(
                "It does not match the key the owner published, so it was not used. \
                 It came from {sender}. The group stays unreadable until the owner sends a new key."
            ))
            .with_data("group_id", group_id.to_string()),
        );
    }

    /// Say so when a member's security code is not the one known before. Once per
    /// new code.
    fn note_changed_codes(&self, signed: &SignedSync, groups: &[Group]) {
        for m in groups.iter().flat_map(|s| &s.members) {
            let Some(person) = signed.security(&m.user_id) else { continue };
            if !matches!(person.state, Security::Changed | Security::Disputed) {
                continue;
            }
            let name = Some(m.display_name.trim()).filter(|n| !n.is_empty()).unwrap_or("a member");
            let code = person.code.unwrap_or_default().replace(' ', "");
            crate::notifications::raise(
                &self.app,
                crate::notifications::Notification::new(
                    format!("security-code:{}:{code}", m.user_id),
                    crate::notifications::NotificationKind::SyncWarning,
                    format!("The security code of {name} changed"),
                )
                .with_body(
                    "This happens when someone resets their account. It can also mean that someone is posing as them. \
                     Open a group you share, find them under People, and compare codes before you share more.",
                ),
            );
        }
    }

    pub(crate) fn person_security(&self, user: &str) -> Result<PersonSecurity, String> {
        let person = self.signed().and_then(|s| s.security(user));
        person.ok_or_else(|| "There is no security code for this person.".to_string())
    }

    /// The user compared codes with this person. They get keys again if that had
    /// stopped.
    pub(crate) async fn confirm_person(self: &Arc<Self>, user: &str, code: &str) -> Result<PersonSecurity, String> {
        let signed = self.signed().ok_or("There is no security code for this person.")?;
        signed.confirm_person(user, code).await?;
        self.reconcile_groups().await;
        let _ = self.app.emit("group:updated", serde_json::Value::Null);
        self.person_security(user)
    }

    /// Somebody commented in a group, on something of ours or naming us.
    ///
    /// Comments used to be silent unless the thread happened to be open, which
    /// meant a reply to your own item reached you only if you went looking. Two
    /// cases are worth interrupting for and no others: a comment on an entry
    /// *we wrote*, and one that names us. A comment between two other people on
    /// a third person's item is conversation we are not in.
    ///
    /// The text is deliberately left out. The notification says who and where,
    /// which is enough to make someone open the thread, and keeps decrypted
    /// group content out of a store that outlives the entry it belongs to.
    pub(crate) fn note_comment(&self, c: &GroupComment) {
        if c.is_mine {
            return;
        }
        let me = self.current_user().map(|u| u.user_id);
        let mentions_me = me
            .as_deref()
            .is_some_and(|id| c.mentions.iter().any(|m| m == id));
        let ours = !self.is_remote_entry(&c.entry_type, &c.client_id);
        if !mentions_me && !ours {
            return;
        }
        let groups = self.groups();
        let group = groups.iter().find(|s| s.id == c.group_id);
        let group_name = group.map(|s| s.name.clone()).unwrap_or_else(|| "a group".to_string());
        let author = group
            .and_then(|s| s.members.iter().find(|m| m.user_id == c.author_id))
            .map(|m| m.display_name.clone())
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| "Someone".to_string());
        let what = if c.entry_type == "note" { "note" } else { "item" };
        let title = if mentions_me && !ours {
            format!("{author} mentioned you in \"{group_name}\"")
        } else {
            format!("{author} commented on your {what} in \"{group_name}\"")
        };
        crate::notifications::raise(
            &self.app,
            crate::notifications::Notification::new(
                // Keyed on the comment, so a reconnect replaying the event
                // cannot report the same reply twice.
                format!("group-comment:{}", c.id),
                crate::notifications::NotificationKind::GroupActivity,
                title,
            )
            .with_body("Open the group to read it.")
            .with_data("group_id", c.group_id.clone()),
        );
    }

    /// Wrap our copy of a group's keyring onto a pending invite we just sent.
    ///
    /// This is what makes a new member able to read the group the *instant* they
    /// accept, with nobody else online: the server moves the wrap onto their
    /// membership row as part of the accept. An invitee always has an account
    /// already - the invite route refuses an unknown address - so their identity
    /// key is normally registered by now.
    ///
    /// Best-effort on purpose. The invite is sent and valid without it, and the
    /// ordinary distribution path still covers the member once they join, so
    /// nothing here is worth failing the invite over.
    pub(crate) async fn attach_invite_key(self: &Arc<Self>, invite: &InviteOut) {
        let Some(http) = self.http.lock().clone() else {
            return;
        };
        if let (Some(signed), Some(user)) = (self.signed(), &invite.invitee_user_id) {
            let path = format!("/api/v1/invites/{}/admission", invite.id);
            let sent = signed
                .admit(&invite.group_id, user, |approval| {
                    let (http, path) = (&http, &path);
                    async move {
                        match approval {
                            Some(a) => http.send_route(reqwest::Method::PUT, path, &a).await,
                            None => Ok(()),
                        }
                    }
                })
                .await;
            if let Err(e) = sent {
                log::warn!(target: "sync", "approve invite {}: {e}", invite.id);
            }
        }
        let Some(json) = self.wrap_ring_for(&invite.group_id, invite.invitee_identity_pubkey.as_deref())
        else {
            return;
        };
        if let Err(e) = http.attach_invite_key(&invite.id, json).await {
            log::warn!(target: "sync", "attach invite key {}: {e}", invite.id);
        }
    }

    /// Wrap our whole keyring for one counterparty, as the JSON array the server
    /// stores opaquely. `None` whenever we cannot: no identity key of our own, no
    /// public key for them yet, an empty ring (we cannot read the group either),
    /// or a wrap failure.
    ///
    /// Shared by the two places that hand a key to somebody who is not yet a
    /// member - a pre-wrapped invite and an approved join request. Both are the
    /// same operation, and both are why a new member can read immediately instead
    /// of waiting for a keyholder's app to wake up.
    fn wrap_ring_for(&self, group_id: &str, counterparty_pubkey: Option<&str>) -> Option<String> {
        let (id_priv, _id_pub) = self.identity_keypair()?;
        let their_pub = counterparty_pubkey.and_then(decode_pubkey)?;
        let ring = self
            .group_keys
            .lock()
            .get(group_id)
            .cloned()
            .unwrap_or_default();
        if ring.is_empty() {
            return None;
        }
        let shared = crypto::x25519_shared_secret(&id_priv, &their_pub).ok()?;
        let mut wrapped: Vec<String> = Vec::with_capacity(ring.len());
        for key in &ring {
            match crypto::wrap_key(&shared, key) {
                Ok(w) => wrapped.push(w),
                Err(e) => {
                    log::warn!(target: "sync", "wrap group key for {group_id}: {e}");
                    return None;
                }
            }
        }
        serde_json::to_string(&wrapped)
            .inspect_err(|e| log::warn!(target: "sync", "keyring json {group_id}: {e}"))
            .ok()
    }

    /// Approve a join request, handing the Group Key over in the same call.
    ///
    /// The wrap is what makes approval one step rather than two: we are holding
    /// the ring right now, because we are the one approving, so the membership is
    /// created with a key already in it. If we cannot wrap - no ring yet, or the
    /// requester has not registered keys - the approval still goes through and
    /// they wait for a key like any other keyless member.
    ///
    /// The requester's public key comes from the server's own record of the
    /// request, never from the caller: the ring is wrapped to whoever that key
    /// belongs to, and a key handed in from the webview could be anyone's.
    pub(crate) async fn approve_join_request(
        self: &Arc<Self>,
        group_id: &str,
        request_id: &str,
    ) -> Result<(), String> {
        let http = self.http.lock().clone().ok_or("not signed in")?;
        let request = http
            .list_join_requests(group_id)
            .await?
            .into_iter()
            .find(|r| r.id == request_id)
            .ok_or("that request is no longer open")?;
        let wrapped = self.wrap_ring_for(group_id, request.identity_pubkey.as_deref());
        let approve = |admission| http.approve_join_request(group_id, request_id, wrapped.clone(), admission);
        match self.signed() {
            Some(signed) => signed.admit(group_id, &request.user_id, approve).await?,
            None => approve(None).await?,
        }
        Ok(())
    }

    /// Somebody asked to join a group we can approve for.
    ///
    /// Raised only for people who can act on it - the server only publishes it to
    /// them - and keyed on the request, so a reconnect replaying the event cannot
    /// report the same knock twice.
    pub(crate) fn note_join_requested(&self, group_id: &str, request_id: &str, who: &str) {
        let groups = self.groups();
        let group_name = groups
            .iter()
            .find(|s| s.id == group_id)
            .map(|s| s.name.clone())
            .unwrap_or_else(|| "a group".to_string());
        crate::notifications::raise(
            &self.app,
            crate::notifications::Notification::new(
                format!("group-join:{request_id}"),
                crate::notifications::NotificationKind::GroupInvite,
                format!("Somebody asked to join \"{group_name}\""),
            )
            .with_body(if who.is_empty() {
                "Let them in, or turn them down.".to_string()
            } else {
                format!("{who} is waiting. Let them in, or turn them down.")
            })
            .with_data("group_id", group_id.to_string())
            .with_data("group_name", group_name.clone())
            // request_id is what the Accept/Decline buttons act on, and the key
            // the same knock is resolved under once it is answered.
            .with_data("request_id", request_id.to_string()),
        );
    }

    /// Our own request was approved. The key came with it, so this is the point
    /// the group becomes readable rather than merely joined.
    pub(crate) fn note_join_approved(&self, group_id: &str, group_name: &str) {
        crate::notifications::raise_cued(
            &self.app,
            crate::notifications::Notification::new(
                format!("group-joined:{group_id}"),
                crate::notifications::NotificationKind::GroupActivity,
                format!("You are in \"{group_name}\""),
            )
            .with_body("Your request was approved.")
            .with_data("group_id", group_id.to_string()),
            Some(crate::notifications::Cue::Unlocked),
        );
    }

    /// Reconcile group keyrings with the server; refreshes the cached group
    /// list and returns it.
    ///
    /// For every group we belong to: recover our keyring by unwrapping the
    /// server-side `my_wrapped_group_keys` against the public key
    /// `my_wrapped_by` names, and check the newest key against the group's
    /// `key_fingerprint` before adopting it.
    ///
    /// Then, if we hold the ring, wrap it for every member who does not - owner
    /// or not. Handing a key over used to be the owner's job alone, which meant
    /// a member who joined while the owner's app was closed could neither read
    /// the group nor write to it until it opened. Every member already holds the
    /// key in memory, so the restriction never stopped anyone determined to leak
    /// it; widening it means somebody is nearly always online to help.
    ///
    /// **Minting stays the owner's**: a first key for a new group, or a new key
    /// prepended to the ring when `rekey_requested_at` says a member left. Older
    /// keys stay so history written under them remains readable.
    ///
    /// Members without a registered identity key are skipped and picked up next
    /// run. Idempotent, and safe to call on login, on `group:rekey`, and whenever
    /// membership changes: distribution only happens while someone lacks keys, so
    /// the rekey events it echoes back cannot loop.
    pub(crate) async fn reconcile_groups(self: &Arc<Self>) -> Vec<Group> {
        let _one = self.reconciling.lock().await;
        let Some(http) = self.http.lock().clone() else {
            return self.groups();
        };
        let Some((id_priv, _id_pub)) = self.identity_keypair() else {
            return self.groups();
        };
        let me = match self.current_user() {
            Some(u) => u.user_id,
            None => return self.groups(),
        };

        let server_groups = match http.list_groups().await {
            Ok(s) => s,
            Err(e) => {
                log::warn!(target: "sync", "reconcile groups: {e}");
                return self.groups();
            }
        };

        // Prune keyrings of groups that no longer exist (deleted / we left),
        // scrubbing the key bytes on the way out.
        {
            use zeroize::Zeroize;
            let server_ids: Vec<&str> = server_groups.iter().map(|s| s.id.as_str()).collect();
            self.group_keys.lock().retain(|id, ring| {
                let keep = server_ids.contains(&id.as_str());
                if !keep {
                    for key in ring.iter_mut() {
                        key.zeroize();
                    }
                }
                keep
            });
        }

        let signed = self.signed();
        // Read after the loop, which hands the v2 keys around first.
        let signed_groups = signed.as_ref().map(|_| server_groups.clone()).unwrap_or_default();
        let mut out = Vec::new();
        // Set when a group became readable on this install for the first time:
        // its earlier rows went past the cursor while they could not be opened.
        let mut key_arrived = false;
        // Set when a group got a key this process did not hold.
        let mut newly_keyed = false;
        for s in server_groups {
            let is_owner = s.owner_id == me;
            let has_list = signed.is_some() && s.list_revision > 0;
            let pubkey_of = |uid: &str| {
                s.members
                    .iter()
                    .find(|m| m.user_id == uid)
                    .and_then(|m| m.identity_pubkey.as_deref())
                    .and_then(decode_pubkey)
            };

            // ── Recover our keyring from the server-side wrapped copy ────
            // An empty wrap does NOT clear in-memory keys: a rekey clears the
            // non-owner wraps, and a member needs the old ring to keep reading
            // history written under it.
            let server_keyring: Vec<String> = s
                .my_wrapped_group_keys
                .as_deref()
                .and_then(|j| serde_json::from_str(j).ok())
                .unwrap_or_default();
            // Who wrapped it, and so whose public key opens it. Absent means the
            // owner, which was the only writer before handover was widened.
            let wrapper_id = s.my_wrapped_by.clone().unwrap_or_else(|| s.owner_id.clone());
            // Set when the server holds a wrap for us that opens to nothing. An
            // owner must not read that as "no key yet" and mint over it: the
            // wrap may have been overwritten by a member, and a fresh key would
            // strand every member's history behind a ring nobody holds.
            let mut server_wrap_unopenable = false;
            if !server_keyring.is_empty() {
                let wrapper_shared = pubkey_of(&wrapper_id)
                    .and_then(|p| crypto::x25519_shared_secret(&id_priv, &p).ok());
                if let Some(shared) = wrapper_shared {
                    let mut ring: GroupKeyring = Vec::with_capacity(server_keyring.len());
                    for wrapped in &server_keyring {
                        match crypto::unwrap_key(&shared, wrapped) {
                            Ok(key) => ring.push(*key),
                            Err(e) => log::warn!(target: "sync", "unwrap group key {}: {e}", s.id),
                        }
                    }
                    // Anyone may have written this ring, and the server cannot
                    // check what it stored - so we check it here. A wrong key
                    // unwraps perfectly and then decrypts nothing, which is the
                    // failure this catches. Our own writes need no check, and a
                    // group whose owner has not published a fingerprint yet
                    // cannot be checked at all.
                    let self_written = wrapper_id == me;
                    if ring.is_empty() {
                        server_wrap_unopenable = true;
                    }
                    let mismatch = match (&s.key_fingerprint, ring.first()) {
                        (Some(expected), Some(newest)) if !self_written => {
                            crypto::group_key_fingerprint(newest) != *expected
                        }
                        _ => false,
                    };
                    if mismatch {
                        use zeroize::Zeroize;
                        for key in ring.iter_mut() {
                            key.zeroize();
                        }
                        log::warn!(target: "sync", "group {} key fingerprint mismatch, refused", s.id);
                        let _ = self.app.emit(
                            "group:key-rejected",
                            serde_json::json!({ "group_id": s.id, "wrapped_by": wrapper_id }),
                        );
                        self.note_group_key_rejected(&s.id, &wrapper_id);
                    } else if !ring.is_empty() {
                        let mut guard = self.group_keys.lock();
                        let had = guard.get(&s.id).is_some_and(|r| !r.is_empty());
                        // Merged into what this process already holds, never
                        // swapped for it. A ring on the server is written by
                        // whoever wrapped for us, and a shorter one - the newest
                        // key alone - would otherwise drop the older keys that
                        // still open this group's history.
                        if let Some(held) = guard.get(&s.id) {
                            for key in held {
                                if !ring.contains(key) {
                                    ring.push(*key);
                                }
                            }
                        }
                        let changed = guard.get(&s.id) != Some(&ring);
                        if changed {
                            guard.insert(s.id.clone(), ring);
                        }
                        drop(guard);
                        if changed && !had && !has_list {
                            // Newly able to read this group — tell the UI so
                            // the feed refreshes without a manual reload, and
                            // send whatever was shared into it while we waited.
                            let _ = self.app.emit(
                                "group:key-received",
                                serde_json::json!({ "group_id": s.id, "is_owner": is_owner }),
                            );
                            newly_keyed = true;
                            let flushed = self.flush_pending_shares(&s.id);
                            // `had` is only ever about this process: the keyring
                            // is memory-only, so every launch re-unwraps it and
                            // every launch reaches here. Whether it is *news*
                            // is a durable question, and this is where it is
                            // asked. See bug #16.
                            let first = self.sync_state.lock().mark_group_announced(&s.id);
                            if first {
                                self.note_group_readable(&s.id, flushed);
                                key_arrived = true;
                            }
                        }
                    }
                }
            }

            // ── Mint if we own it, then wrap for whoever needs it ────────
            let needs_rekey = s.rekey_requested_at.is_some();
            let mut ring = self
                .group_keys
                .lock()
                .get(&s.id)
                .cloned()
                .unwrap_or_default();
            let mut minted = false;
            let had_no_key = ring.is_empty();
            if is_owner {
                if ring.is_empty() && server_wrap_unopenable {
                    // The server has a wrap for us and it does not open. That
                    // is damage, not absence, and minting would make it
                    // permanent. Report it and leave the ring alone.
                    log::warn!(target: "sync", "group {} own key wrap does not open, not re-minting", s.id);
                    let _ = self.app.emit(
                        "group:key-rejected",
                        serde_json::json!({ "group_id": s.id, "wrapped_by": wrapper_id }),
                    );
                } else if ring.is_empty() {
                    // Brand-new group, or one whose keys are unrecoverable
                    // because they only ever lived in memory.
                    ring.push(*crypto::random_key());
                    minted = true;
                } else if needs_rekey {
                    // New key on top; older keys stay so history remains
                    // readable. The departed member never sees the new one.
                    ring.insert(0, *crypto::random_key());
                    minted = true;
                }
                if minted {
                    self.group_keys.lock().insert(s.id.clone(), ring.clone());
                    if had_no_key {
                        newly_keyed = true;
                        self.flush_pending_shares(&s.id);
                    }
                }
            }

            // Also while a new key is owed: until it comes this is the group's
            // key, and a new member should not have to wait for the owner.
            if !ring.is_empty() {
                let mut wrapped_keyrings = Vec::new();
                for m in &s.members {
                    if m.has_group_key && !minted {
                        continue; // already holds the current ring
                    }
                    let Some(member_pub) = m.identity_pubkey.as_deref().and_then(decode_pubkey)
                    else {
                        continue; // hasn't registered keys yet — retried next run
                    };
                    // Wrapping for ourselves works too: X25519(priv, own_pub)
                    // is a valid shared secret, which is how a keyholder
                    // recovers its ring after a restart.
                    let Ok(shared) = crypto::x25519_shared_secret(&id_priv, &member_pub) else {
                        log::warn!(target: "sync", "refusing to wrap for {}: bad public key", m.user_id);
                        continue;
                    };
                    let mut wrapped: Vec<String> = Vec::with_capacity(ring.len());
                    let mut failed = false;
                    for key in &ring {
                        match crypto::wrap_key(&shared, key) {
                            Ok(w) => wrapped.push(w),
                            Err(e) => {
                                log::warn!(target: "sync", "wrap group key for {}: {e}", m.user_id);
                                failed = true;
                                break;
                            }
                        }
                    }
                    if failed {
                        continue;
                    }
                    match serde_json::to_string(&wrapped) {
                        Ok(json) => wrapped_keyrings.push(WrappedKeyringEntry {
                            user_id: m.user_id.clone(),
                            wrapped_group_keys: json,
                        }),
                        Err(e) => log::warn!(target: "sync", "keyring json for {}: {e}", m.user_id),
                    }
                }

                if !wrapped_keyrings.is_empty() {
                    // From the owner this sets the group's key, and a new one
                    // settles the rekey request. From a member it says which key
                    // this is, and the server drops one that was replaced.
                    let key_fingerprint = ring.first().map(|k| crypto::group_key_fingerprint(k));
                    let req = DistributeKeysRequest { wrapped_keyrings, key_fingerprint };
                    if let Err(e) = http.distribute_group_keys(&s.id, req).await {
                        log::warn!(target: "sync", "distribute group keys for {}: {e}", s.id);
                    }
                }
            }

            out.push(Group {
                is_owner: s.owner_id == me,
                // Stamped below, once the whole list is built.
                has_key: false,
                member_count: s.members.len() as u32,
                members: s
                    .members
                    .into_iter()
                    .map(|m| GroupMember {
                        user_id: m.user_id,
                        display_name: m.display_name,
                        avatar_url: m.avatar_url,
                        role: m.role,
                        has_group_key: if has_list { m.ring_key_number >= s.key_number } else { m.has_group_key },
                        online: m.online,
                        security: None,
                    })
                    .collect(),
                id: s.id,
                name: s.name,
                owner_id: s.owner_id,
                share_history: s.share_history,
                icon: s.icon,
                color: s.color,
                invite_code: s.invite_code,
                invite_expires_at: s.invite_expires_at,
                members_can_approve: s.members_can_approve,
                i_can_approve: s.i_can_approve,
                pending_join_requests: s.pending_join_requests,
            });
        }

        let mut arrived = HashSet::new();
        if let Some(signed) = &signed {
            arrived = signed.sync_groups(&signed_groups).await;
            for group in &mut out {
                // What the owner signed, not what the server says beside it.
                if let Some(signed) = signed.group_settings(&group.id) {
                    group.share_history = signed.share_history;
                    group.members_can_approve = signed.members_can_approve;
                }
            }
        }
        self.stamp_keys(&mut out);
        let before = std::mem::replace(&mut *self.groups.lock(), out.clone());
        let joined: HashSet<String> = out.iter().map(|s| s.id.clone()).collect();
        let known = self.joined.lock().replace(joined.clone());
        if before != out {
            saved_groups::save(&self.db, &me, &out);
            let _ = self.app.emit("group:list-changed", serde_json::Value::Null);
        }
        for id in &arrived {
            let is_owner = out.iter().any(|s| s.is_owner && s.id == *id);
            let _ = self.app.emit(
                "group:key-received",
                serde_json::json!({ "group_id": id, "is_owner": is_owner }),
            );
            newly_keyed = true;
            let flushed = self.flush_pending_shares(id);
            // The user's own new group is not news. See the v2 key above.
            if self.sync_state.lock().mark_group_announced(id) && !is_owner {
                self.note_group_readable(id, flushed);
                key_arrived = true;
            }
        }
        if let Some(signed) = &signed {
            self.note_changed_codes(signed, &out);
            self.offer_waiting(signed, &joined).await;
        }
        if newly_keyed {
            self.move_account_soon();
        }
        if newly_keyed || known != Some(joined) {
            self.send_held_shares();
        }
        if self.keys_pending(&out) {
            Arc::clone(self).spawn_key_retry();
        }
        // A group that shares its earlier items but has never been swept here
        // owes this device a backfill: the `group:history_opened` event only
        // reaches members who were running when the owner flipped it.
        let owed: Vec<String> = {
            let state = self.sync_state.lock();
            out.iter()
                .filter(|s| {
                    !s.is_owner && s.share_history && !state.has_history_backfilled(&s.id)
                })
                .map(|s| s.id.clone())
                .collect()
        };
        // Manual mode holds automatic personal pulls, so a key arrival there
        // only owes the sweep, for Sync now or Restore from cloud to run.
        if key_arrived && *self.sync_mode.lock() == SyncMode::Manual {
            self.sync_state.lock().set_restore_owed(true);
            key_arrived = false;
        }
        if !owed.is_empty() || key_arrived {
            let this = Arc::clone(self);
            self.handle.spawn(async move {
                if this.restore_sweep().await.is_ok() {
                    let mut state = this.sync_state.lock();
                    for id in owed {
                        state.mark_history_backfilled(&id);
                    }
                }
            });
        }
        out
    }

    /// Whether anyone is still waiting on a Group Key we could hand out or
    /// receive: a group we cannot read yet, or one where we hold the ring and
    /// some member does not.
    ///
    /// The second half is not owner-only, because handing a key over is not
    /// either. Whoever is running when a newcomer arrives is the one who helps.
    fn keys_pending(&self, groups: &[Group]) -> bool {
        groups.iter().any(|s| {
            !self.has_group_key(&s.id) || s.members.iter().any(|m| !m.has_group_key)
        })
    }

    /// Re-run reconcile on a backoff until nobody is waiting on a key.
    ///
    /// Reconcile is the whole fix here - it wraps the keyring for every member
    /// who lacks one, and recovers ours if the owner has since published it.
    /// What was missing was anything to run it again after the one attempt an
    /// event triggers. At most one loop runs at a time; the loop calls
    /// reconcile, which calls this, and the flag is what stops that recursing.
    fn spawn_key_retry(self: Arc<Self>) {
        use std::sync::atomic::Ordering;
        if self
            .key_retrying
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return; // a loop is already running
        }

        let handle = self.handle.clone();
        handle.spawn(async move {
            for attempt in 0..KEY_RETRY_MAX_ATTEMPTS {
                let delay =
                    KEY_RETRY_BACKOFF_SECS[attempt.min(KEY_RETRY_BACKOFF_SECS.len() - 1)];
                tokio::time::sleep(Duration::from_secs(delay)).await;

                // Logged out while we slept - there is nothing to distribute.
                if self.http.lock().is_none() {
                    break;
                }
                let groups = self.reconcile_groups().await;
                if !self.keys_pending(&groups) {
                    break;
                }
            }
            self.key_retrying.store(false, Ordering::SeqCst);
        });
    }

    /// `group:rekey` arrived: the server persisted a fresh wrapped keyring for
    /// us (or someone else, echoed back).  A plain reconcile recovers whatever
    /// changed; it cannot loop because reconcile only distributes while a
    /// member still lacks keys.
    pub(crate) fn handle_group_rekey(self: &Arc<Self>) {
        let this = Arc::clone(self);
        self.handle.spawn(async move {
            this.reconcile_groups().await;
        });
    }

    /// Note that `key` was removed here just now. See `removed_this_run`.
    fn note_removed(&self, key: &str) {
        self.removed_this_run.lock().insert(key.to_string(), Instant::now());
    }

    /// Claim `key` for a blob download, or `None` when one is already running.
    /// `owe` makes a download that ends without landing owe a restore sweep.
    fn claim_blob(&self, key: &str, owe: bool) -> Option<BlobClaim> {
        if !self.blob_merges.lock().insert(key.to_string()) {
            return None;
        }
        Some(BlobClaim {
            set: Arc::clone(&self.blob_merges),
            key: key.to_string(),
            owe: owe.then(|| Arc::clone(&self.sync_state)),
            done: false,
        })
    }

    fn images_dir(&self) -> Option<PathBuf> {
        self.app.path().app_data_dir().ok().map(|d| d.join("images"))
    }

    /// Download, decrypt, and materialize an image blob to the images dir, then
    /// upsert the entry into history.  Runs on the background runtime because
    /// `merge_pulled` (its caller) is synchronous.  A download failure (e.g. a
    /// blob owned by another Live Share member — download URLs are owner-only)
    /// is logged and skipped, not fatal; `claim` decides whether it owes a
    /// restore sweep, and `None` (a duplicate carrying newer metadata) owes none.
    fn spawn_blob_image_merge(
        &self,
        http: Arc<SyncHttpClient>,
        key: FileKey,
        mut claim: Option<BlobClaim>,
        work: WorkGuard,
        meta: ImageMergeMeta,
    ) {
        let app = self.app.clone();
        let images_dir = self.images_dir();
        let id_map = Arc::clone(&self.id_map);
        let outbox = Arc::clone(&self.outbox);
        let in_flight = Arc::clone(&self.in_flight);
        let status = Arc::clone(&self.status);
        let started = Instant::now();
        let removed = Arc::clone(&self.removed_this_run);
        let receipts = Arc::clone(&self.receipts);

        self.handle.spawn(async move {
            // Cleared when the task ends, after the id_map row is written.
            let _work = work;
            let key_name = format!("clipboard:{}", meta.client_id);
            let report = |outcome, reason| {
                receipts.note(meta.trace_id.as_deref(), &key_name, outcome, reason, now_ms());
            };
            let Some(dir) = images_dir else { return };
            // Checked again here, not only at merge: this is the line that
            // turns the id into a path, and it must not depend on every caller
            // remembering to.
            if !is_canonical_uuid(&meta.client_id) {
                return;
            }
            let path = image_path(&dir, &meta.client_id, &meta.mime);
            // Still on disk from before (a restore after history was lost, say).
            // It was written by `replace_atomic` below and ids are unique, so it
            // is this blob: no need to spend a download on it.
            if !path.exists() {
                let Ok(dl) = http.blob_download_url(&meta.blob_key).await else {
                    log::warn!(target: "sync", "image blob {} download-url failed (skipped)", meta.blob_key);
                    report(Outcome::Rejected, Some(Reason::BlobMissing));
                    return;
                };
                let Ok(cipher) = http.download_blob_bytes(&dl.presigned_get_url).await else {
                    report(Outcome::Rejected, Some(Reason::BlobMissing));
                    return;
                };
                let Ok(bytes) = key.open(&meta.client_id, &cipher) else {
                    log::warn!(target: "sync", "image blob {} decrypt failed", meta.client_id);
                    report(Outcome::Rejected, Some(Reason::DecryptFailed));
                    return;
                };
                if store_image(&dir, &meta.client_id, &meta.mime, &bytes).is_none() {
                    report(Outcome::Rejected, Some(Reason::StoreFailed));
                    return;
                }
            }

            let state = app.state::<crate::state::AppState>();
            let key = key_name.clone();
            // Deleted while this blob was downloading - a received item the user
            // removed from their devices, say. Re-adding the copy now resurrects
            // a row the delete already took out, and it races the delete's
            // authorship cleanup, so the item can come back looking like ours.
            // The deletion marker outlives the copy, so it is what we ask.
            if id_map
                .lock()
                .deleted_marker(&key)
                .is_some_and(|m| m.content_gone)
            {
                BlobClaim::land(&mut claim);
                report(Outcome::Skipped, Some(Reason::HiddenHere));
                return;
            }
            // A personal item leaves no marker, so a delete or tombstone that
            // landed after this download began is asked about directly. One from
            // before it began does not count: that is a later share bringing the
            // item back.
            if removed_since(&removed.lock(), &key, started) {
                BlobClaim::land(&mut claim);
                report(Outcome::Skipped, Some(Reason::HiddenHere));
                return;
            }
            let merged = ClipboardEntry {
                id: meta.client_id.clone(),
                kind: EntryKind::Image,
                content: path.to_string_lossy().to_string(),
                timestamp: meta.created_at,
                pinned: meta.pinned,
                labels: meta.labels,
                name: meta.name,
                encrypted: false,
                content_hash: None,
            };
            if meta.autocopy {
                crate::clipboard::commands::copy_entry_suppressed(&app, &merged);
            }
            let owner = meta.owner_id.as_deref();
            record_row(&id_map, &outbox, &in_flight, &key, &meta.server_id, &meta.group_ids, meta.remote, owner, Some(meta.base));
            let _ = state.history.lock().upsert_synced(merged);
            status.lock().last_synced_at = Some(now_ms());
            BlobClaim::land(&mut claim);
            report(Outcome::Applied, None);
            state.history.lock().sort_recent();
            log::info!(target: "sync", "merged a downloaded image: {key}");
            let _ = app.emit("sync:history-merged", serde_json::Value::Null);
        });
    }

    /// Download, decrypt, and extract a file entry's archive blob into a
    /// per-entry dir under `received-files/`, then upsert the entry pointing at
    /// the extracted top-level paths. The counterpart to
    /// [`Self::spawn_blob_image_merge`]; a download or extract failure is logged
    /// and skipped, not fatal (same as an image blob owned by another member).
    fn spawn_blob_files_merge(
        &self,
        http: Arc<SyncHttpClient>,
        key: FileKey,
        mut claim: Option<BlobClaim>,
        work: WorkGuard,
        meta: FilesMergeMeta,
    ) {
        let app = self.app.clone();
        // One directory per entry, named by its id, so removing the entry
        // removes exactly its tree and nothing else under the root.
        let files_root = self
            .app
            .path()
            .app_data_dir()
            .ok()
            .map(|d| d.join("received-files"));
        let id_map = Arc::clone(&self.id_map);
        let outbox = Arc::clone(&self.outbox);
        let in_flight = Arc::clone(&self.in_flight);
        let status = Arc::clone(&self.status);
        let started = Instant::now();
        let removed = Arc::clone(&self.removed_this_run);
        let receipts = Arc::clone(&self.receipts);

        self.handle.spawn(async move {
            let _work = work;
            let key_name = format!("clipboard:{}", meta.client_id);
            let report = |outcome, reason| {
                receipts.note(meta.trace_id.as_deref(), &key_name, outcome, reason, now_ms());
            };
            // Same guard as the image path, for the same reason: `dest` is
            // replaced below, so it has to stay under `root`.
            if !is_canonical_uuid(&meta.client_id) {
                return;
            }
            let state = app.state::<crate::state::AppState>();
            // The entry is here and every file it points at is on disk: this
            // row is newer metadata for it (a pin, a label), not new content.
            // Keep the files, and spend no download re-extracting them over the
            // very paths the entry, and perhaps the clipboard, point at.
            // Read out first: the check below touches the disk, which can be a
            // slow or offline drive, and must not hold the history lock.
            let local = state
                .history
                .lock()
                .find(&meta.client_id)
                .filter(|e| e.kind == EntryKind::File)
                .map(|e| e.content.clone());
            let kept = local.filter(|c| files_all_present(c));
            let content = match kept {
                Some(content) => content,
                None => {
                    let Ok(dl) = http.blob_download_url(&meta.blob_key).await else {
                        log::warn!(target: "sync", "file blob {} download-url failed (skipped)", meta.blob_key);
                        report(Outcome::Rejected, Some(Reason::BlobMissing));
                        return;
                    };
                    let Ok(cipher) = http.download_blob_bytes(&dl.presigned_get_url).await else {
                        report(Outcome::Rejected, Some(Reason::BlobMissing));
                        return;
                    };
                    let Ok(bytes) = key.open(&meta.client_id, &cipher) else {
                        log::warn!(target: "sync", "file blob {} decrypt failed", meta.client_id);
                        report(Outcome::Rejected, Some(Reason::DecryptFailed));
                        return;
                    };
                    let Some(root) = files_root else { return };
                    let dest = root.join(&meta.client_id);
                    // Blocking file work, off the sync runtime's workers.
                    let extracted = tokio::task::spawn_blocking(move || extract_zip_to_dir(&bytes, &dest))
                        .await
                        .unwrap_or_else(|e| Err(e.to_string()));
                    let paths = match extracted {
                        Ok(paths) if !paths.is_empty() => paths,
                        Ok(_) => {
                            log::warn!(target: "sync", "file blob {} extracted to nothing", meta.client_id);
                            report(Outcome::Rejected, Some(Reason::StoreFailed));
                            return;
                        }
                        Err(e) => {
                            log::warn!(target: "sync", "file blob {} extract failed: {e}", meta.client_id);
                            report(Outcome::Rejected, Some(Reason::StoreFailed));
                            return;
                        }
                    };
                    paths
                        .iter()
                        .map(|p| p.to_string_lossy().to_string())
                        .collect::<Vec<_>>()
                        .join("\n")
                }
            };

            let key = key_name.clone();
            // Deleted while this blob was downloading - see the image merge for
            // why re-adding it now would resurrect a removed row and can hand it
            // back looking like ours. The deletion marker is what outlives the
            // copy, so it is what we ask.
            if id_map
                .lock()
                .deleted_marker(&key)
                .is_some_and(|m| m.content_gone)
            {
                BlobClaim::land(&mut claim);
                report(Outcome::Skipped, Some(Reason::HiddenHere));
                return;
            }
            // Removed after this download began; see the image merge.
            if removed_since(&removed.lock(), &key, started) {
                BlobClaim::land(&mut claim);
                report(Outcome::Skipped, Some(Reason::HiddenHere));
                return;
            }
            let merged = ClipboardEntry {
                id: meta.client_id.clone(),
                kind: EntryKind::File,
                content,
                timestamp: meta.created_at,
                pinned: meta.pinned,
                labels: meta.labels,
                name: meta.name,
                encrypted: false,
                content_hash: None,
            };
            if meta.autocopy {
                crate::clipboard::commands::copy_entry_suppressed(&app, &merged);
            }
            let owner = meta.owner_id.as_deref();
            record_row(&id_map, &outbox, &in_flight, &key, &meta.server_id, &meta.group_ids, meta.remote, owner, Some(meta.base));
            let _ = state.history.lock().upsert_synced(merged);
            status.lock().last_synced_at = Some(now_ms());
            BlobClaim::land(&mut claim);
            report(Outcome::Applied, None);
            state.history.lock().sort_recent();
            log::info!(target: "sync", "merged downloaded files: {key}");
            let _ = app.emit("sync:history-merged", serde_json::Value::Null);
        });
    }

    pub fn http(&self) -> Option<Arc<SyncHttpClient>> {
        self.http.lock().clone()
    }

    pub fn umk_clone(&self) -> Option<Zeroizing<[u8; 32]>> {
        self.umk.lock().clone()
    }
}

/// Resolve an image entry's raw bytes + MIME type.  `content` is either a
/// `data:<mime>;base64,…` URL (fresh capture) or an on-disk path (externalized).
fn read_image_bytes(content: &str) -> Result<(Vec<u8>, String), String> {
    if let Some(pos) = content.find(";base64,") {
        let mime = content.get(5..pos).unwrap_or("image/png").to_string();
        let raw = B64
            .decode(&content[pos + 8..])
            .map_err(|_| "The image could not be read. Try copying it again.".to_string())?;
        Ok((raw, mime))
    } else {
        let bytes = std::fs::read(content).map_err(|_| "The file could not be read. It may have been moved or deleted.".to_string())?;
        Ok((bytes, mime_from_path(content)))
    }
}

/// Guess an image MIME type from a file path extension.
fn mime_from_path(path: &str) -> String {
    let ext = std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    match ext.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        _ => "image/png",
    }
    .to_string()
}

/// File extension for an image MIME type (for the materialized filename).
fn image_path(dir: &std::path::Path, id: &str, mime: &str) -> PathBuf {
    dir.join(format!("{id}.{}", ext_for_mime(mime)))
}

/// Write a received image to disk. Atomic, because an entry is about to point at
/// the file, and a torn write would leave it with half an image.
fn store_image(dir: &std::path::Path, id: &str, mime: &str, bytes: &[u8]) -> Option<PathBuf> {
    let path = image_path(dir, id, mime);
    crate::health::replace_atomic(&path, bytes).ok().map(|()| path)
}

fn ext_for_mime(mime: &str) -> &'static str {
    match mime {
        "image/jpeg" | "image/jpg" => "jpg",
        "image/webp" => "webp",
        "image/gif" => "gif",
        "image/bmp" => "bmp",
        _ => "png",
    }
}

/// How many refused items the status snapshot names, for the Account screen to
/// show. The count still covers them all.
const SKIPPED_HISTORY_LIMIT: usize = 100;

pub(crate) fn format_bytes(bytes: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    const KB: f64 = 1024.0;
    let b = bytes as f64;
    if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

/// A reminder id bucketed to the current day.
///
/// Reminders describe a state rather than an event, so the same one is true on
/// every sweep. Folding the day into the id makes the store's own idempotence
/// do the rate limiting: repeats within a day land on the row that is already
/// there, and tomorrow gets a fresh one if the state is still true.
fn reminder_id(kind: &str) -> String {
    format!("reminder:{kind}:{}", now_ms() / (24 * 60 * 60 * 1000))
}

/// A short human label for an entry, used when telling the user which item
/// sync refused to send.
/// Whether a pulled row speaks for the entry it names.
///
/// Split out from [`SyncClient::row_is_authoritative`] so the rule can be tested
/// on its own. It decided a bug that cost attribution outright (see bug #8 in
/// `docs/bugfix-history.md`), and the failure was silent - the wrong answer
/// looked exactly like an ordinary merge.
///
/// A row with no `user_id` predates the field. Refusing those would strand
/// entries this device already holds, and they cannot be rival rows: the shape
/// this guards against is created by a client new enough to always send one.
fn accepts_row(author: Option<&str>, incoming: Option<&str>) -> bool {
    match (author, incoming) {
        (_, None) => true,
        (None, Some(_)) => true,
        (Some(author), Some(incoming)) => author == incoming,
    }
}

/// Write the id_map row for a merged `key`, before its copy lands in the store:
/// the other order left the entry in history with nothing naming it, and an
/// exit flush in that moment dropped it with Keep history off.
///
/// The server's group ids place a received entry under the group it came
/// through; the sender's label names say nothing about that. Not while the
/// outbox holds the entry or this device pushes it: what the user chose here is
/// newer than the pulled list, and writing that back would undo it. A row that
/// came through a group is marked remote and names who sent it.
fn record_row(
    id_map: &Mutex<IdMap>,
    outbox: &Mutex<Outbox>,
    in_flight: &Mutex<HashSet<String>>,
    key: &str,
    server_id: &str,
    group_ids: &[String],
    remote: bool,
    owner: Option<&str>,
    base: Option<Base>,
) {
    let mut id_map = id_map.lock();
    id_map.set_entry_at(key, server_id, base);
    if !outbox.lock().contains(key) && !in_flight.lock().contains(key) {
        id_map.merge_shares(key, group_ids);
    }
    if remote {
        id_map.mark_entry_remote(key);
        if let Some(owner) = owner {
            id_map.set_entry_owner(key, owner);
        }
    }
}

/// Tell React to send its settings snapshot, with the round it answers.
fn emit_collect_settings(app: &tauri::AppHandle, round: &std::sync::atomic::AtomicU64) {
    let round = round.load(std::sync::atomic::Ordering::SeqCst);
    let _ = app.emit("sync:collect-settings", serde_json::json!({ "round": round }));
}

/// Whether a restore sweep may merge the row for `key`: only when nothing of it
/// is here, and nothing here says it should stay away.
fn sweep_admits(
    key: &str,
    has_local: bool,
    keep_out: &HashSet<String>,
    removed: &HashMap<String, Instant>,
) -> bool {
    !has_local && !keep_out.contains(key) && !removed.contains_key(key)
}

/// Whether `key` was removed here at or after `started`, the moment a download
/// for it began.
fn removed_since(removed: &HashMap<String, Instant>, key: &str, started: Instant) -> bool {
    removed.get(key).is_some_and(|at| *at >= started)
}

/// How many of the account's own rows the server holds beyond the ones present
/// here: `owned` keys with a local copy, plus `own_downloading` own rows whose
/// download is running (those have no id_map row yet, so `owned` misses them).
fn restore_gap(total: usize, owned: &[String], present: &HashSet<String>, own_downloading: usize) -> usize {
    let own_present = owned.iter().filter(|k| present.contains(*k)).count() + own_downloading;
    total.saturating_sub(own_present)
}

/// Whether a restore sweep is due: one is owed, or a count rose past the mark
/// the last sweep left. An unknown gap (server unreachable) never triggers.
fn restore_due(owed: bool, missing: usize, gap: Option<usize>, mark: (usize, usize)) -> bool {
    owed || missing > mark.0 || gap.is_some_and(|g| g > mark.1)
}

/// The items of `had` that a complete walk over the account did not return,
/// with each group they were in. A group this account has left does not count:
/// its items are missing for that reason, and leaving already dealt with them.
fn withdrawn<'a>(
    had: &'a [(String, Vec<String>)],
    back: &HashSet<String>,
    joined: &HashSet<String>,
) -> Vec<(&'a str, &'a str)> {
    had.iter()
        .filter(|(key, _)| !back.contains(key))
        .flat_map(|(key, groups)| groups.iter().map(move |s| (key.as_str(), s.as_str())))
        .filter(|(_, group)| joined.contains(*group))
        .collect()
}

/// Whether an item taken out of `left` is still in another group we are in.
/// `joined` is `None` until the groups are known, and then every one counts.
fn still_shared(shares: &[String], left: &str, joined: Option<&HashSet<String>>) -> bool {
    shares.iter().any(|s| s != left && joined.is_none_or(|j| j.contains(s)))
}

/// Send the user's deletes on to sync.
///
/// With a client, every item gets a tombstone. With sync off, an item this
/// device knows is in the cloud gets a `local_only` marker instead, so the row
/// does not come back when sync returns (see `IdMap::mark_removed_offline`).
pub(crate) fn forward_deletes(
    app: &tauri::AppHandle,
    entry_type: EntryType,
    items: Vec<(String, Option<u64>)>,
) {
    if items.is_empty() {
        return;
    }
    let state = app.state::<crate::state::AppState>();
    // Held while the rows are written, so no client is built over them.
    let slot = state.sync_client.lock();
    if let Some(s) = slot.clone() {
        drop(slot);
        s.delete_entries(entry_type, items);
        return;
    }
    let Some(db) = state.db.get() else {
        return;
    };
    let queued: HashSet<String> = Outbox::keep_keys_in(db).unwrap_or_default().into_iter().collect();
    let mut map = IdMap::load(Arc::clone(db));
    let mut changed = false;
    for (id, ts) in items {
        let key = format!("{}:{id}", entry_type.as_str());
        changed |= map.mark_removed_offline(&key, ts, queued.contains(&key));
    }
    // One write for the whole batch, not one per item.
    if changed {
        map.persist();
    }
}

/// Who a device believes wrote an entry, from what it has on record.
///
/// Split out from [`SyncClient::author_of`] for the same reason as
/// [`accepts_row`]. `recorded` is the id_map's owner, `is_remote` its sticky
/// arrived-from-elsewhere flag, `known_locally` whether this device holds the
/// entry at all.
///
/// Returns `None` when authorship is open - either genuinely unknown, or
/// recorded impossibly and released. The second case is the repair: a remote
/// entry cannot have been written by this account, and that pairing is the
/// residue of the old last-write-wins behaviour.
fn resolve_author(
    recorded: Option<&str>,
    is_remote: bool,
    known_locally: bool,
    self_id: Option<&str>,
) -> Option<String> {
    match (recorded, self_id) {
        (Some(owner), Some(me)) if is_remote && owner == me => None,
        (Some(owner), _) => Some(owner.to_string()),
        // Nobody on record. An entry this device knows and has not flagged as
        // arriving from elsewhere is one we wrote - saying so is what stops the
        // takeover running the other way, somebody else's row claiming ours.
        (None, Some(me)) if !is_remote && known_locally => Some(me.to_string()),
        (None, _) => None,
    }
}

fn skip_label_for(entry: &ClipboardEntry) -> String {
    if let Some(name) = entry.name.as_ref().filter(|l| !l.trim().is_empty()) {
        return name.clone();
    }
    // The skipped list shows on the Account screen: a secret's text never.
    if entry.is_secret() {
        return crate::clipboard::secret::hint_for(entry).token.unwrap_or_else(|| "Secret".into());
    }
    match entry.kind {
        // Externalized images keep their file name in `content`; only an
        // inline data URL has nothing to name it by. "Image" on its own left
        // the user with no way to tell which one was skipped.
        EntryKind::Image if !entry.content.starts_with("data:") => {
            std::path::Path::new(&entry.content)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "Image".into())
        }
        EntryKind::Image => "Image".into(),
        EntryKind::File => entry
            .content
            .lines()
            .next()
            .and_then(|p| std::path::Path::new(p).file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "File".into()),
        _ => {
            let text: String = entry.content.trim().chars().take(40).collect();
            if text.is_empty() { "Clipboard item".into() } else { text }
        }
    }
}

/// Tell the user the server (or a limit checked here) will not take a change.
/// The refusal itself is already on the item's outbox row.
fn note_refusal(ctx: &PushCtx, key: &str, action: Action, why: Refusal) {
    // The type only: a label or a size would put content in the log.
    log::warn!(target: "sync", "{key} refused: {}", why.code());
    let label = label_for(&ctx.app, key);
    let reason = why.message(action);
    let _ = ctx.app.emit(
        "sync:entry-skipped",
        serde_json::json!({
            "client_id": key.split_once(':').map_or("", |(_, id)| id),
            "label": label,
            "code": why.code(),
            "reason": reason,
        }),
    );

    // One rolling row, not one per item. A single push can refuse hundreds of
    // entries at once (see SKIPPED_HISTORY_LIMIT above), and a feed of hundreds
    // of near-identical lines buries everything else in it. The count carries
    // the scale; the Account screen still lists them individually.
    let total = ctx.outbox.lock().refused().iter().filter(|r| !r.dismissed).count();
    let title = if total <= 1 {
        format!("{label} was not sent")
    } else {
        format!("{total} items were not sent")
    };
    crate::notifications::raise_rolling(
        &ctx.app,
        crate::notifications::Notification::new(
            "sync-skipped",
            crate::notifications::NotificationKind::SyncWarning,
            title,
        )
        .with_body(reason),
    );
}

/// The local copy an outbox row stands for.
enum Found {
    Clip(ClipboardEntry),
    Note(Note),
    /// In the database but not loaded: its row is sealed with a key this launch
    /// could not read. Not gone, so work for it waits.
    Locked,
    Gone,
}

/// Look up the item behind `key`. Takes the store's lock, so never call it
/// while holding `id_map`, `outbox` or `in_flight`.
fn find_item(app: &tauri::AppHandle, key: &str) -> Found {
    let state = app.state::<crate::state::AppState>();
    let (entry_type, id) = key.split_once(':').unwrap_or(("clipboard", key));
    let table = if entry_type == "note" {
        if let Some(note) = state.notes.lock().find(id).cloned() {
            return Found::Note(note);
        }
        "notes"
    } else {
        if let Some(entry) = state.history.lock().find(id).cloned() {
            return Found::Clip(entry);
        }
        "entries"
    };
    let stored = state.db.get().and_then(|db| {
        db.read("find a locked item", |c| {
            c.query_row(&format!("SELECT EXISTS (SELECT 1 FROM {table} WHERE id = ?1)"), [id], |r| {
                r.get::<_, bool>(0)
            })
        })
    });
    // A read that failed says nothing, and dropping the row would lose the push.
    if stored == Some(false) { Found::Gone } else { Found::Locked }
}

/// Whether the item behind `key` has a file to upload, and how long its text is.
/// Takes the store's lock, like [`find_item`], and copies nothing.
fn item_size(app: &tauri::AppHandle, key: &str) -> (bool, usize) {
    let state = app.state::<crate::state::AppState>();
    let (entry_type, id) = key.split_once(':').unwrap_or(("clipboard", key));
    if entry_type == "note" {
        return (false, state.notes.lock().find(id).map_or(0, |n| n.content.len()));
    }
    let history = state.history.lock();
    match history.find(id) {
        Some(e) if matches!(e.kind, EntryKind::Image | EntryKind::File) => (true, 0),
        Some(e) => (false, e.content.len()),
        None => (false, 0),
    }
}

impl From<&Note> for View {
    fn from(n: &Note) -> Self {
        Self {
            pinned: n.pinned,
            labels: n.labels.clone(),
            name: String::new(),
            title: n.title.clone(),
            text: n.content.clone(),
        }
    }
}

/// Clipboard content never changes, so it is no part of what can differ.
impl From<&ClipboardEntry> for View {
    fn from(e: &ClipboardEntry) -> Self {
        Self {
            pinned: e.pinned,
            labels: e.labels.clone(),
            name: e.name.clone().unwrap_or_default(),
            ..Self::default()
        }
    }
}

/// What to call the item behind `key` in a message.
fn label_for(app: &tauri::AppHandle, key: &str) -> String {
    match find_item(app, key) {
        Found::Clip(entry) => skip_label_for(&entry),
        Found::Note(note) if !note.title.trim().is_empty() => note.title,
        Found::Note(_) => "A note".into(),
        Found::Locked => "An item".into(),
        Found::Gone => "A deleted item".into(),
    }
}

/// Tell the UI that an item is waiting to go out.
fn emit_queued(app: &tauri::AppHandle, key: &str) {
    let (entry_type, client_id) = key.split_once(':').unwrap_or(("clipboard", key));
    let _ = app.emit(
        "sync:entry-queued",
        serde_json::json!({ "client_id": client_id, "entry_type": entry_type }),
    );
}

/// Why a blob did not go up. A server that could not be reached is a wait, not
/// a refusal: calling it "not sent" and dropping the entry is how an image
/// copied offline vanished for good.
enum BlobFail {
    Retry,
    Refused(Refusal),
}

/// A blob request that failed. Out of room is not a wait: it stays until the
/// user frees space, so `budget` is latched and the rest of the batch stops
/// asking.
fn blob_request_failed(e: &crate::sync::client::ApiError, budget: &BlobBudget) -> BlobFail {
    if e.status == Some(402) {
        *budget.lock() = Some(0);
        return BlobFail::Refused(Refusal::StorageFull);
    }
    // A transport failure (no host, no route) carries no status and reads as
    // transient - that is the offline case this recovers.
    log::warn!(target: "sync", "blob upload request failed: {e}");
    if e.is_permanent_rejection() {
        BlobFail::Refused(Refusal::from_error(e))
    } else {
        BlobFail::Retry
    }
}

/// A push that names an uploaded file confirms it. An older server wants to be
/// told first; [`push_uploaded`] finds that out once per session.
async fn confirm_if_needed(http: &SyncHttpClient, blob_key: &str) -> Result<(), BlobFail> {
    if !http.confirm_first.load(std::sync::atomic::Ordering::Relaxed) {
        return Ok(());
    }
    http.confirm_blob_upload(blob_key).await.map_err(|e| {
        log::warn!(target: "sync", "upload confirm failed: {e}");
        BlobFail::Retry
    })
}

/// Encrypt an image entry's bytes and upload them as a blob.  Returns
/// `(blob_key, ciphertext_size, descriptor_json)` — the descriptor (`{"mime":…}`)
/// is what gets stored inline as the entry's `encrypted_content`.
async fn upload_image_blob(
    http: &SyncHttpClient,
    enc_key: &[u8; 32],
    client_id: &str,
    content: &str,
    limit: u64,
    budget: &BlobBudget,
) -> Result<(String, u64, String), BlobFail> {
    // A local read or encrypt failure is about this file, not the network - it
    // will not fix itself on a retry.
    let (bytes, mime) =
        read_image_bytes(content).map_err(|_| BlobFail::Refused(Refusal::Unreadable))?;
    let ciphertext = crypto::encrypt_bytes(enc_key, &bytes, client_id)
        .map_err(|_| BlobFail::Refused(Refusal::Unreadable))?;
    let (blob_key, size) = upload_ciphertext(http, ciphertext, &mime, limit, budget).await?;
    let descriptor = serde_json::json!({ "mime": mime }).to_string();
    Ok((blob_key, size, descriptor))
}

/// Upload an encrypted file. Returns its key and size.
async fn upload_ciphertext(
    http: &SyncHttpClient,
    ciphertext: Vec<u8>,
    mime: &str,
    limit: u64,
    budget: &BlobBudget,
) -> Result<(String, u64), BlobFail> {
    let size = ciphertext.len() as u64;
    // The server enforces this too, but finding out from a 413 means the user
    // reads a raw error for something we could have measured before sending.
    if size > limit {
        return Err(BlobFail::Refused(Refusal::FileTooLarge));
    }
    // Refuse locally when the account is known to be out of room, so a bulk
    // upload asks the server once rather than once per file. Read out first so
    // the guard drops here (see the significant_drop lint note in Cargo.toml).
    let budget_left = *budget.lock();
    if budget_left.is_some_and(|remaining| size > remaining) {
        return Err(BlobFail::Refused(Refusal::StorageFull));
    }
    let checksum = crypto::sha256_hex(&ciphertext);
    let up = http
        .request_blob_upload(BlobUploadRequest {
            mime_type: mime.to_string(),
            size_bytes: size,
            checksum,
        })
        .await
        .map_err(|e| blob_request_failed(&e, budget))?;
    // The transfer and confirm run only once the request succeeded, so reaching
    // them means we had a connection that then dropped mid-upload: worth
    // another try rather than a "not sent".
    http.upload_blob_bytes(&up.presigned_put_url, ciphertext, mime)
        .await
        .map_err(|e| {
            log::warn!(target: "sync", "upload failed: {e}");
            BlobFail::Retry
        })?;
    confirm_if_needed(http, &up.blob_key).await?;
    if let Some(remaining) = budget.lock().as_mut() {
        *remaining = remaining.saturating_sub(size);
    }
    Ok((up.blob_key, size))
}

/// Total size of every file an entry names, recursing into folders. A folder
/// path's own metadata length is not its contents, so a plain `metadata().len()`
/// sum would let a large tree through the pre-archive gate.
fn total_input_bytes(content: &str) -> u64 {
    fn walk(path: &std::path::Path) -> u64 {
        let Ok(meta) = std::fs::symlink_metadata(path) else {
            return 0;
        };
        if meta.is_file() {
            meta.len()
        } else if meta.is_dir() {
            std::fs::read_dir(path)
                .map(|rd| rd.flatten().map(|e| walk(&e.path())).sum())
                .unwrap_or(0)
        } else {
            0 // symlink / special — not followed
        }
    }
    content
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|l| walk(std::path::Path::new(l)))
        .sum()
}

/// The file-entry counterpart to [`upload_image_blob`]: pack the entry's files
/// and folders into one ZIP, encrypt it, and store it as a single blob. Returns
/// `(blob_key, ciphertext_size, descriptor_json)`; the descriptor is a small
/// marker (the ZIP is self-describing) kept inline like every other entry.
async fn upload_files_blob(
    http: &SyncHttpClient,
    enc_key: &[u8; 32],
    client_id: &str,
    content: &str,
    limit: u64,
    budget: &BlobBudget,
) -> Result<(String, u64, String), BlobFail> {
    // A local read or archive failure is about these paths, not the network - it
    // will not fix itself on a retry.
    let archive =
        zip_paths_to_bytes(content).map_err(|_| BlobFail::Refused(Refusal::Unreadable))?;
    let ciphertext = crypto::encrypt_bytes(enc_key, &archive, client_id)
        .map_err(|_| BlobFail::Refused(Refusal::Unreadable))?;
    // Opaque ciphertext to the server; the MIME is just the container kind.
    let (blob_key, size) = upload_ciphertext(http, ciphertext, "application/zip", limit, budget).await?;
    let descriptor = serde_json::json!({ "archive": "zip" }).to_string();
    Ok((blob_key, size, descriptor))
}

/// A ZIP options value (deflate, no extra data). `SimpleFileOptions` is `Copy`,
/// so it is cheap to hand to each `start_file`/`add_directory` call.
fn zip_opts() -> zip::write::SimpleFileOptions {
    zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated)
}

/// Disambiguate a top-level archive name against those already used, the way a
/// file manager does (`name (2)`), so two sources sharing a basename don't clash
/// on extraction.
fn unique_top_name(base: &str, used: &mut std::collections::HashSet<String>) -> String {
    if used.insert(base.to_string()) {
        return base.to_string();
    }
    let (stem, ext) = match base.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
        _ => (base.to_string(), String::new()),
    };
    for n in 2.. {
        let candidate = format!("{stem} ({n}){ext}");
        if used.insert(candidate.clone()) {
            return candidate;
        }
    }
    unreachable!()
}

/// Pack every newline-separated path the entry names (files and, recursively,
/// folders) into an in-memory ZIP, preserving each top-level item's name and any
/// folder structure beneath it. Unreadable or non-regular entries are skipped;
/// an empty result is an error so nothing empty is ever uploaded.
fn zip_paths_to_bytes(content: &str) -> Result<Vec<u8>, String> {
    use std::io::Write;
    let mut buf = Vec::<u8>::new();
    {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(&mut buf));
        let opts = zip_opts();
        let mut used_top = std::collections::HashSet::<String>::new();
        let mut wrote = 0usize;
        for line in content.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let path = std::path::Path::new(line);
            let base = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "item".to_string());
            let top = unique_top_name(&base, &mut used_top);
            let Ok(meta) = std::fs::symlink_metadata(path) else {
                continue; // a path that vanished since capture — skip it
            };
            if meta.is_file() {
                let data =
                    std::fs::read(path).map_err(|_| "The file could not be read. It may have been moved or deleted.".to_string())?;
                zip.start_file(top, opts).map_err(|e| e.to_string())?;
                zip.write_all(&data).map_err(|e| e.to_string())?;
                wrote += 1;
            } else if meta.is_dir() {
                wrote += zip_dir_into(&mut zip, path, &top, opts)?;
            }
        }
        if wrote == 0 {
            return Err("The file could not be read. It may have been moved or deleted.".to_string());
        }
        zip.finish().map_err(|e| e.to_string())?;
    }
    Ok(buf)
}

/// Recursively add a directory's contents under `prefix`, preserving structure
/// (including empty directories). Returns how many files it wrote.
fn zip_dir_into<W: std::io::Write + std::io::Seek>(
    zip: &mut zip::ZipWriter<W>,
    dir: &std::path::Path,
    prefix: &str,
    opts: zip::write::SimpleFileOptions,
) -> Result<usize, String> {
    use std::io::Write;
    let mut wrote = 0usize;
    zip.add_directory(format!("{prefix}/"), opts)
        .map_err(|e| e.to_string())?;
    let rd = std::fs::read_dir(dir).map_err(|_| "The file could not be read. It may have been moved or deleted.".to_string())?;
    for entry in rd.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        let child = format!("{prefix}/{name}");
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_file() {
            let data = std::fs::read(&path).map_err(|_| "The file could not be read. It may have been moved or deleted.".to_string())?;
            zip.start_file(child, opts).map_err(|e| e.to_string())?;
            zip.write_all(&data).map_err(|e| e.to_string())?;
            wrote += 1;
        } else if meta.is_dir() {
            wrote += zip_dir_into(zip, &path, &child, opts)?;
        }
    }
    Ok(wrote)
}

/// Extract an archive into `dest` (replacing any prior extraction) and return
/// the extracted top-level paths, which become the file entry's content. Entry
/// names are validated with `enclosed_name`, so a crafted archive cannot write
/// outside `dest` (zip-slip).
/// True for the one shape an entry id may take on the wire: 36 lower-case
/// hex-and-dash characters, as `Uuid::to_string` writes them. Ids are minted
/// by the client (`Uuid::new_v4`), so anything else came from somewhere else.
pub(crate) fn is_canonical_uuid(id: &str) -> bool {
    id.len() == 36
        && uuid::Uuid::parse_str(id).is_ok_and(|u| u.to_string() == id)
}

/// Ceiling on what one received archive may expand to, in total and per
/// entry. The archive is bounded by [`Limits::blob_bytes`] on the wire, but a
/// declared size is a claim and a compression ratio is a choice: a small
/// archive can announce a 2^60-byte entry, and allocating for that is an abort.
const EXTRACT_TOTAL_LIMIT: u64 = 64 * 1024 * 1024;
const EXTRACT_ENTRY_LIMIT: u64 = 32 * 1024 * 1024;

fn extract_zip_to_dir(
    bytes: &[u8],
    dest: &std::path::Path,
) -> Result<Vec<std::path::PathBuf>, String> {
    // Opened before anything on disk is touched, so a hostile archive is
    // refused with the previous contents of `dest` intact.
    let mut archive =
        zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| format!("open archive: {e}"))?;
    let mut declared: u64 = 0;
    for i in 0..archive.len() {
        let file = archive.by_index_raw(i).map_err(|e| e.to_string())?;
        if file.size() > EXTRACT_ENTRY_LIMIT {
            return Err("archive entry too large".into());
        }
        declared = declared.saturating_add(file.size());
        if declared > EXTRACT_TOTAL_LIMIT {
            return Err("archive too large".into());
        }
    }
    // Into a staging folder beside `dest`, then renamed into place. Extracting
    // straight into `dest` emptied it first, so a failure half way (a full
    // disk, a file in use) left the entry pointing at a half-written tree, and
    // a quit mid-extract left it that way for good. Now `dest` changes only by
    // rename, once the new tree is whole.
    //
    // One extract at a time in the process: two rows for one id can both be
    // downloading, and the staging names below are fixed per id.
    static EXTRACT: Mutex<()> = Mutex::new(());
    let _one = EXTRACT.lock();
    let staging = sibling(dest, "incoming");
    let replaced = sibling(dest, "replaced");
    // Left by a run that stopped between the steps below.
    let _ = std::fs::remove_dir_all(&staging);
    let _ = std::fs::remove_dir_all(&replaced);
    let tops = match extract_zip_into(&mut archive, &staging, dest) {
        Ok(tops) => tops,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(e);
        }
    };
    // The swap. Between the two renames `dest` is briefly absent; a crash in
    // that moment leaves the new tree in `staging`, and the next download of
    // this entry extracts it again.
    let had_old = dest.exists();
    if had_old {
        if let Err(e) = std::fs::rename(dest, &replaced) {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(format!("replace {}: {e}", dest.display()));
        }
    }
    if let Err(e) = std::fs::rename(&staging, dest) {
        if had_old {
            let _ = std::fs::rename(&replaced, dest);
        }
        let _ = std::fs::remove_dir_all(&staging);
        return Err(format!("move {} into place: {e}", dest.display()));
    }
    let _ = std::fs::remove_dir_all(&replaced);
    Ok(tops)
}

/// `dest` with `.{tag}` on its name, beside it.
fn sibling(dest: &std::path::Path, tag: &str) -> std::path::PathBuf {
    let mut name = dest.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{tag}"));
    dest.with_file_name(name)
}

/// Whether every path a file entry names is on disk.
fn files_all_present(content: &str) -> bool {
    let mut paths = content.lines().filter(|l| !l.trim().is_empty()).peekable();
    paths.peek().is_some() && paths.all(|p| std::path::Path::new(p).exists())
}

/// Write every entry of `archive` under `into`, and return the top-level paths
/// as they will be once `into` is renamed to `dest`.
fn extract_zip_into(
    archive: &mut zip::ZipArchive<std::io::Cursor<&[u8]>>,
    into: &std::path::Path,
    dest: &std::path::Path,
) -> Result<Vec<std::path::PathBuf>, String> {
    use std::io::Read;
    std::fs::create_dir_all(into).map_err(|e| format!("create {}: {e}", into.display()))?;
    let mut tops: Vec<std::path::PathBuf> = Vec::new();
    let mut seen = std::collections::HashSet::<std::ffi::OsString>::new();
    let mut written: u64 = 0;
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel) = file.enclosed_name() else {
            continue; // absolute or `..`-escaping name — refuse it
        };
        if let Some(std::path::Component::Normal(top)) = rel.components().next() {
            if seen.insert(top.to_os_string()) {
                tops.push(dest.join(top));
            }
        }
        let out = into.join(&rel);
        if file.is_dir() {
            std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
        } else {
            if let Some(parent) = out.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            // The declared size was checked above; what actually inflates is
            // checked here, because the two need not agree.
            let mut data = Vec::new();
            file.by_ref()
                .take(EXTRACT_ENTRY_LIMIT + 1)
                .read_to_end(&mut data)
                .map_err(|e| e.to_string())?;
            if data.len() as u64 > EXTRACT_ENTRY_LIMIT {
                return Err("archive entry too large".into());
            }
            written = written.saturating_add(data.len() as u64);
            if written > EXTRACT_TOTAL_LIMIT {
                return Err("archive too large".into());
            }
            std::fs::write(&out, &data).map_err(|e| e.to_string())?;
        }
    }
    Ok(tops)
}

/// The one task sending an entry. Drops it out of the in-flight set however
/// [`send_entry`] ends - an answer, a quit, or a panic. Tracking it by hand left
/// items stuck on "pending" forever down the error paths.
struct InFlightGuard {
    set: Arc<Mutex<HashSet<String>>>,
    key: String,
    app: tauri::AppHandle,
    released: bool,
}

impl InFlightGuard {
    /// `None` when a task for this entry is already running.
    fn claim(
        set: &Arc<Mutex<HashSet<String>>>,
        key: &str,
        app: &tauri::AppHandle,
    ) -> Option<Self> {
        set.lock().insert(key.to_string()).then(|| Self {
            set: Arc::clone(set),
            key: key.to_string(),
            app: app.clone(),
            released: false,
        })
    }

    /// Give the claim up. Called with the outbox locked, so a change queued
    /// right after finds nobody sending and starts a task of its own.
    fn release(&mut self) {
        self.set.lock().remove(&self.key);
        self.released = true;
    }
}

/// A blob download in progress for one entry key, released however the task
/// ends.
///
/// While it is held the key counts as present, so a restore neither starts a
/// second download for it nor counts it as missing. A download from a pull or
/// live row that ends without its entry landing (no URL, a failed fetch or
/// decrypt) owes a restore sweep: the cursor has already moved past the row, so
/// nothing else would ever fetch it again.
struct BlobClaim {
    set: Arc<Mutex<HashSet<String>>>,
    key: String,
    /// Set for a pull or live download; a sweep's own failure owes nothing.
    owe: Option<Arc<Mutex<SyncStateStore>>>,
    /// True once the task reached an answer: upserted, or deliberately dropped.
    done: bool,
}

impl BlobClaim {
    /// The task reached an answer. A claim-less duplicate has nothing to mark.
    fn land(claim: &mut Option<Self>) {
        if let Some(c) = claim {
            c.done = true;
        }
    }
}

impl Drop for BlobClaim {
    fn drop(&mut self) {
        self.set.lock().remove(&self.key);
        if !self.done {
            if let Some(state) = &self.owe {
                state.lock().set_restore_owed(true);
            }
        }
    }
}

impl Drop for InFlightGuard {
    fn drop(&mut self) {
        if !self.released {
            self.set.lock().remove(&self.key);
        }
        // The success path emits its own event; this covers the others, which
        // would otherwise leave the old badge until something else refreshed it.
        emit_queued(&self.app, &self.key);
    }
}

/// Gives an uploaded image back when the entry that would have owned it never
/// lands on the server.
///
/// The object may be confirmed, and so cost the account's quota, before the row
/// that points at it exists. Only one ending leaves it in good hands: the server accepted the entry.
/// Every other one - a conflict, a dropped connection, a path nobody has written
/// yet - strands the object, because a retry reads the item again and uploads it
/// again, and the server's unreferenced sweep only collects it a week later.
///
/// So the release is a `Drop`, disarmed on the safe ending, for the same
/// reason [`InFlightGuard`] is one: it has to cover the paths that get added
/// after this comment. Releasing is best-effort - the server refuses (409) while
/// a live entry references the key, so it can never take an image away from an
/// entry that is using it, and nothing the user sees depends on it succeeding.
struct BlobReleaseGuard {
    http: Option<Arc<SyncHttpClient>>,
    /// Set while the object still needs giving back; `None` once disarmed.
    blob_key: Option<String>,
    size: u64,
    budget: BlobBudget,
}

impl BlobReleaseGuard {
    fn disarm(&mut self) {
        self.blob_key = None;
    }
}

impl Drop for BlobReleaseGuard {
    fn drop(&mut self) {
        let Some(key) = self.blob_key.take() else {
            return;
        };
        let Some(http) = self.http.clone() else {
            return;
        };
        // Drop cannot await, and this runs on the sync runtime's worker.
        let Ok(handle) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let (size, budget) = (self.size, Arc::clone(&self.budget));
        handle.spawn(async move {
            match http.release_blob_upload(&key).await {
                Ok(()) => {
                    // Those bytes are spendable again, so a bulk upload that hit
                    // a wall does not keep refusing images locally.
                    if let Some(remaining) = budget.lock().as_mut() {
                        *remaining = remaining.saturating_add(size);
                    }
                }
                Err(e) => log::warn!(target: "sync", "release stranded blob {key}: {e}"),
            }
        });
    }
}

/// What a push ended in.
enum Sent {
    /// The server has it.
    Accepted { server_id: String, server_ts: u64 },
    /// The server already holds something newer.
    Stale,
    /// Another device changed the item since the version this one started from.
    /// This is what the server has now.
    Newer(Box<crate::sync::client::PulledEntry>),
    Refused(Refusal),
    /// Nothing was decided: offline, signed out, or the server is down. The
    /// row stays for the next flush.
    Later,
    /// A group it is shared in has no key here yet, and sending without that
    /// group would take the item out of it.
    Held,
    /// The item is no longer on this device.
    Gone,
    /// v3: a group it is shared in has a newer key than the one it was sealed for.
    StaleKey,
}

/// What an accepted push leaves on record.
#[derive(Serialize, Deserialize)]
struct Went {
    /// The item as it was sent, and the groups it went to. Its `ts` is the
    /// server's, known once the answer is here.
    base: Base,
    /// See [`SharePlan::left`].
    left: Vec<String>,
}

/// Send what the outbox holds for `key`, and again for as long as the item
/// changed while the last push was in the air.
async fn send_entry(ctx: PushCtx, key: String, mut flight: InFlightGuard) {
    // Taken before anything is read or sent, so a bulk upload neither opens a
    // connection per image nor holds every item in memory at once.
    let (has_blob, bytes) = item_size(&ctx.app, &key);
    let _upload = match has_blob {
        true => Some(Arc::clone(&ctx.uploads).acquire_owned().await),
        false => None,
    };
    let kb = u32::try_from(bytes / 3 * 4 / 1024).unwrap_or(PREPARED_KB).clamp(PREPARED_MIN_KB, PREPARED_KB);
    let _memory = Arc::clone(&ctx.memory).acquire_many_owned(kb).await;
    let mut merges = 0;
    // Set once a push without a known row was sent again. See `Stale` below.
    let mut resent = false;
    loop {
        // A quit or a suspension that began while this waited: the row stays.
        if [&ctx.quitting, &ctx.suspended].iter().any(|f| f.load(std::sync::atomic::Ordering::SeqCst)) {
            return;
        }
        let mut ticket = {
            let outbox = ctx.outbox.lock();
            let Some(ticket) = outbox.ticket(&key) else {
                flight.release();
                return;
            };
            ticket
        };
        let due = ticket.rev;
        let signed = ctx.signed.as_ref().filter(|s| ticket.action == Action::Delete || !s.goes_old(&ctx, &key));
        let (mut sent, went) = match (signed, ticket.action) {
            (Some(signed), _) => signed.push(&ctx, &key, &mut ticket).await,
            (None, Action::Upsert) => push_item(&ctx, &key, ticket).await,
            (None, Action::Delete) => (push_tombstone(&ctx, &key, ticket).await, None),
        };
        // The groups changed since this device last read them.
        if ctx.signed.is_some() && matches!(sent, Sent::StaleKey | Sent::Refused(Refusal::NotAMember)) && merges < MERGE_TRIES {
            merges += 1;
            let sync = ctx.app.state::<crate::state::AppState>().sync_client.lock().clone();
            if let Some(sync) = sync {
                sync.reconcile_groups().await;
                continue;
            }
        }
        // With `NewerFormat` the server takes nothing old any more. Then the item
        // waits for the owner of its group.
        if matches!(sent, Sent::StaleKey) || (ctx.signed.is_some() && matches!(sent, Sent::Refused(Refusal::NewerFormat))) {
            sent = Sent::Later;
        }
        match sent {
            Sent::Accepted { server_id, server_ts } => {
                ctx.status.lock().last_synced_at = Some(now_ms());
                if ticket.action == Action::Delete {
                    settle_delete(&ctx.id_map, &ctx.outbox, &key, ticket.rev);
                } else {
                    let went = went.map(|mut went| {
                        went.base.ts = server_ts;
                        went
                    });
                    if settle_upsert(&ctx.id_map, &ctx.outbox, &key, ticket.rev, &server_id, went) {
                        emit_synced(&ctx.app, &key, &server_id);
                    }
                }
            }
            // A deletion wins over any change, so this one is on the server.
            Sent::Newer(_) if ticket.action == Action::Delete => {
                settle_delete(&ctx.id_map, &ctx.outbox, &key, ticket.rev);
            }
            Sent::Newer(current) => {
                let sync = ctx.app.state::<crate::state::AppState>().sync_client.lock().clone();
                let Some(sync) = sync.filter(|s| s.current_user().is_some()) else {
                    flight.release(); // signed out meanwhile
                    return;
                };
                // The same as if the change had just been pulled.
                sync.merge_pulled(std::slice::from_ref(&current), MergeSource::Pull);
                merges += 1;
                // The item is here and does not hold that version: it could not
                // be read. Asking again would get the same answer.
                let seen = ctx.id_map.lock().base_of(&key).map_or(0, |b| b.ts);
                let unread = seen < current.server_ts && matches!(find_item(&ctx.app, &key), Found::Clip(_) | Found::Note(_));
                if unread {
                    let recorded = ctx.outbox.lock().refuse(&key, ticket.rev, Refusal::Rejected, now_ms());
                    if recorded {
                        note_refusal(&ctx, &key, ticket.action, Refusal::Rejected);
                    }
                } else if merges == MERGE_TRIES {
                    flight.release();
                    return;
                }
            }
            Sent::Stale if ticket.action == Action::Delete => {
                settle_delete(&ctx.id_map, &ctx.outbox, &key, ticket.rev);
            }
            Sent::Stale => {
                // An item with no server id here was never pulled from another
                // device, so what the server holds is this device's own earlier
                // push, whose answer was lost. Sent once more with a new time,
                // it is accepted and this device learns the row's id.
                let known = ctx.id_map.lock().get_server_id(&key).is_some();
                let mut outbox = ctx.outbox.lock();
                if outbox.done(&key, ticket.rev) && !known && !resent {
                    resent = true;
                    outbox.enqueue(&key, Action::Upsert, now_ms());
                }
            }
            Sent::Refused(why) => {
                let recorded = ctx.outbox.lock().refuse(&key, ticket.rev, why, now_ms());
                if recorded {
                    note_refusal(&ctx, &key, ticket.action, why);
                }
            }
            Sent::Gone => {
                ctx.outbox.lock().done(&key, ticket.rev);
            }
            Sent::Later | Sent::Held | Sent::StaleKey => {
                {
                    let outbox = ctx.outbox.lock();
                    if outbox.ticket(&key).is_some_and(|t| t.rev != due) {
                        continue;
                    }
                    flight.release();
                }
                // The key may have arrived just before the claim was given up,
                // and whoever brought it left this row to the running task.
                if matches!(sent, Sent::Held) && ctx.can_send(&key) {
                    if let Some(again) = InFlightGuard::claim(&ctx.in_flight, &key, &ctx.app) {
                        flight = again;
                        continue;
                    }
                }
                return;
            }
        }
    }
}

/// Record that the server took version `rev`. False when the row went meanwhile
/// (the account changed), so the answer belongs to nobody here.
fn settle_upsert(
    id_map: &Mutex<IdMap>,
    outbox: &Mutex<Outbox>,
    key: &str,
    rev: u64,
    server_id: &str,
    went: Option<Went>,
) -> bool {
    let mut id_map = id_map.lock();
    let mut outbox = outbox.lock();
    if !outbox.contains(key) {
        return false;
    }
    // A deletion asked for meanwhile goes out next. Recording this push would
    // undo what the deletion wrote down about keeping the item here.
    if !outbox.is_delete(key) {
        let (left, base) = went.map(|w| (w.left, w.base)).unzip();
        let to = base.as_ref().map(|b| b.groups.clone()).unwrap_or_default();
        id_map.set_entry_at(key, server_id, base);
        if let Some(left) = left {
            id_map.shares_sent(key, &to, &left);
        }
    }
    outbox.done(key, rev);
    true
}

/// Merge the server's version of a note into the one here. `None` when there is
/// nothing of ours to keep: no such note, or no change since `old`.
///
/// Returns whether the result still has to be sent, and the id of the copy kept
/// of a note both sides rewrote.
fn merge_note(
    notes: &mut crate::notes::store::NoteStore,
    umk: &[u8; 32],
    id: &str,
    old: &Base,
    theirs: &View,
    their_time: u64,
    waiting: bool,
) -> Option<(bool, Option<String>)> {
    let mine = notes.find(id)?.clone();
    // In manual mode an edit waits in no queue, and is no less an edit.
    if !waiting && !old.text_changed(umk, id, &View::from(&mine)) {
        return None;
    }
    let merged = old.combine(umk, id, &View::from(&mine), theirs);
    let spare = merged.spare.map(|(title, content)| Note {
        title: conflict::spare_title(&title),
        content,
        labels: mine.labels.clone(),
        ..Note::new()
    });
    let copy = spare.as_ref().map(|n| n.id.clone());
    // The copy first: a crash between the two then loses nothing.
    if let Some(spare) = spare {
        notes.upsert_synced(spare);
    }
    notes.upsert_synced(Note {
        title: merged.view.title,
        content: merged.view.text,
        pinned: merged.view.pinned,
        labels: merged.view.labels,
        updated_at: mine.updated_at.max(their_time),
        ..mine
    });
    Some((merged.ours, copy))
}

/// Write down that the copy here now holds the server's version `e`, and queue
/// what is left of our change. `ours` says the copy still differs; `ticket` is
/// the push it was waiting on, as it was before the copy was read. Returns
/// whether anything has to be sent.
#[allow(clippy::too_many_arguments)]
fn settle_merge(
    id_map: &Mutex<IdMap>,
    outbox: &Mutex<Outbox>,
    key: &str,
    e: &crate::sync::client::PulledEntry,
    old_groups: &[String],
    new: Base,
    ours: bool,
    ticket: Option<Ticket>,
) -> bool {
    let mut id_map = id_map.lock();
    let mut outbox = outbox.lock();
    id_map.set_entry_at(key, &e.server_id, Some(new));
    // In manual mode the change was never asked to go out, and still is not.
    if !outbox.contains(key) || outbox.is_delete(key) {
        return false;
    }
    id_map.fold_shares(key, old_groups, &e.group_ids);
    let states = id_map.share_states(key);
    let same_groups = states.len() == e.group_ids.len()
        && e.group_ids.iter().all(|s| states.get(s) == Some(&ShareState::Shared));
    match ticket {
        Some(t) if !ours && same_groups => {
            outbox.done(key, t.rev);
            false
        }
        // Later than theirs, for a server that goes by the time alone.
        t => {
            let trace = t.map_or_else(uuid::Uuid::new_v4, |t| t.trace);
            outbox.enqueue_as(key, Action::Upsert, now_ms().max(e.updated_at + 1), trace);
            true
        }
    }
}

/// Another device deleted `key`, as version `ts`, and it stays here. A change
/// that was waiting goes out as one made after the deletion. One that was not
/// stays on this device alone.
fn settle_kept(id_map: &Mutex<IdMap>, outbox: &Mutex<Outbox>, key: &str, ts: u64, their_time: u64) {
    let mut id_map = id_map.lock();
    let mut outbox = outbox.lock();
    match outbox.ticket(key) {
        Some(t) if t.action == Action::Upsert => {
            id_map.move_base(key, ts);
            outbox.enqueue_as(key, Action::Upsert, now_ms().max(their_time + 1), t.trace);
        }
        _ => id_map.forget_server_id(key),
    }
}

/// Record that the tombstone for version `rev` is on the server.
///
/// A received item's copy was forgotten as it was deleted, and its authorship
/// is kept on purpose, so it can never later be taken for an unsynced local one
/// and published under this account. Only an owned item loses its whole record,
/// and only its server id when it is wanted there again already.
fn settle_delete(id_map: &Mutex<IdMap>, outbox: &Mutex<Outbox>, key: &str, rev: u64) {
    let mut id_map = id_map.lock();
    let mut outbox = outbox.lock();
    if !outbox.contains(key) {
        return;
    }
    let finished = outbox.done(key, rev);
    if id_map.is_remote(key) {
        return;
    }
    if finished {
        id_map.remove_entry(key);
    } else {
        id_map.forget_server_id(key);
    }
}

fn emit_synced(app: &tauri::AppHandle, key: &str, server_id: &str) {
    let (entry_type, client_id) = key.split_once(':').unwrap_or(("clipboard", key));
    let _ = if entry_type == "note" {
        app.emit("sync:note-synced", serde_json::json!({ "client_id": client_id }))
    } else {
        app.emit(
            "sync:entry-synced",
            serde_json::json!({ "client_id": client_id, "server_id": server_id }),
        )
    };
}

impl PushCtx {
    /// Where a push of `key` goes right now. See [`plan_shares`].
    fn plan(&self, key: &str) -> Option<SharePlan> {
        let states = self.id_map.lock().share_states(key);
        let joined = self.joined.lock().clone();
        let rings = self.group_keys.lock();
        plan_shares(
            &states,
            |group| rings.get(group).and_then(|ring| ring.first().copied()).map(Zeroizing::new),
            |group| joined.as_ref().is_some_and(|j| !j.contains(group)),
        )
    }

    /// Whether nothing holds a push of `key` back.
    fn can_send(&self, key: &str) -> bool {
        match &self.signed {
            Some(signed) => signed.plan(self, key).is_some(),
            None => self.plan(key).is_some(),
        }
    }
}

/// Push one request and read the server's answer for it.
async fn push_one(
    ctx: &PushCtx,
    http: &Arc<SyncHttpClient>,
    key: &str,
    ticket: Ticket,
    mut req: PushEntryRequest,
) -> Sent {
    let ms = now_ms().saturating_sub(ticket.touched_at).min(i32::MAX as u64);
    req.trace_id = Some(ticket.trace.to_string());
    req.ms = Some(ms);
    trace::step(Step::Sent, ticket.trace, key, ticket.action, Some(ms));
    let max_items = ctx.limits.lock().push_batch as usize;
    read_verdict(http.push_batched(req, max_items).await)
}

/// What an answer means for the item it is about.
fn read_verdict(verdict: Verdict) -> Sent {
    match verdict {
        Verdict::Accepted(a) => Sent::Accepted { server_id: a.server_id, server_ts: a.server_ts },
        Verdict::Conflict(c) if c.reason == "stale_update" => Sent::Stale,
        Verdict::Conflict(c) if c.reason == "newer_version" => {
            match c.current.map(serde_json::from_value) {
                Some(Ok(current)) => Sent::Newer(Box::new(current)),
                // Nothing to merge with. A pull brings it.
                _ => Sent::Later,
            }
        }
        Verdict::Conflict(c) if c.reason == "stale_group_key" => Sent::StaleKey,
        Verdict::Conflict(c) => Sent::Refused(Refusal::from_code(&c.reason)),
        Verdict::Silent => Sent::Later,
        Verdict::Failed(e) => {
            log::warn!(target: "sync", "push failed: {e}");
            if e.is_permanent_rejection() {
                Sent::Refused(Refusal::from_error(&e))
            } else {
                Sent::Later
            }
        }
    }
}

/// Push an item whose file was just uploaded. A server that wants the upload
/// confirmed first refuses it, once: the file is confirmed, the item goes out
/// again, and the rest of the session confirms as it uploads.
///
/// `push` sends the item and `confirm` reports whether the server took the
/// confirmation.
async fn push_uploaded<P: std::future::Future<Output = Sent>, C: std::future::Future<Output = bool>>(
    req: PushEntryRequest,
    confirm_first: &std::sync::atomic::AtomicBool,
    push: impl Fn(PushEntryRequest) -> P,
    confirm: impl Fn(String) -> C,
) -> Sent {
    let again = req.blob_key.clone().map(|blob| (blob, req.clone()));
    let sent = push(req).await;
    let (Sent::Refused(Refusal::InvalidBlob), Some((blob, req))) = (&sent, again) else {
        return sent;
    };
    if !confirm(blob).await {
        return sent;
    }
    let sent = push(req).await;
    if matches!(sent, Sent::Accepted { .. }) {
        confirm_first.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    sent
}

/// The groups a tombstone names: the ones the item was in, so members remove it
/// too. One this account has left is not named: the server takes the item out of
/// a group the tombstone leaves out, and would refuse the whole push for one the
/// item never reached.
fn tombstone_groups(ctx: &PushCtx, key: &str) -> Vec<String> {
    let mut group_ids = ctx.id_map.lock().shared_in(key);
    if let Some(joined) = ctx.joined.lock().as_ref() {
        group_ids.retain(|s| joined.contains(s));
    }
    group_ids
}

/// Send the tombstone for a deleted item.
async fn push_tombstone(ctx: &PushCtx, key: &str, ticket: Ticket) -> Sent {
    let Some(http) = ctx.http.as_ref().filter(|h| h.is_authenticated()) else {
        return Sent::Later;
    };
    let (entry_type, client_id) = key.split_once(':').unwrap_or(("clipboard", key));
    let group_ids = tombstone_groups(ctx, key);
    match tombstone_req(&ctx.umk, client_id, entry_type, group_ids, ticket.touched_at) {
        Some(req) => push_one(ctx, http, key, ticket, req).await,
        None => Sent::Later,
    }
}

/// An item read for sending, with nothing sealed yet.
struct Outgoing {
    req: PushEntryRequest,
    view: View,
    content: ItemContent,
    metadata: serde_json::Value,
}

/// Read an item as it is now. An error when there is nothing to send.
fn read_item(ctx: &PushCtx, key: &str, ticket: Ticket, limits: &Limits) -> Result<Outgoing, Sent> {
    let (req, view, content, metadata) = match find_item(&ctx.app, key) {
        Found::Gone => return Err(Sent::Gone),
        Found::Locked => return Err(Sent::Later),
        Found::Clip(entry) => {
            let metadata = serde_json::json!({
                "labels": entry.labels,
                "pinned": entry.pinned,
                "name": entry.name,
            });
            // Clipboard content is immutable: its capture time is created_at,
            // and the last-write-wins clock is when the change was made, so a
            // pin or label edit wins server-side.
            let req = bare_request(&entry.id, "clipboard", entry.kind.label(), entry.timestamp, ticket.touched_at, entry.pinned);
            (req, View::from(&entry), ItemContent::from(entry), metadata)
        }
        Found::Note(note) => {
            let metadata = serde_json::json!({
                "title": note.title,
                "labels": note.labels,
                "pinned": note.pinned,
            });
            // The time of the change, not only the note's own: pinning, labelling
            // or sharing a note leaves its time alone, and a note uploaded again
            // is older than the tombstone that took it off the cloud. The server
            // drops either as a stale update. The note keeps its own time here.
            let at = note.updated_at.max(ticket.touched_at);
            let req = bare_request(&note.id, "note", "note", note.created_at, at, note.pinned);
            (req, View::from(&note), ItemContent::Inline(note.content), metadata)
        }
    };
    // Checked here rather than left to the server, which would answer only after
    // the whole body had gone over the wire. A folder is measured before it is
    // archived, so a huge one is never zipped just to be refused; the upload's
    // ciphertext size is the second, exact gate.
    match &content {
        ItemContent::Inline(text) if text.len() > limits.inline_bytes() => {
            return Err(Sent::Refused(Refusal::EntryTooLarge));
        }
        ItemContent::Files(paths) if total_input_bytes(paths) > limits.blob_bytes => {
            return Err(Sent::Refused(Refusal::FileTooLarge));
        }
        _ => {}
    }
    Ok(Outgoing { req, view, content, metadata })
}

/// Read an item as it is now, encrypt it for the groups it is in now, and push
/// it. Returns what to put on record.
async fn push_item(ctx: &PushCtx, key: &str, ticket: Ticket) -> (Sent, Option<Went>) {
    if ctx.id_map.lock().is_remote(key) {
        return (Sent::Gone, None); // not ours to publish; see `queue_push`
    }
    let Some(plan) = ctx.plan(key) else {
        return (Sent::Held, None);
    };
    // Read before the item: see `merge_change`, which records a newer version
    // only once the item holds it.
    let base_ts = ctx.id_map.lock().base_of(key).map(|b| b.ts);
    let limits = *ctx.limits.lock();
    let Outgoing { mut req, view, content, metadata } = match read_item(ctx, key, ticket, &limits) {
        Ok(item) => item,
        Err(sent) => return (sent, None),
    };
    let Some(http) = ctx.http.as_ref().filter(|h| h.is_authenticated()) else {
        return (Sent::Later, None);
    };

    // One content key, wrapped once for this account and once per group, so a
    // single ciphertext serves all of them.
    let cek = crypto::random_key();
    req.wrapped_keys = match wrap_for(&ctx.umk, &plan, &cek) {
        Ok(json) => json,
        Err(e) => {
            log::warn!(target: "sync", "{} envelope: {e}", req.entry_type);
            return (Sent::Refused(Refusal::Rejected), None);
        }
    };
    req.base_ts = base_ts;
    req.group_ids = plan.to.iter().map(|(s, _)| s.clone()).collect();

    // Image and file entries store their (encrypted) bytes in a blob and keep
    // only a small descriptor inline; the rest keep content inline.
    let uploaded = match &content {
        ItemContent::Inline(_) => None,
        ItemContent::Image(c) => Some(upload_image_blob(http, &cek, &req.client_id, c, limits.blob_bytes, &ctx.budget).await),
        ItemContent::Files(c) => Some(upload_files_blob(http, &cek, &req.client_id, c, limits.blob_bytes, &ctx.budget).await),
    };
    let inline = match uploaded {
        None => match content {
            ItemContent::Inline(text) | ItemContent::Image(text) | ItemContent::Files(text) => text,
        },
        Some(Ok((blob_key, size, descriptor))) => {
            req.blob_key = Some(blob_key);
            req.blob_size = Some(size);
            descriptor
        }
        Some(Err(BlobFail::Retry)) => return (Sent::Later, None),
        Some(Err(BlobFail::Refused(why))) => return (Sent::Refused(why), None),
    };
    let mut blob_guard = BlobReleaseGuard {
        http: ctx.http.clone(),
        blob_key: req.blob_key.clone(),
        size: req.blob_size.unwrap_or(0),
        budget: Arc::clone(&ctx.budget),
    };

    let sealed = crypto::encrypt(&cek, &inline, &req.client_id)
        .and_then(|c| Ok((c, crypto::encrypt(&cek, &metadata.to_string(), &req.client_id)?)));
    (req.encrypted_content, req.encrypted_metadata) = match sealed {
        Ok(sealed) => sealed,
        Err(e) => {
            log::warn!(target: "sync", "{} encrypt: {e}", req.entry_type);
            return (Sent::Refused(Refusal::Rejected), None);
        }
    };
    let sent = push_uploaded(
        req,
        &http.confirm_first,
        |req| push_one(ctx, http, key, ticket, req),
        |blob| async move { http.confirm_blob_upload(&blob).await.is_ok() },
    )
    .await;
    if matches!(sent, Sent::Accepted { .. }) {
        blob_guard.disarm(); // the row owns the blob now
    }
    let groups = plan.to.into_iter().map(|(s, _)| s).collect();
    let client_id = key.split_once(':').map_or(key, |(_, id)| id);
    let base = Base::of(&ctx.umk, client_id, 0, groups, &view);
    (sent, Some(Went { base, left: plan.left }))
}

/// How an item's content travels.
enum ItemContent {
    Inline(String),
    /// A path, or a data URL for a fresh capture.
    Image(String),
    /// Newline-separated paths.
    Files(String),
}

impl From<ClipboardEntry> for ItemContent {
    fn from(entry: ClipboardEntry) -> Self {
        match entry.kind {
            EntryKind::Image => Self::Image(entry.content),
            EntryKind::File => Self::Files(entry.content),
            _ => Self::Inline(entry.content),
        }
    }
}

/// A push with everything the server reads in the clear, still to be sealed.
fn bare_request(
    client_id: &str,
    entry_type: &str,
    kind: &str,
    created_at: u64,
    updated_at: u64,
    pinned: bool,
) -> PushEntryRequest {
    PushEntryRequest {
        client_id: client_id.to_string(),
        entry_type: entry_type.to_string(),
        kind: kind.to_string(),
        created_at,
        updated_at,
        pinned,
        ..Default::default()
    }
}

/// The envelope: `cek` wrapped under the UMK (`"personal"`) and under the
/// current key of every group the plan sends to, as JSON.
fn wrap_for(umk: &[u8; 32], plan: &SharePlan, cek: &[u8; 32]) -> Result<String, String> {
    let mut wraps = serde_json::Map::new();
    wraps.insert("personal".into(), crypto::wrap_key(umk, cek)?.into());
    for (group, key) in &plan.to {
        wraps.insert(group.clone(), crypto::wrap_key(key, cek)?.into());
    }
    Ok(serde_json::Value::Object(wraps).to_string())
}

#[cfg(test)]
mod live_tests;
#[cfg(all(test, windows, feature = "live-tests"))]
mod signed_sync_live_tests;

#[cfg(test)]
mod ownership_tests {
    use super::{accepts_row, resolve_author};

    const ME: &str = "spec";
    const THEM: &str = "hasan";

    // ── Who does this device think wrote the entry ──────────────────

    #[test]
    fn a_recorded_author_stands() {
        assert_eq!(
            resolve_author(Some(THEM), true, true, Some(ME)).as_deref(),
            Some(THEM)
        );
    }

    #[test]
    fn an_entry_we_hold_and_never_flagged_remote_is_ours() {
        assert_eq!(
            resolve_author(None, false, true, Some(ME)).as_deref(),
            Some(ME)
        );
    }

    #[test]
    fn an_entry_we_have_never_seen_has_no_author_yet() {
        assert_eq!(resolve_author(None, false, false, Some(ME)), None);
    }

    #[test]
    fn we_cannot_be_the_author_of_something_that_came_from_elsewhere() {
        // The exact residue of bug #8: our own stray row landed after the
        // author's and took their name off the entry. Both cannot be true, and
        // the remote flag is the half that is never wrong.
        assert_eq!(resolve_author(Some(ME), true, true, Some(ME)), None);
    }

    #[test]
    fn signed_out_we_claim_nothing() {
        assert_eq!(resolve_author(None, false, true, None), None);
        // A recorded author still stands - it says nothing about us.
        assert_eq!(
            resolve_author(Some(THEM), true, true, None).as_deref(),
            Some(THEM)
        );
    }

    // ── Which rows are allowed to touch it ──────────────────────────

    #[test]
    fn the_author_may_update_their_own_entry() {
        assert!(accepts_row(Some(THEM), Some(THEM)));
    }

    #[test]
    fn a_rival_row_is_refused() {
        // The whole bug in one line: before this, arrival order decided, and
        // pull order (server_ts ascending) put the rival last every time.
        assert!(!accepts_row(Some(THEM), Some(ME)));
    }

    #[test]
    fn nobody_may_take_over_an_entry_of_ours() {
        assert!(!accepts_row(Some(ME), Some(THEM)));
    }

    #[test]
    fn an_unclaimed_entry_accepts_the_first_row_to_name_an_author() {
        assert!(accepts_row(None, Some(THEM)));
    }

    #[test]
    fn a_row_without_an_author_is_always_accepted() {
        // Predates the field. Refusing these would strand entries this device
        // already holds.
        assert!(accepts_row(Some(THEM), None));
        assert!(accepts_row(None, None));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An entry named to climb out of the destination is refused, and nothing
    /// lands outside it (zip-slip).
    #[test]
    fn an_archive_cannot_write_outside_its_folder() {
        use std::io::Write;
        let root = std::env::temp_dir().join(format!("rovertools-zipslip-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let mut buf = Vec::new();
        {
            let mut w = zip::ZipWriter::new(std::io::Cursor::new(&mut buf));
            w.start_file("../escaped.txt", zip_opts()).unwrap();
            w.write_all(b"x").unwrap();
            w.finish().unwrap();
        }
        let dest = root.join("out");
        let _ = extract_zip_to_dir(&buf, &dest);
        assert!(!root.join("escaped.txt").exists());
        assert!(!std::env::temp_dir().join("escaped.txt").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    fn keys(list: &[&str]) -> HashSet<String> {
        list.iter().map(|k| k.to_string()).collect()
    }

    // ── Restore sweep ───────────────────────────────────────────────

    #[test]
    fn a_sweep_never_touches_a_local_copy() {
        let none = HashMap::new();
        assert!(!sweep_admits("clipboard:a", true, &HashSet::new(), &none));
        assert!(sweep_admits("clipboard:a", false, &HashSet::new(), &none));
    }

    #[test]
    fn a_sweep_skips_queued_and_in_flight_keys() {
        let keep_out = keys(&["clipboard:queued", "note:in-flight"]);
        let none = HashMap::new();
        assert!(!sweep_admits("clipboard:queued", false, &keep_out, &none));
        assert!(!sweep_admits("note:in-flight", false, &keep_out, &none));
        assert!(sweep_admits("clipboard:other", false, &keep_out, &none));
    }

    #[test]
    fn a_sweep_skips_what_was_removed_this_run() {
        let removed = HashMap::from([("clipboard:a".to_string(), Instant::now())]);
        assert!(!sweep_admits("clipboard:a", false, &HashSet::new(), &removed));
    }

    #[test]
    fn a_download_started_before_a_removal_is_dropped() {
        let started = Instant::now();
        let removed_at = started + Duration::from_millis(5);
        let removed = HashMap::from([("clipboard:a".to_string(), removed_at)]);
        assert!(removed_since(&removed, "clipboard:a", started));
        assert!(!removed_since(&removed, "clipboard:b", started));
    }

    /// A removal, then the author sharing the item again: the download that
    /// share starts is newer than the removal and has to land.
    #[test]
    fn a_removal_before_a_download_started_does_not_block_a_reshare() {
        let removed_at = Instant::now();
        let started = removed_at + Duration::from_millis(5);
        let removed = HashMap::from([("clipboard:a".to_string(), removed_at)]);
        assert!(!removed_since(&removed, "clipboard:a", started));
    }

    #[test]
    fn owed_always_sweeps() {
        assert!(restore_due(true, 0, Some(0), (10, 10)));
        assert!(restore_due(true, 0, None, (0, 0)));
    }

    #[test]
    fn a_count_above_the_mark_sweeps() {
        assert!(restore_due(false, 3, Some(0), (2, 0)));
        assert!(restore_due(false, 0, Some(5), (0, 4)));
    }

    #[test]
    fn counts_at_or_below_the_mark_do_not() {
        assert!(!restore_due(false, 2, Some(4), (2, 4)));
        assert!(!restore_due(false, 0, Some(0), (2, 4)));
    }

    #[test]
    fn an_unknown_gap_never_triggers() {
        assert!(!restore_due(false, 0, None, (0, 0)));
    }

    fn scratch_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("rovertools-{tag}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("scratch dir");
        dir
    }

    fn records() -> (Mutex<IdMap>, Mutex<Outbox>) {
        let db = crate::storage::Db::open_in_memory();
        (Mutex::new(IdMap::load(Arc::clone(&db))), Mutex::new(Outbox::load(db)))
    }

    fn queue(outbox: &Mutex<Outbox>, key: &str, action: Action) -> u64 {
        let mut outbox = outbox.lock();
        outbox.enqueue(key, action, 100);
        outbox.ticket(key).unwrap().rev
    }

    #[test]
    fn an_accepted_push_clears_the_row_and_the_wait() {
        let (id_map, outbox) = records();
        id_map.lock().choose_shares("note:a", &["s1".into()], |_| false);
        let rev = queue(&outbox, "note:a", Action::Upsert);
        let base = Base::of(&[1; 32], "a", 7, vec!["s1".into()], &View::default());
        assert!(settle_upsert(&id_map, &outbox, "note:a", rev, "srv", Some(Went { base, left: Vec::new() })));
        assert!(!outbox.lock().contains("note:a"));
        assert_eq!(id_map.lock().get_server_id("note:a"), Some("srv"));
        assert_eq!(id_map.lock().share_states("note:a")["s1"], ShareState::Shared);
        assert_eq!(id_map.lock().base_of("note:a").map(|b| b.ts), Some(7), "the next push names this version");
    }

    #[test]
    fn an_item_edited_during_its_push_is_still_due_after_the_answer() {
        let (id_map, outbox) = records();
        let rev = queue(&outbox, "note:a", Action::Upsert);
        queue(&outbox, "note:a", Action::Upsert);
        assert!(settle_upsert(&id_map, &outbox, "note:a", rev, "srv", None));
        assert!(outbox.lock().ticket("note:a").is_some());
        assert_eq!(id_map.lock().get_server_id("note:a"), Some("srv"));
    }

    fn row(server_ts: u64, groups: &[&str]) -> crate::sync::client::PulledEntry {
        serde_json::from_value(serde_json::json!({
            "id": "srv", "client_id": "a", "entry_type": "note", "device_id": "other",
            "encrypted_content": null, "wrapped_keys": null, "created_at": 1, "updated_at": 5_000,
            "server_ts": server_ts, "deleted_at": null, "pinned": false, "group_ids": groups,
        }))
        .unwrap()
    }

    fn note(text: &str, pinned: bool) -> Note {
        Note { id: "a".into(), title: "List".into(), content: text.into(), pinned, updated_at: 100, ..Note::new() }
    }

    const KEY: [u8; 32] = [1; 32];

    #[test]
    fn a_note_rewritten_on_two_devices_is_kept_twice() {
        let old = Base::of(&KEY, "a", 3, Vec::new(), &View::from(&note("milk", false)));
        // Waiting to go out, or edited in manual mode and waiting for nothing.
        for waiting in [true, false] {
            let mut notes = crate::notes::store::NoteStore::new();
            notes.upsert_synced(note("bread", false));
            let theirs = View::from(&note("eggs", true));
            let (ours, copy) = merge_note(&mut notes, &KEY, "a", &old, &theirs, 50, waiting).unwrap();
            assert!(!ours);
            assert_eq!(notes.find("a").unwrap().content, "eggs", "whatever the two clocks say");
            assert!(notes.find("a").unwrap().pinned);
            let copy = notes.find(&copy.unwrap()).unwrap();
            assert_eq!((copy.title.as_str(), copy.content.as_str()), ("List (conflicting copy)", "bread"));
            assert!(is_canonical_uuid(&copy.id));
        }
    }

    #[test]
    fn a_note_with_no_change_here_is_simply_replaced() {
        let mut notes = crate::notes::store::NoteStore::new();
        notes.upsert_synced(note("milk", false));
        let old = Base::of(&KEY, "a", 3, Vec::new(), &View::from(&note("milk", false)));
        let theirs = View::from(&note("eggs", false));
        assert_eq!(merge_note(&mut notes, &KEY, "a", &old, &theirs, 50, false), None);
        assert_eq!(notes.all().len(), 1);
    }

    #[test]
    fn a_merged_change_goes_out_again_only_when_something_is_left_of_it() {
        let base = |ts| Base::of(&KEY, "a", ts, vec!["s1".into()], &View::default());
        for (ours, groups, resend) in [
            (true, vec!["s1"], true),
            (false, vec!["s1"], false),
            // Taken out of s1 here, or added to s2 there.
            (false, vec!["s1", "s2"], false),
        ] {
            let (id_map, outbox) = records();
            id_map.lock().set_entry_at("note:a", "srv", Some(base(3)));
            id_map.lock().choose_shares("note:a", &["s1".into()], |_| true);
            queue(&outbox, "note:a", Action::Upsert);
            let ticket = outbox.lock().ticket("note:a");
            let e = row(9, &groups);
            let got = settle_merge(&id_map, &outbox, "note:a", &e, &["s1".into()], base(9), ours, ticket);
            assert_eq!(got, resend);
            assert_eq!(id_map.lock().base_of("note:a").unwrap().ts, 9, "the resend names their version");
            let now = outbox.lock().ticket("note:a");
            assert_eq!(now.is_some(), resend);
            if let Some(t) = now {
                assert_eq!(t.trace, ticket.unwrap().trace, "still the same action");
                assert!(t.touched_at > e.updated_at);
            }
        }
        // A share chosen here and not known there is ours to send.
        let (id_map, outbox) = records();
        id_map.lock().choose_shares("note:a", &["s1".into(), "s3".into()], |_| true);
        queue(&outbox, "note:a", Action::Upsert);
        let ticket = outbox.lock().ticket("note:a");
        assert!(settle_merge(&id_map, &outbox, "note:a", &row(9, &["s1"]), &["s1".into()], base(9), false, ticket));
    }

    #[test]
    fn a_change_made_during_the_merge_stays_due() {
        let (id_map, outbox) = records();
        queue(&outbox, "note:a", Action::Upsert);
        let ticket = outbox.lock().ticket("note:a");
        queue(&outbox, "note:a", Action::Upsert);
        let base = Base::of(&KEY, "a", 9, Vec::new(), &View::default());
        settle_merge(&id_map, &outbox, "note:a", &row(9, &[]), &[], base, false, ticket);
        assert!(outbox.lock().ticket("note:a").is_some());
    }

    #[test]
    fn an_edit_outlives_a_deletion_made_elsewhere() {
        for queued in [true, false] {
            let (id_map, outbox) = records();
            let base = Base::of(&KEY, "a", 3, Vec::new(), &View::default());
            id_map.lock().set_entry_at("note:a", "srv", Some(base));
            if queued {
                queue(&outbox, "note:a", Action::Upsert);
            }
            settle_kept(&id_map, &outbox, "note:a", 9, 5_000);
            let ts = id_map.lock().base_of("note:a").map(|b| b.ts);
            if queued {
                assert_eq!(ts, Some(9));
                assert!(outbox.lock().ticket("note:a").unwrap().touched_at > 5_000);
            } else {
                assert_eq!((ts, id_map.lock().get_server_id("note:a")), (None, None), "on this device alone");
            }
        }
    }

    #[test]
    fn a_late_answer_does_not_take_the_record_back() {
        let (id_map, _) = records();
        let base = |ts| Some(Base::of(&KEY, "a", ts, Vec::new(), &View::default()));
        id_map.lock().set_entry_at("note:a", "srv", base(9));
        id_map.lock().set_entry_at("note:a", "srv", base(5));
        assert_eq!(id_map.lock().base_of("note:a").unwrap().ts, 9);
    }

    #[test]
    fn an_item_stays_while_another_group_of_ours_has_it() {
        let shares = ["s1".to_string(), "s2".to_string()];
        let joined = |ids: &[&str]| ids.iter().map(|s| s.to_string()).collect::<HashSet<_>>();
        assert!(still_shared(&shares, "s1", Some(&joined(&["s1", "s2"]))));
        assert!(!still_shared(&shares, "s1", Some(&joined(&["s1"]))), "a group we left does not count");
        assert!(!still_shared(&shares[..1], "s1", None));
    }

    #[test]
    fn only_shared_items_missing_from_a_group_still_joined_are_withdrawn() {
        let own = |k: &str, s: &[&str]| (k.to_string(), s.iter().map(|x| x.to_string()).collect::<Vec<_>>());
        let had = [own("note:back", &["s1"]), own("note:gone", &["s1", "left"]), own("note:left", &["left"])];
        let back = HashSet::from(["note:back".to_string()]);
        let joined = HashSet::from(["s1".to_string()]);
        assert_eq!(withdrawn(&had, &back, &joined), [("note:gone", "s1")]);
    }

    /// A server from before a push confirmed its file.
    #[test]
    fn a_server_that_wants_uploads_confirmed_gets_it_once() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let (told, first, pushes) = (AtomicBool::new(false), AtomicBool::new(false), Mutex::new(0));
        let mut req = bare_request("a", "clipboard", "image", 1, 1, false);
        req.blob_key = Some("k".into());
        let sent = rt.block_on(push_uploaded(
            req,
            &first,
            |_| async {
                *pushes.lock() += 1;
                match told.load(Ordering::SeqCst) {
                    true => Sent::Accepted { server_id: "srv".into(), server_ts: 1 },
                    false => Sent::Refused(Refusal::InvalidBlob),
                }
            },
            |blob| {
                assert_eq!(blob, "k");
                told.store(true, Ordering::SeqCst);
                std::future::ready(true)
            },
        ));
        assert!(matches!(sent, Sent::Accepted { .. }));
        assert_eq!(*pushes.lock(), 2);
        assert!(first.load(Ordering::SeqCst), "the next upload confirms before its push");
    }

    #[test]
    fn a_conflict_is_read_by_its_reason() {
        let conflict = |reason: &str, current| {
            let c = serde_json::json!({ "client_id": "a", "reason": reason, "current": current });
            read_verdict(Verdict::Conflict(serde_json::from_value(c).unwrap()))
        };
        let current = serde_json::json!({
            "id": "srv", "client_id": "a", "entry_type": "note", "device_id": "other",
            "encrypted_content": "x", "wrapped_keys": "{}", "created_at": 1, "updated_at": 2,
            "server_ts": 9, "deleted_at": null, "pinned": false, "group_ids": [],
        });
        assert!(matches!(conflict("newer_version", current), Sent::Newer(e) if e.server_ts == 9));
        assert!(matches!(conflict("newer_version", serde_json::Value::Null), Sent::Later));
        assert!(matches!(conflict("stale_update", serde_json::Value::Null), Sent::Stale));
        assert!(matches!(conflict("newer_format", serde_json::Value::Null), Sent::Refused(Refusal::NewerFormat)));
        let suspended = crate::sync::client::ApiError { status: Some(403), message: client::SUSPENDED_MESSAGE.into() };
        assert!(matches!(read_verdict(Verdict::Failed(suspended)), Sent::Later), "the item waits");
    }

    /// "Remove from cloud" while the item was on its way up. The answer must not
    /// clear the note that the item is kept here, or the tombstone this device
    /// is about to send would read as a deletion.
    #[test]
    fn a_push_answered_after_a_removal_leaves_the_removal_standing() {
        let (id_map, outbox) = records();
        let rev = queue(&outbox, "note:a", Action::Upsert);
        id_map.lock().mark_unpushed("note:a");
        queue(&outbox, "note:a", Action::Delete);
        assert!(settle_upsert(&id_map, &outbox, "note:a", rev, "srv", None));
        assert!(id_map.lock().is_unpushed("note:a"));
        assert!(outbox.lock().is_delete("note:a"));
    }

    #[test]
    fn an_answer_for_another_account_records_nothing() {
        let (id_map, outbox) = records();
        let rev = queue(&outbox, "note:a", Action::Upsert);
        outbox.lock().reset();
        assert!(!settle_upsert(&id_map, &outbox, "note:a", rev, "srv", None));
        assert_eq!(id_map.lock().get_server_id("note:a"), None);
    }

    #[test]
    fn a_landed_tombstone_forgets_the_item_unless_it_is_wanted_again() {
        let (id_map, outbox) = records();
        for key in ["note:gone", "note:back"] {
            id_map.lock().set_entry(key, "srv");
            id_map.lock().choose_shares(key, &["s1".into()], |_| true);
        }
        let gone = queue(&outbox, "note:gone", Action::Delete);
        let back = queue(&outbox, "note:back", Action::Delete);
        queue(&outbox, "note:back", Action::Upsert);
        settle_delete(&id_map, &outbox, "note:gone", gone);
        settle_delete(&id_map, &outbox, "note:back", back);

        let (id_map, outbox) = (id_map.lock(), outbox.lock());
        assert!(!outbox.contains("note:gone") && outbox.ticket("note:back").is_some());
        assert_eq!(id_map.get_server_id("note:gone"), None);
        assert_eq!(id_map.get_server_id("note:back"), None);
        assert!(id_map.shares_for("note:gone").is_empty());
        assert_eq!(id_map.shares_for("note:back"), vec!["s1"]);
    }

    #[test]
    fn a_landed_tombstone_keeps_who_wrote_a_received_item() {
        let (id_map, outbox) = records();
        id_map.lock().mark_entry_remote("note:a");
        let rev = queue(&outbox, "note:a", Action::Delete);
        settle_delete(&id_map, &outbox, "note:a", rev);
        assert!(id_map.lock().is_remote("note:a"));
        assert!(!outbox.lock().contains("note:a"));
    }

    /// What the user chose here is newer than a row pulled before it went out.
    #[test]
    fn a_pulled_row_does_not_undo_a_choice_still_waiting_to_go_out() {
        let (id_map, outbox) = records();
        let in_flight = Mutex::new(HashSet::new());
        let pulled = |key: &str| {
            record_row(&id_map, &outbox, &in_flight, key, "srv", &["s1".to_string()], false, None, None);
        };
        id_map.lock().choose_shares("note:a", &["s1".into()], |_| true);
        id_map.lock().choose_shares("note:a", &[], |_| true);
        queue(&outbox, "note:a", Action::Upsert);
        pulled("note:a");
        assert!(id_map.lock().shares_for("note:a").is_empty());
        pulled("note:b");
        assert_eq!(id_map.lock().shares_for("note:b"), vec!["s1"]);
    }

    /// The content key opens with the account's key and with each group's.
    #[test]
    fn the_envelope_holds_one_wrap_per_reader() {
        let (umk, group, cek) = ([1u8; 32], [2u8; 32], [3u8; 32]);
        let plan = SharePlan { to: vec![("s1".into(), Zeroizing::new(group))], left: Vec::new() };
        let wraps: HashMap<String, String> =
            serde_json::from_str(&wrap_for(&umk, &plan, &cek).unwrap()).unwrap();
        assert_eq!(wraps.len(), 2);
        assert_eq!(*crypto::unwrap_key(&umk, &wraps["personal"]).unwrap(), cek);
        assert_eq!(*crypto::unwrap_key(&group, &wraps["s1"]).unwrap(), cek);
    }

    /// Right after a sweep starts its downloads, those rows are on their way,
    /// not missing. Counting them as missing set the mark that high, and a
    /// later loss of the same size never read as a rise.
    #[test]
    fn downloads_in_progress_are_not_part_of_the_gap() {
        let owned = vec!["clipboard:a".to_string(), "clipboard:b".to_string()];
        let present: HashSet<String> = HashSet::from(["clipboard:a".to_string()]);
        assert_eq!(restore_gap(5, &owned, &present, 0), 4);
        assert_eq!(restore_gap(5, &owned, &present, 3), 1);
        assert_eq!(restore_gap(2, &owned, &present, 3), 0, "never below zero");
    }

    /// Extracting over an entry's folder replaces it whole, and leaves no
    /// staging folder behind, including one a stopped run left.
    #[test]
    fn a_re_extract_swaps_the_folder_in_whole() {
        let src = scratch_dir("ziptest-swap-src");
        std::fs::write(src.join("new.txt"), b"new").unwrap();
        let archive = zip_paths_to_bytes(&src.join("new.txt").display().to_string()).expect("zip");

        let dest = scratch_dir("ziptest-swap-dest");
        std::fs::write(dest.join("old.txt"), b"old").unwrap();
        let leftover = sibling(&dest, "incoming");
        std::fs::create_dir_all(&leftover).unwrap();
        std::fs::write(leftover.join("half.txt"), b"half").unwrap();

        let tops = extract_zip_to_dir(&archive, &dest).expect("extract");
        assert_eq!(tops, vec![dest.join("new.txt")]);
        assert_eq!(std::fs::read(dest.join("new.txt")).unwrap(), b"new");
        assert!(!dest.join("old.txt").exists(), "the old tree was merged, not replaced");
        assert!(!leftover.exists(), "a staging folder was left behind");
        assert!(!sibling(&dest, "replaced").exists());

        let _ = std::fs::remove_dir_all(&src);
        let _ = std::fs::remove_dir_all(&dest);
    }

    /// An archive that is refused leaves the folder the entry points at as it
    /// was.
    #[test]
    fn a_refused_archive_leaves_the_folder_alone() {
        let dest = scratch_dir("ziptest-refused");
        std::fs::write(dest.join("keep.txt"), b"keep").unwrap();
        assert!(extract_zip_to_dir(b"not a zip", &dest).is_err());
        assert_eq!(std::fs::read(dest.join("keep.txt")).unwrap(), b"keep");
        let _ = std::fs::remove_dir_all(&dest);
    }

    #[test]
    fn files_all_present_needs_every_path() {
        let dir = scratch_dir("files-present");
        std::fs::write(dir.join("a"), b"a").unwrap();
        let a = dir.join("a").display().to_string();
        let b = dir.join("b").display().to_string();
        assert!(files_all_present(&a));
        assert!(!files_all_present(&format!("{a}\n{b}")));
        assert!(!files_all_present(""), "an entry naming nothing is not complete");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A file entry's content is the file bytes, not its machine-specific paths:
    /// zipping the entry and extracting it on "another device" has to reproduce a
    /// loose file and a folder tree byte-for-byte, or a shared file arrives empty
    /// or malformed. Covers the whole push/receive archive contract.
    #[test]
    fn file_archive_round_trips_files_and_folders() {
        let src = scratch_dir("ziptest-src");
        std::fs::write(src.join("note.txt"), b"hello world").unwrap();
        std::fs::create_dir_all(src.join("proj/sub")).unwrap();
        std::fs::write(src.join("proj/a.txt"), b"aaa").unwrap();
        std::fs::write(src.join("proj/sub/b.bin"), &[0u8, 1, 2, 3, 255]).unwrap();

        // The entry names one loose file and one folder, as CF_HDROP would.
        let content = format!(
            "{}\n{}",
            src.join("note.txt").display(),
            src.join("proj").display()
        );
        let archive = zip_paths_to_bytes(&content).expect("zip");

        let dest = scratch_dir("ziptest-dest");
        let mut tops = extract_zip_to_dir(&archive, &dest).expect("extract");
        tops.sort();

        assert_eq!(tops.len(), 2, "two top-level items: the file and the folder");
        assert_eq!(std::fs::read(dest.join("note.txt")).unwrap(), b"hello world");
        assert_eq!(std::fs::read(dest.join("proj/a.txt")).unwrap(), b"aaa");
        assert_eq!(
            std::fs::read(dest.join("proj/sub/b.bin")).unwrap(),
            vec![0u8, 1, 2, 3, 255]
        );

        let _ = std::fs::remove_dir_all(&src);
        let _ = std::fs::remove_dir_all(&dest);
    }

    /// Two sources sharing a basename must not overwrite each other on the far
    /// side; the second is disambiguated `name (2)` so both survive extraction.
    #[test]
    fn file_archive_disambiguates_basename_clashes() {
        let a = scratch_dir("ziptest-a");
        let b = scratch_dir("ziptest-b");
        std::fs::write(a.join("data.txt"), b"first").unwrap();
        std::fs::write(b.join("data.txt"), b"second").unwrap();

        let content = format!("{}\n{}", a.join("data.txt").display(), b.join("data.txt").display());
        let archive = zip_paths_to_bytes(&content).expect("zip");
        let dest = scratch_dir("ziptest-clash");
        let tops = extract_zip_to_dir(&archive, &dest).expect("extract");

        assert_eq!(tops.len(), 2, "both files land under distinct names");
        assert_eq!(std::fs::read(dest.join("data.txt")).unwrap(), b"first");
        assert_eq!(std::fs::read(dest.join("data (2).txt")).unwrap(), b"second");

        for d in [a, b, dest] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// The pre-archive size gate sums a folder's contents recursively — a folder's
    /// own metadata length says nothing about what it holds, so a naive sum would
    /// wave a large tree straight past the 5 MB limit.
    #[test]
    fn total_input_bytes_recurses_into_folders() {
        let dir = scratch_dir("ziptest-size");
        std::fs::write(dir.join("loose"), vec![0u8; 100]).unwrap();
        std::fs::create_dir_all(dir.join("nested/deep")).unwrap();
        std::fs::write(dir.join("nested/x"), vec![0u8; 250]).unwrap();
        std::fs::write(dir.join("nested/deep/y"), vec![0u8; 400]).unwrap();

        let content = format!("{}\n{}", dir.join("loose").display(), dir.join("nested").display());
        assert_eq!(total_input_bytes(&content), 100 + 250 + 400);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
