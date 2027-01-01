//! Shared types for the cloud sync module.

use serde::{Deserialize, Serialize};

// ── User & auth ─────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncUser {
    pub user_id: String,
    pub email: String,
    pub display_name: String,
    /// Provider avatar URL (Google), or `None` — the UI falls back to initials.
    /// Defaulted so a payload written before this field existed still loads.
    #[serde(default)]
    pub avatar_url: Option<String>,
}

// ── Cloud sync mode ─────────────────────────────────────────────────

/// How personal entries from other devices are applied on this device.
/// Groups are realtime regardless — this only governs the user's own backup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SyncMode {
    /// Apply WebSocket-delivered personal entries the moment they arrive.
    #[default]
    Realtime,
    /// Nothing personal moves on its own. Captures and edits queue instead of
    /// uploading, nothing is pulled on a timer, and Sync now is what sends and
    /// fetches. Groups are unaffected: anything addressed to one still goes out
    /// live, and what other people share still arrives live.
    Manual,
}

impl SyncMode {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "realtime" => Some(Self::Realtime),
            "manual" => Some(Self::Manual),
            // "passive" (removed) parses as None, so a stored value falls back
            // to the default through `unwrap_or_default` in the loader.
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Realtime => "realtime",
            Self::Manual => "manual",
        }
    }
}

// ── Groups (the one shared primitive) ───────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GroupMember {
    pub user_id: String,
    pub display_name: String,
    /// Provider avatar URL (Google), or `None` — the UI falls back to initials.
    #[serde(default)]
    pub avatar_url: Option<String>,
    pub role: String,
    /// False until the owner has wrapped the Group Key for this member —
    /// the UI shows "waiting for key" instead of silent decrypt failures.
    pub has_group_key: bool,
    /// Presence snapshot from the server; the UI keeps it fresh via WS events.
    pub online: bool,
    /// How far their identity is confirmed. `None` for this account itself, and
    /// without signed sharing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub security: Option<Security>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Security {
    /// They have published no identity yet.
    None,
    Unverified,
    /// The user compared codes with them.
    Verified,
    /// The server names another identity than before. They get no keys.
    Changed,
    /// Two of the user's own devices know different identities.
    Disputed,
}

/// What the screen for comparing codes shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PersonSecurity {
    pub state: Security,
    /// The code to compare: of the new identity when it changed.
    pub code: Option<String>,
    pub checked_at: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Group {
    pub id: String,
    pub name: String,
    pub owner_id: String,
    /// True when the current user owns this group (may invite/remove/delete).
    pub is_owner: bool,
    /// Whether *this device* holds the Group Key, which is what decides whether
    /// anything can be written here: content is encrypted under that key, so
    /// without it a share would either be dropped or produce an entry nobody
    /// can read. Stamped from the live keyring on every read rather than stored,
    /// because the key can arrive at any moment - see `group:key-received`.
    /// Distinct from a member's `has_group_key`, which is the server's record of
    /// having handed a copy over and can be true while the unwrap here failed.
    #[serde(default)]
    pub has_key: bool,
    pub share_history: bool,
    /// The owner's choice of tile, shown to every member: keys from the UI's
    /// icon and colour sets. None means the UI's automatic pick.
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub color: Option<String>,
    pub member_count: u32,
    pub members: Vec<GroupMember>,
    /// Present after create / for owners; used to share the group.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub invite_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub invite_expires_at: Option<u64>,
    /// The owner's approval policy: may any member let somebody in, or only the
    /// owner? The one control the group has, shown to the owner alone.
    #[serde(default)]
    pub members_can_approve: bool,
    /// Whether *we* may approve, decided by the server from the policy and our
    /// role. The UI shows the requests list on this and nothing else, so there
    /// is one definition of the rule and it is not here.
    #[serde(default)]
    pub i_can_approve: bool,
    /// People waiting to be let in. Zero unless we may act on them, so it is
    /// safe to add straight into a badge count.
    #[serde(default)]
    pub pending_join_requests: u32,
}

/// A group we have asked to join and are still waiting on. Not a member yet, so
/// the name is all there is to show - and showing it is the difference between
/// an honest wait and an empty screen.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingJoin {
    pub group_id: String,
    pub group_name: String,
    pub created_at: u64,
}

/// A pending request to join a group, as the UI sees it. The identity key rides
/// along because approving wraps the Group Key in the same action, and that is
/// what makes the approval hand over access rather than merely grant it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupJoinRequest {
    pub id: String,
    pub group_id: String,
    pub group_name: String,
    pub user_id: String,
    pub display_name: String,
    #[serde(default)]
    pub avatar_url: Option<String>,
    pub created_at: u64,
    #[serde(default)]
    pub identity_pubkey: Option<String>,
}

/// Per-group send filter: which of the user's entries auto-flow into the
/// group. Lives in the encrypted settings blob (roams across devices; the
/// server never sees it — it names plaintext local labels). Disabled means
/// explicit shares only, the default.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct SendFilter {
    #[serde(default)]
    pub enabled: bool,
    /// Entry kinds that flow ("text", "image", "file", "html"...); empty = all.
    #[serde(default)]
    pub kinds: Vec<String>,
    /// Local label names that flow; empty = all.
    #[serde(default)]
    pub labels: Vec<String>,
    /// "clipboard" | "notes" | "both" — which content types flow.
    #[serde(default = "SendFilter::default_content")]
    pub content: String,
}

impl SendFilter {
    fn default_content() -> String {
        "both".to_string()
    }

    pub fn includes_clipboard(&self) -> bool {
        self.content == "clipboard" || self.content == "both"
    }

