//! What happened to one action, step by step, and the receipts that tell the
//! server how a received item ended.
//!
//! Every change gets a random trace id as it enters the outbox. The id travels
//! with the push, comes back out with the item on every other device, and each
//! of those answers with a receipt. Ids, counts, times and codes only: a line
//! here has no way to carry content, a label, a file name or an error's text.
//!
//! The names come from the backend's `src/tracing/catalogue.json`. The copy
//! beside this file is what the tests check them against.

use std::collections::VecDeque;

use parking_lot::Mutex;
use serde::Serialize;

use crate::sync::outbox::Action;

/// Receipts waiting to go out. Past this the oldest go: they are a report, and
/// a device catching up on a long absence must not hold them all.
const QUEUE_MAX: usize = 1000;

/// The most the server takes in one request.
const PER_REQUEST: usize = 200;

/// The server's range for an age.
const AGE_MAX_MS: u64 = 90 * 24 * 60 * 60 * 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Captured,
    Queued,
    Sent,
}

impl Step {
    fn name(self) -> &'static str {
        match self {
            Self::Captured => "captured",
            Self::Queued => "queued",
            Self::Sent => "sent",
        }
    }
}

/// How a received item ended here. Each is a step in the log as well.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Applied,
    Skipped,
    Rejected,
}

impl Outcome {
    fn name(self) -> &'static str {
        match self {
            Self::Applied => "applied",
            Self::Skipped => "skipped",
            Self::Rejected => "rejected",
        }
    }
}

/// Why a received item was not applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    AlreadyHave,
    BlobMissing,
    DecryptFailed,
    HiddenHere,
    KeyMissing,
    LocalNewer,
    ManualMode,
    StoreFailed,
    UnknownAuthor,
    UnsupportedFormat,
    /// One of the reasons the v3 vault gives.
    Vault(crate::sync::vault::Reason),
}

impl Reason {
    fn code(self) -> &'static str {
        match self {
            Self::AlreadyHave => "already_have",
            Self::BlobMissing => "blob_missing",
            Self::DecryptFailed => "decrypt_failed",
            Self::HiddenHere => "hidden_here",
            Self::KeyMissing => "key_missing",
            Self::LocalNewer => "local_newer",
            Self::ManualMode => "manual_mode",
            Self::StoreFailed => "store_failed",
            Self::UnknownAuthor => "unknown_author",
            Self::UnsupportedFormat => "unsupported_format",
            Self::Vault(reason) => reason.code(),
        }
    }
}

fn action_name(action: Action) -> &'static str {
    match action {
        Action::Upsert => "save",
        Action::Delete => "delete",
    }
}

/// One log line. The struct is the list of what may be written.
#[derive(Serialize)]
struct Line<'a> {
    trace_id: &'a str,
    entry_type: &'a str,
    item_id: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    action: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ms: Option<u64>,
}

fn line(step: &str, trace_id: &str, key: &str, action: Option<Action>, reason: Option<Reason>, ms: Option<u64>) -> String {
    let (entry_type, item_id) = key.split_once(':').unwrap_or(("clipboard", key));
    let fields = Line {
        trace_id,
        entry_type,
        item_id,
        action: action.map(action_name),
        reason: reason.map(Reason::code),
        ms,
    };
    format!("{step} {}", serde_json::to_string(&fields).unwrap_or_default())
}

/// Log a step of something this device did. `ms` is how long since the change.
pub fn step(step: Step, trace: uuid::Uuid, key: &str, action: Action, ms: Option<u64>) {
    log::info!(target: "trace", "{}", line(step.name(), &trace.to_string(), key, Some(action), None, ms));
}

/// What `POST /sync/receipts` takes.
#[derive(Debug, Clone, Serialize)]
pub struct Receipt {
    pub trace_id: String,
    pub result: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<&'static str>,
    /// How long ago this device finished with the item. An age, because two
    /// devices' clocks disagree.
    pub age_ms: u64,
}

