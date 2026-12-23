//! What the server allows, as last told.
//!
//! The server sends its settings with discovery and, with this account's own
//! limits applied, on `GET /account`. Every number is held to a range written
//! down here before it is used: a bad or hostile server can make this app send
//! less, never read, encrypt or buffer without end. A server that sends no
//! settings gets the defaults, which are what this app used before servers
//! could say.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Bytes [`crate::sync::crypto::encrypt`] adds around the plaintext: a 12-byte
/// nonce and the 16-byte GCM tag, before base64.
const CRYPTO_ENVELOPE_BYTES: usize = 12 + 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Limits {
    /// One row's `encrypted_content`, in base64 bytes.
    pub entry_bytes: u64,
    /// One encrypted image or archive.
    pub blob_bytes: u64,
    /// Items in one push.
    pub push_batch: u64,
    /// How often receipts go out.
    pub receipt_seconds: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            entry_bytes: 512 * 1024,
            blob_bytes: 5 * 1024 * 1024,
            push_batch: 50,
            receipt_seconds: 2,
        }
    }
}

impl Limits {
    /// These limits with whatever `settings` names put in, each inside its
    /// range. A value of the wrong type is ignored.
    pub fn with(self, settings: &Map<String, Value>) -> Self {
        let read = |key: &str, old: u64, min: u64, max: u64| {
            settings.get(key).and_then(Value::as_u64).unwrap_or(old).clamp(min, max)
        };
        Self {
            entry_bytes: read("max_entry_bytes", self.entry_bytes, 64 * 1024, 2 * 1024 * 1024),
            blob_bytes: read("max_blob_bytes", self.blob_bytes, 256 * 1024, 5 * 1024 * 1024),
            push_batch: read("push_batch", self.push_batch, 1, 200),
            receipt_seconds: read("receipt_seconds", self.receipt_seconds, 1, 60),
        }
    }

    /// Largest inline content that still fits a row, in plaintext bytes.
    ///
    /// `encrypted_content` is base64 of `nonce || ciphertext || tag`, so the
    /// plaintext that fits is the inverse of the server's number: three bytes in
    /// for every four out, less the envelope.
    ///
    /// Can be below [`crate::clipboard::history::MAX_TEXT_BYTES`]: what this app
    /// will hold locally and what the server will store are different questions,
    /// and an item between the two is kept and marked local-only rather than
    /// refused at capture.
    pub fn inline_bytes(&self) -> usize {
        (self.entry_bytes as usize / 4) * 3 - CRYPTO_ENVELOPE_BYTES
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(json: Value) -> Map<String, Value> {
        json.as_object().unwrap().clone()
    }

    #[test]
    fn settings_are_held_to_their_range() {
        let wild = Limits::default().with(&map(serde_json::json!({
            "max_entry_bytes": u64::MAX, "max_blob_bytes": 1_000_000_000_000u64,
            "push_batch": 0, "receipt_seconds": 100_000,
        })));
        assert_eq!(wild.entry_bytes, 2 * 1024 * 1024);
        assert_eq!(wild.blob_bytes, 5 * 1024 * 1024);
        assert_eq!((wild.push_batch, wild.receipt_seconds), (1, 60));
        let tiny = Limits::default().with(&map(serde_json::json!({ "max_entry_bytes": 0, "max_blob_bytes": 0 })));
        assert_eq!((tiny.entry_bytes, tiny.blob_bytes), (64 * 1024, 256 * 1024));
    }

    #[test]
    fn what_a_server_leaves_out_or_garbles_stays_as_it_was() {
        let got = Limits::default().with(&map(serde_json::json!({
            "push_batch": "many", "receipt_seconds": -4, "max_blob_bytes": 1024 * 1024, "v3_enabled": false,
        })));
        assert_eq!(got, Limits { blob_bytes: 1024 * 1024, ..Limits::default() });
        assert_eq!(serde_json::from_str::<Limits>("{}").unwrap(), Limits::default());
    }

    /// Arithmetic about base64 and the GCM envelope, and getting it wrong is
    /// invisible until a real push fails on the one item near the edge.
    #[test]
    fn the_inline_limit_is_exactly_what_the_server_will_take() {
        let key = [7u8; 32];
        let limits = Limits::default();
        let sealed = |n: usize| crate::sync::crypto::encrypt(&key, &"a".repeat(n), "id").unwrap().len() as u64;
        assert!(sealed(limits.inline_bytes()) <= limits.entry_bytes);
        assert!(sealed(limits.inline_bytes() + 1) > limits.entry_bytes);
    }
}
