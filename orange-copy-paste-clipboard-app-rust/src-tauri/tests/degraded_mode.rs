//! Degraded mode, end to end through the real clipboard store.
//!
//! Lives in its own integration test, and holds a single `#[test]`, because
//! latching the process as degraded is one-way and process-global. Split across
//! two tests in one binary, whichever ran second would see the other's latch.

use std::sync::Arc;

use notrover_smart_clipboard_app_rust_lib::clipboard::history::{ClipboardEntry, ClipboardHistory};
use notrover_smart_clipboard_app_rust_lib::health;
use notrover_smart_clipboard_app_rust_lib::storage::Db;

/// Each change is a transaction of its own, so nothing about a panic makes the
/// store unsafe to write: what is captured after one has to be there after the
/// restart the banner asks for, along with everything from before.
#[test]
fn a_panic_costs_nothing_across_the_restart() {
    let dir = std::env::temp_dir().join(format!("rovertools-degraded-{}", uuid::Uuid::new_v4()));
    let path = dir.join("store.db");
    {
        let mut history = ClipboardHistory::new();
        history.attach_db(Db::open(&path).expect("open"));
        history.push(ClipboardEntry::new_text("before".into()));

        // The hook's effect rather than a real panic: installing the hook needs
        // an AppHandle, and what matters is what every write does from here on.
        health::mark_degraded("internal error at test:1");
        assert!(health::is_degraded());
        history.push(ClipboardEntry::new_text("captured after the fault".into()));
        assert!(!health::write_failure_pending(), "a degraded session was reported as a full disk");
    }

    let mut restarted = ClipboardHistory::new();
    let db = Db::open(&path).expect("reopen");
    restarted.attach_db(Arc::clone(&db));
    assert!(restarted.load_from_db());
    let mut found: Vec<&str> = restarted.all().iter().map(|e| e.content.as_str()).collect();
    found.sort_unstable();
    assert_eq!(found, ["before", "captured after the fault"]);

    let file = dir.join("settings.json");
    health::replace_atomic(&file, b"{}").expect("a settings write still lands");
    assert_eq!(std::fs::read(&file).unwrap(), b"{}");
    drop((restarted, db));
    let _ = std::fs::remove_dir_all(&dir);
}