    pub fn includes_notes(&self) -> bool {
        self.content == "notes" || self.content == "both"
    }
}

// ── Blob quota ──────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncQuota {
    pub used_bytes: u64,
    pub quota_bytes: u64,
    /// Row count against `max_entries_per_user`, and the per-entry size cap.
    /// Both are refusal reasons the user would otherwise only meet as an error,
    /// so the account screen shows them beside the storage bar. Zero means the
    /// server did not report one - the UI hides the figure rather than drawing
    /// a bar that reads as full.
    pub entry_count: u64,
    pub entry_limit: u64,
    pub max_entry_bytes: u64,
    /// See `SyncClient::inline_image_bytes`.
    pub inline_image_bytes: u64,
}

// ── Devices (presence UI) ───────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncDevice {
    pub id: String,
    pub device_name: String,
    pub platform: String,
    pub app_version: String,
    pub last_seen_at: u64,
    /// Presence snapshot from the server; the UI keeps it fresh via WS events.
    pub online: bool,
    /// True when this row is the device the app is running on.
    pub is_current: bool,
    /// True when this row was registered from the same physical machine as the
    /// current device, but is not the current device. Derived by comparing the
    /// server's opaque fingerprints, so it is a hint for the device list only -
    /// never a claim of identity, which only the device keypair can make.
    pub same_machine: bool,
    /// That device's last round trip to the server in ms, as the server timed
    /// it. `None` while offline, before its first keepalive, or on older servers.
    pub rtt_ms: Option<u64>,
}

// ── Sync status info ────────────────────────────────────────────────

/// One entry the server will not take, and why.  The count alone told the user
/// something was wrong without telling them what, so each one names the entry
/// it happened to and a reason short enough to show verbatim.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkippedEntry {
    pub client_id: String,
    /// Short label for the entry ("Screenshot", a text preview, a file name).
    pub label: String,
    /// Stable name for the reason. See [`crate::sync::outbox::Refusal`].
    pub code: String,
    /// The same reason as a sentence for the user.
    pub reason: String,
    pub at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[derive(Default)]
pub struct SyncStatusInfo {
    pub connected: bool,
    pub last_synced_at: Option<u64>,
    pub pending_count: usize,
    pub skipped_count: usize,
    /// Most recent refusals, newest first (capped — see `SKIPPED_HISTORY_LIMIT`).
    #[serde(default)]
    pub skipped: Vec<SkippedEntry>,
    /// Why syncing stopped, for the user to read, when it is not a suspension.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stopped: Option<String>,
    /// The server has suspended this account. Nothing is sent or fetched.
    #[serde(default)]
    pub suspended: bool,
    /// The account's plan, from a server that has plans.
    #[serde(default)]
    pub plan: Option<PlanInfo>,
}

/// What the account is on, as `GET /account` says it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanInfo {
    pub key: String,
    pub name: String,
    /// When the paid period ends or ended, ms since epoch.
    #[serde(default)]
    pub until: Option<u64>,
    /// The paid period is over and its limits still hold for a while.
    #[serde(default)]
    pub in_grace: bool,
}


/// What the realtime socket has been through since the client was built.
/// Milliseconds since the epoch, like every other timestamp on this surface.
#[derive(Debug, Clone, Default, Serialize)]
pub struct WsStats {
    /// When the current connection came up; `None` while the socket is down.
    pub connected_since: Option<u64>,
    /// When the socket last dropped.
    pub last_disconnect: Option<u64>,
    /// Successful connections this run. Anything past the first is a reconnect.
    pub connections: u32,
}

// ── Entry type discriminator ─────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryType {
    Clipboard,
    Notes,
}

/// What a removal is allowed to reach.
///
/// An entry belongs to whoever wrote it (see `docs/permissions.md`), and this
/// is how that rule is carried to the one function that performs a removal,
/// instead of each caller remembering to filter its own list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemovalScope {
    /// The user acted on this one item, whoever wrote it.
    ThisItem,
    /// A sweep over everything this account owns. Items other members shared
    /// in are not part of that set and are refused outright.
    OwnedOnly,
}

impl EntryType {
    /// Backend wire discriminator — `"clipboard"` or `"note"` (singular).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Clipboard => "clipboard",
            Self::Notes => "note",
        }
    }
}

/// What a restore brought back: entries merged now, and image or file entries
/// whose blob is still downloading.
#[derive(Debug, Default, Clone, Copy, Serialize)]
pub struct RestoreOutcome {
    pub restored: usize,
    pub downloading: usize,
}


// ── Group comments ───────────────────────────────────────────────────

/// A comment on an entry shared into a group, as the UI sees it: decrypted.
///
/// The author is a bare user id rather than a name — the screen already has
/// the group's member list, and resolving there keeps one source for display
/// names and avatars instead of two that can disagree.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupComment {
    pub id: String,
    pub group_id: String,
    pub client_id: String,
    pub entry_type: String,
    pub author_id: String,
    pub body: String,
    /// User ids named in the body. Resolved on this device from the ciphertext,
    /// so the server never learns who was tagged.
    #[serde(default)]
    pub mentions: Vec<String>,
    pub created_at: i64,
    /// Whether this account wrote it — what the UI needs to offer a delete.
    pub is_mine: bool,
}

/// One entry's comment tally, for the chips on the feed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupCommentCount {
    pub client_id: String,
    pub entry_type: String,
    pub count: i64,
    /// Newest comment's timestamp — compared against this device's last visit
    /// to decide whether the chip shows an unread marker.
    pub latest_at: i64,
}