struct Waiting {
    trace_id: String,
    outcome: Outcome,
    reason: Option<Reason>,
    at: u64,
}

/// The queue of receipts, away from the send path.
#[derive(Default)]
pub struct Receipts {
    queue: Mutex<VecDeque<Waiting>>,
    /// Actions reported as applied lately, newest last. An item that arrived
    /// over the socket comes again with the next pull, and the server keeps the
    /// last answer it gets, so the second one must not replace the first.
    applied: Mutex<VecDeque<String>>,
    pub wake: tokio::sync::Notify,
}

impl Receipts {
    /// Log how an item ended and queue the receipt for it. A row from before
    /// tracing, or from a server without it, has no id and says nothing.
    pub fn note(&self, trace_id: Option<&str>, key: &str, outcome: Outcome, reason: Option<Reason>, now: u64) {
        let Some(trace_id) = trace_id else { return };
        {
            let mut applied = self.applied.lock();
            if reason.map(Reason::code) == Some(Reason::AlreadyHave.code()) && applied.iter().any(|t| t == trace_id) {
                return;
            }
            if outcome == Outcome::Applied {
                if applied.len() == QUEUE_MAX {
                    applied.pop_front();
                }
                applied.push_back(trace_id.to_string());
            }
        }
        log::info!(target: "trace", "{}", line(outcome.name(), trace_id, key, None, reason, None));
        {
            let mut queue = self.queue.lock();
            if queue.len() == QUEUE_MAX {
                queue.pop_front();
            }
            queue.push_back(Waiting { trace_id: trace_id.to_string(), outcome, reason, at: now });
        }
        self.wake.notify_one();
    }

    /// The next request's worth, oldest first.
    pub fn take(&self, now: u64) -> Vec<Receipt> {
        let mut queue = self.queue.lock();
        let n = queue.len().min(PER_REQUEST);
        queue
            .drain(..n)
            .map(|w| Receipt {
                trace_id: w.trace_id,
                result: w.outcome.name(),
                reason: w.reason.map(Reason::code),
                age_ms: now.saturating_sub(w.at).min(AGE_MAX_MS),
            })
            .collect()
    }

