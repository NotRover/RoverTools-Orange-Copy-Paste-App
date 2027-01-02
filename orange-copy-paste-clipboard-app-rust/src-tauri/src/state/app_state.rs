//! Tauri-managed application state injected into command handlers.

use parking_lot::Mutex;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use crate::clipboard::history::ClipboardHistory;
use crate::notes::NoteStore;
use crate::notifications::NotificationStore;
use crate::reminders::{LinkPopup, ReminderStore};
use crate::sync::SyncClient;

/// What the user is currently looking at, reported by the frontend on
/// navigation. Lets a group notification tell whether the user is already on
/// that group (so a desktop toast would be noise) rather than only asking
/// whether the window has focus. See `runtime::os_notify`.
#[derive(Default, Clone)]
pub struct UiView {
    /// The active screen id, matching the frontend's `AppScreen` ("groups",
    /// "clipboard", ...). Empty until the frontend first reports.
    pub screen: String,
    /// The group selected on the Groups screen, if any. Kept even when the
    /// screen is not "groups"; readers must check `screen` first.
    pub group_id: Option<String>,
}

/// State managed by Tauri and injected into every command handler.
pub struct AppState {
    /// The local database, opened once in `setup_runtime` before any store
    /// loads. Empty only if the file could not be opened, in which case the
    /// stores run in memory for the session and the health notice says so.
    pub db: std::sync::OnceLock<Arc<crate::storage::Db>>,
    /// Thread-safe clipboard history (most-recent first).
    pub history: Arc<Mutex<ClipboardHistory>>,
    /// When `true`, the clipboard watcher skips the next detected change
    /// (used to suppress re-adding an entry that was written back to the
    /// clipboard by `copy_entry` / `paste_entry`).
    pub suppress_next_capture: Arc<AtomicBool>,
    /// Cached mirror of the `keep_history` setting (default on). Read at exit:
    /// when off, entries that are not saved and not in the cloud or a group
    /// are dropped then.
    pub keep_history: Arc<AtomicBool>,
    /// When `true`, closing the main window hides it to the system tray
    /// instead of quitting the app.
    pub close_to_tray: Arc<AtomicBool>,
    /// Whether something worth a notification-centre row may also raise an OS
    /// toast. Only ever consulted while the app is unfocused - see
    /// `runtime::os_notify`.
    pub os_notifications: Arc<AtomicBool>,
    /// When `true`, the app starts hidden (minimized to tray).
    pub start_minimized: Arc<AtomicBool>,
    /// When `true`, a small toast is shown at the bottom-right of the screen
    /// whenever new clipboard content is captured.
    pub notification_enabled: Arc<AtomicBool>,
    /// When `true`, show notifications for copy operations.
    pub notif_copy: Arc<AtomicBool>,
    /// When `true`, show notifications for paste operations.
    pub notif_paste: Arc<AtomicBool>,
    /// When `true` (the default), every new clipboard entry is automatically
    /// added to the "Saved" label so it persists across restarts.
    pub autosave: Arc<AtomicBool>,
    /// When `true` (the default), copying content already in history moves
    /// that entry to the top instead of adding a second one.
    pub move_repeats: Arc<AtomicBool>,
    /// When `true`, show the startup splash screen on launch.
    pub show_splash: Arc<AtomicBool>,
    /// Raised by the splash while it is auto-installing an update on startup, so
    /// the fallback close timer holds off instead of tearing the toast down
    /// mid-download. Cleared when the auto-update finishes or fails.
    pub splash_updating: Arc<AtomicBool>,
    /// IDs of the entries currently in the OS clipboard: one after a normal
    /// copy, every entry of a batch after a bulk copy, newest first.
    pub active_clipboard_ids: Arc<Mutex<Vec<String>>>,
    /// Thread-safe notes store.
    pub notes: Arc<Mutex<NoteStore>>,
    /// Notification centre feed - invites, group activity, reminders.
    pub notifications: Arc<Mutex<NotificationStore>>,
    /// Links to come back to. Take this lock before `link_popup`.
    pub reminders: Arc<Mutex<ReminderStore>>,
    /// When `true` (the default), copying a link to a post or a video offers a
    /// reminder for it.
    pub link_reminders: Arc<AtomicBool>,
    /// What the reminder popup is showing, and what waits for it.
    pub link_popup: Arc<Mutex<LinkPopup>>,
    /// Cloud sync client.  `None` when sync is disabled or the user is not
    /// logged in.  Wrapped in a Mutex so it can be initialized lazily during
    /// `setup_runtime` or when the user enables sync via `sync_set_enabled`.
    pub sync_client: Mutex<Option<Arc<SyncClient>>>,
    /// What screen/group the user is currently viewing. Consulted by
    /// `runtime::os_notify` so a comment on a group you are already reading does
    /// not also fire a desktop toast.
    pub ui_view: Arc<Mutex<UiView>>,
}
