//! The server's JSON, field for field, and the text forms of ids and bytes.
//!
//! These mirror `src/keys/schemas_v1.py`, `src/sync/schemas_v1.py` and
//! `src/groups/schemas_v1.py` in the backend. Nothing in them is trusted.

use std::collections::BTreeMap;

use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::{Deserialize, Serialize};

use super::super::signed_objects::{EntryType, ItemKind};

/// Bytes as the server writes them: standard base64 with padding.
pub fn to_base64(bytes: &[u8]) -> String {
    STANDARD.encode(bytes)
}

pub fn from_base64(text: &str) -> Option<Vec<u8>> {
    STANDARD.decode(text).ok()
}

/// A UUID as lowercase text with hyphens.
pub fn to_uuid(id: &[u8; 16]) -> String {
    let mut out = String::with_capacity(36);
    for (i, byte) in id.iter().enumerate() {
        if matches!(i, 4 | 6 | 8 | 10) {
            out.push('-');
        }
        for nibble in [byte >> 4, byte & 15] {
            out.push(char::from(b"0123456789abcdef"[usize::from(nibble)]));
        }
    }
    out
}

/// Accepts only the form [`to_uuid`] writes, so one id never has two spellings.
pub fn from_uuid(text: &str) -> Option<[u8; 16]> {
    let hex: Vec<u8> = text
        .bytes()
        .filter(|b| *b != b'-')
        .map(|b| char::from(b).to_digit(16).map(|d| d as u8))
        .collect::<Option<_>>()?;
    let mut id = [0u8; 16];
    if hex.len() != 32 {
        return None;
    }
    for (byte, pair) in id.iter_mut().zip(hex.as_chunks::<2>().0) {
        *byte = pair[0] << 4 | pair[1];
    }
    (to_uuid(&id) == text).then_some(id)
}

pub fn entry_type_text(t: EntryType) -> &'static str {
    match t {
        EntryType::Clipboard => "clipboard",
        EntryType::Note => "note",
    }
}

pub fn entry_type_from(text: &str) -> Option<EntryType> {
    match text {
        "clipboard" => Some(EntryType::Clipboard),
        "note" => Some(EntryType::Note),
        _ => None,
    }
}

pub fn kind_text(kind: ItemKind) -> &'static str {
    match kind {
        ItemKind::Text => "text",
        ItemKind::Image => "image",
        ItemKind::Html => "html",
        ItemKind::File => "file",
        ItemKind::Note => "note",
    }
}

// -- Account -----------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BundleIn {
    pub bundle: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BundleOut {
    pub user_id: String,
    pub bundle: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LookupRequest {
    pub user_ids: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PinsIn {
    pub pins: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PinsOut {
    pub pins: Option<String>,
    pub revision: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsIn {
    pub settings: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsOut {
    pub settings: Option<String>,
    pub revision: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarkerIn {
    pub marker: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountKeysOut {
    pub bundle: Option<String>,
    pub marker: Option<String>,
    pub pins_revision: u64,
    pub settings_revision: u64,
}

// -- Groups ------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RingWrapIn {
    pub user_id: String,
    pub ring_wrap: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChainIn {
    pub member_list: String,
    pub wraps: Vec<RingWrapIn>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WrapsIn {
    pub wraps: Vec<RingWrapIn>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalOut {
    pub user_id: String,
    pub approval: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChainOut {
    pub lists: Vec<String>,
    pub next_after: Option<u64>,
    pub ring_wrap: Option<String>,
    pub approvals: Vec<ApprovalOut>,
    pub waiting: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemovalIn {
    pub removal: String,
}

/// The body for an invite, and the `admission` field for a join request.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdmitIn {
    pub approval: String,
    pub ring_wrap: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommentIn {
    pub client_id: String,
    pub entry_type: String,
    pub encrypted_body: String,
    pub format: u8,
    pub id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommentOut {
    pub id: String,
    pub group_id: String,
    pub client_id: String,
    pub entry_type: String,
    pub author_id: String,
    pub encrypted_body: String,
    #[serde(default = "format_2")]
    pub format: u8,
    pub created_at: u64,
}

fn format_2() -> u8 {
    2
}

// -- Items -------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PushEntry {
    pub client_id: String,
    pub entry_type: String,
    pub kind: String,
    pub encrypted_content: String,
    pub encrypted_metadata: Option<String>,
    pub created_at: u64,
    pub updated_at: u64,
    pub pinned: bool,
    pub deleted_at: Option<u64>,
    pub blob_key: Option<String>,
    pub blob_size: Option<u64>,
    pub group_ids: Vec<String>,
    pub wrapped_keys: String,
    /// Set by the app, along with `ms`. Neither is signed.
    pub trace_id: Option<String>,
    pub ms: Option<u32>,
    pub format: u8,
    pub record: Option<String>,
    pub shares: BTreeMap<String, String>,
    pub removals: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncEntryOut {
    pub client_id: String,
    pub user_id: String,
    pub entry_type: String,
    pub kind: Option<String>,
    pub encrypted_content: String,
    pub encrypted_metadata: Option<String>,
    pub created_at: u64,
    pub updated_at: u64,
    pub server_ts: u64,
    pub deleted_at: Option<u64>,
    pub pinned: bool,
    pub group_ids: Vec<String>,
    pub wrapped_keys: String,
    pub blob_key: Option<String>,
    pub blob_size: Option<u64>,
    #[serde(default)]
    pub trace_id: Option<String>,
    #[serde(default = "format_2")]
    pub format: u8,
    #[serde(default)]
    pub version: u64,
    #[serde(default)]
    pub record: Option<String>,
    #[serde(default)]
    pub shares: BTreeMap<String, String>,
}

/// From a pull, and the payload of `group:entry_removed`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemovalOut {
    pub group_id: String,
    pub client_id: String,
    pub entry_type: String,
    #[serde(default)]
    pub author_id: String,
    #[serde(default)]
    pub removed_by: String,
    /// Absent from the live event.
    #[serde(default)]
    pub server_ts: u64,
    #[serde(default)]
    pub removal: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullResponse {
    pub entries: Vec<SyncEntryOut>,
    #[serde(default)]
    pub removals: Vec<RemovalOut>,
    pub next_cursor: Option<u64>,
    #[serde(default)]
    pub removals_incomplete: bool,
}