    pub fn clear(&self) {
        self.queue.lock().clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    const COPY: &str = include_str!("catalogue.json");

    const REASONS: [Reason; 10] = [
        Reason::AlreadyHave,
        Reason::BlobMissing,
        Reason::DecryptFailed,
        Reason::HiddenHere,
        Reason::KeyMissing,
        Reason::LocalNewer,
        Reason::ManualMode,
        Reason::StoreFailed,
        Reason::UnknownAuthor,
        Reason::UnsupportedFormat,
    ];

    fn names(catalogue: &Value, list: &str) -> Vec<String> {
        catalogue[list].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect()
    }

    /// A code the server does not know fails the whole batch of receipts.
    #[test]
    fn every_name_is_in_the_catalogue() {
        let catalogue: Value = serde_json::from_str(COPY).unwrap();
        let outcomes = [Outcome::Applied, Outcome::Skipped, Outcome::Rejected].map(Outcome::name);
        let mut ours: Vec<&str> = [Step::Captured, Step::Queued, Step::Sent].map(Step::name).to_vec();
        ours.extend(outcomes);
        ours.sort_unstable();
        let mut theirs: Vec<&str> = catalogue["steps"]
            .as_object()
            .unwrap()
            .iter()
            .filter(|(_, side)| *side == "app")
            .map(|(step, _)| step.as_str())
            .collect();
        theirs.sort_unstable();
        assert_eq!(ours, theirs);
        assert_eq!(names(&catalogue, "receipt_results"), outcomes);

        let reasons = names(&catalogue, "receipt_reasons");
        for r in REASONS.into_iter().chain(crate::sync::vault::Reason::ALL.map(Reason::Vault)) {
            assert!(reasons.iter().any(|x| x == r.code()), "{}", r.code());
        }
        let actions = names(&catalogue, "actions");
        for a in [Action::Upsert, Action::Delete] {
            assert!(actions.iter().any(|x| x == action_name(a)));
        }
        let fields = names(&catalogue, "fields");
        let full = line("sent", "t", "note:i", Some(Action::Upsert), Some(Reason::AlreadyHave), Some(1));
        let logged: Value = serde_json::from_str(full.split_once(' ').unwrap().1).unwrap();
        for field in logged.as_object().unwrap().keys() {
            assert!(fields.contains(field), "{field} is not an allowed field");
        }
    }

    /// The outbox names refusals too, and the server's list is the same one.
    #[test]
    fn refusals_the_app_has_words_for_are_real_codes() {
        let catalogue: Value = serde_json::from_str(COPY).unwrap();
        let theirs = names(&catalogue, "refusals");
        for code in ["account_full", "entry_too_large", "invalid_blob", "newer_format", "not_a_member", "not_your_entry"] {
            assert!(theirs.iter().any(|x| x == code), "{code}");
            assert_eq!(crate::sync::outbox::Refusal::from_code(code).code(), code);
        }
        assert!(theirs.iter().any(|x| x == "newer_version") && theirs.iter().any(|x| x == "stale_update"));
    }

    /// The copy drifts silently otherwise. Skipped where the backend is not
    /// checked out beside the app, as on a CI runner.
    #[test]
    fn the_copy_matches_the_backend() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../orange-copy-paste-clipboard-backend/src/tracing/catalogue.json"
        );
        let Ok(theirs) = std::fs::read_to_string(path) else {
            eprintln!("skipped: no backend checkout beside the app");
            return;
        };
        let parse = |s: &str| serde_json::from_str::<Value>(s).unwrap();
        assert_eq!(parse(COPY), parse(&theirs), "copy src/tracing/catalogue.json over sync/catalogue.json");
    }

    #[test]
    fn receipts_go_out_oldest_first_in_requests_the_server_takes() {
        let r = Receipts::default();
        for i in 0..PER_REQUEST + 5 {
            r.note(Some(&format!("t{i}")), "note:a", Outcome::Skipped, Some(Reason::HiddenHere), 1_000);
        }
        r.note(None, "note:a", Outcome::Applied, None, 1_000);
        let first = r.take(1_250);
        assert_eq!(first.len(), PER_REQUEST);
        assert_eq!((first[0].trace_id.as_str(), first[0].age_ms), ("t0", 250));
        assert_eq!((first[0].result, first[0].reason), ("skipped", Some("hidden_here")));
        assert_eq!(r.take(1_250).len(), 5, "an item without a trace id leaves no receipt");
        assert!(r.take(1_250).is_empty());
    }

    #[test]
    fn a_second_delivery_does_not_undo_applied() {
        let r = Receipts::default();
        r.note(Some("t"), "note:a", Outcome::Applied, None, 0);
        r.note(Some("t"), "note:a", Outcome::Skipped, Some(Reason::AlreadyHave), 0);
        r.note(Some("u"), "note:b", Outcome::Skipped, Some(Reason::AlreadyHave), 0);
        let got: Vec<_> = r.take(0).into_iter().map(|w| (w.trace_id, w.result)).collect();
        assert_eq!(got, [("t".to_string(), "applied"), ("u".to_string(), "skipped")]);
    }

    #[test]
    fn a_long_queue_drops_its_oldest() {
        let r = Receipts::default();
        for i in 0..QUEUE_MAX + 3 {
            r.note(Some(&format!("t{i}")), "note:a", Outcome::Applied, None, 0);
        }
        let first = r.take(u64::MAX);
        assert_eq!(first[0].trace_id, "t3");
        assert_eq!(first[0].age_ms, AGE_MAX_MS, "past the server's range the whole batch is refused");
        assert_eq!(r.queue.lock().len(), QUEUE_MAX - PER_REQUEST);
    }
}
