//! What a new install starts with.
//!
//! These settings are written to `settings.json` once, on the first launch, and
//! not made the fallback for a missing key: an app that was already in use must
//! not start hidden, or install updates by itself, because it was updated.

use std::path::Path;

use serde_json::Value;

/// Any of these in the data folder means the app ran here before. The `.bin`
/// and sync files are from builds before `app.db`.
pub(crate) const TRACES: &[&str] = &[
    "settings.json",
    crate::storage::DB_FILE,
    "window-state.json",
    "history.bin",
    "pinned_entries.bin",
    "notes.bin",
    "notifications.bin",
    "id_map.json",
    "sync_state.json",
];

/// The switches that are on in a new install and off when unset. Run on startup
/// is on too, but the system keeps that one, not `settings.json`.
///
/// `walkthrough_pending` is no switch: the app shows its video while it is on, and
/// turns it off when the user closes that.
const SWITCHED_ON: &[&str] =
    &["start_minimized", "close_to_tray", "auto_install_updates", "walkthrough_pending"];

/// Left in the data folder by the setup window when the user turned Run on startup
/// off there, before the app's first launch would have turned it on.
pub const NO_STARTUP: &str = "no-run-on-startup";

/// Whether this first launch turns Run on startup on. Asked once: the mark goes.
pub fn runs_on_startup(app_data: &Path) -> bool {
    std::fs::remove_file(app_data.join(NO_STARTUP)).is_err()
}

pub fn is_first(app_data: &Path) -> bool {
    // A file that cannot be checked counts as there.
    TRACES.iter().all(|name| matches!(app_data.join(name).try_exists(), Ok(false)))
}

pub fn settings() -> crate::settings_file::Map {
    SWITCHED_ON.iter().map(|key| ((*key).to_string(), Value::Bool(true))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_empty_data_folder_is_a_first_launch() {
        let dir = std::env::temp_dir().join(format!("first-launch-{}", uuid::Uuid::new_v4()));
        assert!(is_first(&dir), "a folder that is not there yet");
        std::fs::create_dir_all(dir.join("logs")).unwrap();
        assert!(is_first(&dir), "logs are written before the check");
        for name in TRACES {
            std::fs::write(dir.join(name), b"x").unwrap();
            assert!(!is_first(&dir), "{name}");
            std::fs::remove_file(dir.join(name)).unwrap();
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn startup_is_on_unless_setup_said_no() {
        let dir = std::env::temp_dir().join(format!("first-launch-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(runs_on_startup(&dir));
        std::fs::write(dir.join(NO_STARTUP), b"").unwrap();
        assert!(is_first(&dir), "the mark is no sign of an earlier launch");
        assert!(!runs_on_startup(&dir));
        assert!(runs_on_startup(&dir), "said once");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn beta_versions_stay_off() {
        assert!(!settings().contains_key("update_channel"));
        assert!(settings().values().all(|v| v == &Value::Bool(true)));
    }
}
