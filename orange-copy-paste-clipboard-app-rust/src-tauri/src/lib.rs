//! Smart Clipboard – Tauri/Rust backend.

pub mod clipboard;
pub mod clock;
pub mod first_launch;
pub mod folders;
pub mod health;
pub mod logging;
pub mod notes;
pub mod notifications;
pub mod reminders;
pub mod runtime;
pub mod settings_file;
#[cfg(windows)]
mod setup;
pub mod state;
pub mod storage;
pub mod sync;
pub mod updater;

pub use state::AppState;

use crate::clipboard::history::ClipboardHistory;
use parking_lot::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{Emitter, Manager};

pub type SharedHistory = Arc<Mutex<ClipboardHistory>>;
type SuppressFlag = Arc<AtomicBool>;

/// How often the liveness probe takes and releases every store lock.
const BEAT_INTERVAL_MS: u64 = 2000;

/// How long an exit or a relaunch waits for a refresh-token rotation to become
/// durable.
///
/// Sized from the keychain write's own retry ladder - `KEYCHAIN_WRITE_BACKOFF_MS`
/// in `sync/crypto.rs` spends 2420 ms across its five attempts - plus the write.
/// A rotation that is going to succeed should not be cut off one step from the
/// end, and the point of waiting is lost if the budget is shorter than the thing
/// being waited for.
const EXIT_DRAIN_MS: u64 = 3000;

const DRAIN_POLL_MS: u64 = 25;

/// How long a quit or a restart waits, in all, for sync work already running
/// (uploads and blob downloads) and then for a token rotation. What is still
/// running after it is on disk in the pending-work record and finishes on the
/// next launch.
const SYNC_DRAIN_MS: u64 = 10_000;

/// Set while a sync drain has the main window hidden, so a restart that fails
/// can put it back.
static DRAIN_HID_WINDOW: AtomicBool = AtomicBool::new(false);

/// Set once the runtime has been asked for a restart. The exit that follows
/// keeps every entry instead of dropping the ones nothing keeps.
static RESTARTING: AtomicBool = AtomicBool::new(false);

/// Set while a quit waits for sync work. Opening the app again meanwhile sets
/// [`QUIT_CANCELLED`], and the app stays instead of closing on the user.
static QUIT_DRAINING: AtomicBool = AtomicBool::new(false);
static QUIT_CANCELLED: AtomicBool = AtomicBool::new(false);

/// Stop new sync work and wait for what is running, then return what is left
/// of [`SYNC_DRAIN_MS`] for the rotation drain.
///
/// Returns at once when nothing is running. Otherwise the main window hides
/// and a notice, which stays up until the app exits, says why it has not gone
/// yet. A timeout is recorded, never enforced, as with [`drain_token_rotation`]:
/// the work left over is named in the pending-work record, so the next launch
/// runs it and the exit prune keeps its entry. Called from a plain thread,
/// never the main one: the notice needs the event loop running to show.
pub(crate) fn drain_sync_work(app: &tauri::AppHandle, restarting: bool) -> u64 {
    let start = std::time::Instant::now();
    let left = || SYNC_DRAIN_MS.saturating_sub(start.elapsed().as_millis() as u64);
    let Some(sync) = app.state::<AppState>().sync_client.lock().clone() else {
        return SYNC_DRAIN_MS;
    };
    sync.begin_quit();
    if !sync.work_running() {
        return SYNC_DRAIN_MS;
    }
    if let Some(w) = app.get_webview_window("main") {
        if w.is_visible().unwrap_or(false) && w.hide().is_ok() {
            DRAIN_HID_WINDOW.store(true, Ordering::SeqCst);
        }
    }
    crate::runtime::notifications::notify_finishing_sync(app, restarting);
    QUIT_DRAINING.store(!restarting, Ordering::SeqCst);
    while sync.work_running() && left() > 0 && !QUIT_CANCELLED.load(Ordering::SeqCst) {
        std::thread::sleep(std::time::Duration::from_millis(DRAIN_POLL_MS));
    }
    QUIT_DRAINING.store(false, Ordering::SeqCst);
    if sync.work_running() && !QUIT_CANCELLED.load(Ordering::SeqCst) {
        crate::health::note(
            "exit: sync work did not finish",
            "the process is leaving with uploads or downloads running; the next launch runs them",
        );
    }
    left()
}

/// A quit or restart that was asked for did not happen (the user opened the
/// app again, or an update failed to install): sync starts again, and the
/// window a drain hid comes back.
pub(crate) fn resume_after_failed_restart(app: &tauri::AppHandle) {
    let sync = app.state::<AppState>().sync_client.lock().clone();
    if let Some(sync) = sync {
        sync.end_quit();
    }
    crate::runtime::popup_windows::hide_popup(app, "notification");
    if DRAIN_HID_WINDOW.swap(false, Ordering::SeqCst) {
        crate::runtime::tray::show_main_window(app);
    }
}

/// Wait, up to `budget_ms`, for this process to finish spending a refresh token.
///
/// GoTrue revokes a refresh token the instant it is presented, so between that
/// request and the keychain write the account's only live credential exists
/// nowhere but memory. Dying there is not a retryable failure: the next launch
/// presents a token the server has already thrown away, and the user needs a
/// password. Every other kind of shutdown work is best-effort; this one is the
/// difference between a session and a sign-in.
///
/// Synchronous and runtime-free on purpose. Every caller is either Tauri's main
/// thread or a plain `std::thread`, and none of them may reach into the sync
/// module's runtime - so this polls an atomic rather than awaiting anything.
///
/// Returns whether the window closed in time. A timeout is recorded, never
/// enforced: an app that cannot be quit is a worse bug than a session that has
/// to be signed into again.
pub(crate) fn drain_token_rotation(budget_ms: u64) -> bool {
    if !crate::sync::client::rotation_in_flight() {
        return true;
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(budget_ms);
    while std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(DRAIN_POLL_MS));
        if !crate::sync::client::rotation_in_flight() {
            return true;
        }
    }
    crate::health::note(
        "exit: a refresh token rotation did not finish",
        "the process is leaving mid-rotation, so the next launch may have to sign in",
    );
    false
}

/// The drain a self-restart runs before it asks for the restart: the runtime
/// ignores an objection to a restart's exit, so nothing can wait there. Sync
/// work goes first, so what it lands is in the database before the token
/// rotation is waited on. Blocks for up to [`SYNC_DRAIN_MS`], so the callers
/// run it off the main thread.
pub(crate) fn drain_for_restart(app: &tauri::AppHandle) {
    let left = drain_sync_work(app, true);
    drain_token_rotation(left.min(EXIT_DRAIN_MS));
}

/// The last thing the process does with history: with Keep history off, drop
/// the entries nothing keeps, and their files.
///
/// Everything else is already in the database, written as it changed. Saved
/// entries stay. So do entries in the cloud or a group, queued, or with an
/// upload or download under way, all of which this device's sync records name;
/// the rest go, rows and files, unless the system clipboard still points at
/// one of the files. A record that would not read keeps everything. A restart
/// skips this: it may be an update that hands the app back.
///
/// Never call this while holding `sync_client`, `history`, or any lock that
/// `SyncClient::keep_keys` takes. It takes those while holding `history`, so no
/// code may take `history` while holding one of them.
pub(crate) fn prune_unkept_on_exit(app: &tauri::AppHandle) {
    let state: tauri::State<'_, AppState> = app.state();
    if state.keep_history.load(Ordering::Relaxed) {
        return;
    }
    // What the system clipboard holds as files, read before the history lock:
    // an OS call. A clipboard that will not read may hold any file, so nothing
    // is deleted then.
    let Some(clipboard_refs) = crate::clipboard::files::clipboard_file_paths() else {
        return;
    };
    // The client, cloned out of the slot so the slot is not held across the
    // history lock. With sync off, this device's records in the database still
    // name what is in the cloud or a group; read under the slot, so no client
    // is built over these tables meanwhile.
    let (client, in_db) = {
        let slot = state.sync_client.lock();
        match slot.clone() {
            Some(s) => (Some(s), None),
            None => (None, state.db.get().and_then(|db| keep_keys_in_db(db))),
        }
    };
    let mut history = state.history.lock();
    // Read while the history lock is held: an entry that lands in history is
    // named by its sync record before it lands (see `merge_pulled`), so none
    // can arrive between this read and the delete it feeds.
    let kept = match client {
        Some(s) => s.keep_keys(),
        None => in_db,
    };
    let Some(kept) = kept else {
        return;
    };
    let kept: std::collections::HashSet<String> = kept
        .into_iter()
        .filter_map(|k| k.strip_prefix("clipboard:").map(str::to_owned))
        .collect();
    history.drop_unkept(|id| kept.contains(id), &clipboard_refs);
}

/// Every entry key this device's sync records name, for the exit prune with
/// sync off: the id map's keep set, the outbox, and the pending-work record. `None`
/// when any of them will not read, which keeps everything this time rather
/// than nothing.
fn keep_keys_in_db(db: &crate::storage::Db) -> Option<std::collections::HashSet<String>> {
    let mut keys = crate::sync::id_map::IdMap::keep_keys_in(db)?;
    keys.extend(crate::sync::outbox::Outbox::keep_keys_in(db)?);
    keys.extend(crate::sync::pending_work::PendingWork::keys_in(db)?);
    Some(keys)
}

/// The bundle identifier before the 2026 rename that dropped a personal handle
/// (`com.spect.*`). Kept only so an existing install's data can be carried across
/// the rename once; safe to delete a few releases after the renamed build ships.
const LEGACY_APP_DATA_IDENTIFIER: &str = "com.spect.orange-copy-paste";

/// TEMPORARY (added with the 2026 `com.spect.*` -> `io.github.notrover.*` identifier
/// rename). Delete this function and `migrate_legacy_webview_storage` together, with
/// `copy_dir_recursive`, `LEGACY_APP_DATA_IDENTIFIER`, their calls in `run` and
/// `setup`, the webview tests and the Windows `dirs` dependency, once every install has
/// run a renamed build at least once - a few stable releases after the rename ships.
/// At that point no install still keeps its data under the old identifier, so both
/// only ever no-op.
///
/// Copy the previous identifier's app-data folder into the current one, once.
///
/// The bundle identifier keys `app_data_dir()`, so renaming it points the app at
/// a fresh, empty folder and the user's history, notes and settings look wiped -
/// the old files are orphaned on disk, not gone. This copies them forward on the
/// first launch of the renamed build, before anything reads `app_data_dir`. It
/// copies rather than moves, so a failure leaves the old data untouched, and it
/// runs only when the new folder holds nothing yet, so it never clobbers a real
/// install and is a no-op on every later launch. The OS keychain is not keyed by
/// the identifier, so sign-in state carries over without any help here.
///
/// Returns the line for `crash.log`, which has no directory yet when this runs.
fn migrate_legacy_app_data(app: &tauri::AppHandle) -> Option<(&'static str, String)> {
    use tauri::Manager;
    let Ok(standard) = app.path().app_data_dir() else {
        return None;
    };
    let new_dir = crate::folders::data_dir(app).ok()?;
    let old_dir = standard.parent()?.join(LEGACY_APP_DATA_IDENTIFIER);
    if old_dir == new_dir || !old_dir.is_dir() {
        return None;
    }
    // Skip when the new location already holds data: an install that has run
    // before, or a migration that already happened.
    let new_has_data = std::fs::read_dir(&new_dir)
        .map(|it| {
            let from_setup = [crate::folders::FILE, crate::first_launch::NO_STARTUP];
            it.flatten().any(|e| from_setup.iter().all(|name| e.file_name() != *name))
        })
        .unwrap_or(false);
    if new_has_data {
        return None;
    }
    let paths = format!("{} -> {}", old_dir.display(), new_dir.display());
    Some(match copy_dir_recursive(&old_dir, &new_dir, &[]) {
        Ok(()) => ("migrate: carried app-data across the identifier rename", paths),
        Err(e) => ("migrate: app-data copy failed", format!("{paths}: {e}")),
    })
}

/// TEMPORARY - goes with `migrate_legacy_app_data`; its note says when.
///
/// Copy the previous identifier's WebView2 `localStorage` into the current
/// profile, once. The roots are the WebView2 user data folders tauri picks,
/// `%LOCALAPPDATA%\<identifier>`, for the old and the current identifier.
///
/// The profile is keyed by the identifier too, but it lives under local app
/// data rather than `app_data_dir`, so the app-data copy never reached it and
/// the rename reset every preference React keeps in `localStorage`: theme,
/// layouts, sort orders, labels, filters, pane widths. `Local Storage` is the
/// only part that holds user data - the app keeps nothing in IndexedDB, cookies
/// or caches - and the leveldb `LOCK` file is left behind; leveldb makes its own.
///
/// Runs only while the new profile has no `Local Storage`, so it never merges
/// into or overwrites a store WebView2 already made. The copy lands in a sibling
/// named for this process and is renamed into place, so a failure leaves no
/// half-copied store that looks complete, and WebView2 starts an empty one as it
/// would have without this. A sibling a killed launch left is removed once the
/// store is in place. The old profile is left as it was.
///
/// `None` when there was nothing to do.
#[cfg(windows)]
fn migrate_legacy_webview_storage(
    old_root: &std::path::Path,
    new_root: &std::path::Path,
) -> Option<std::io::Result<()>> {
    let store = std::path::Path::new("EBWebView")
        .join("Default")
        .join("Local Storage");
    let (from, to) = (old_root.join(&store), new_root.join(&store));
    if old_root == new_root || !from.is_dir() || to.exists() {
        return None;
    }
    let staging = to.with_file_name(format!("Local Storage.migrating-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&staging);
    let copied = copy_dir_recursive(&from, &staging, &["LOCK"])
        .and_then(|()| std::fs::rename(&staging, &to));
    if copied.is_err() {
        let _ = std::fs::remove_dir_all(&staging);
    } else if let Some(Ok(siblings)) = to.parent().map(std::fs::read_dir) {
        // A launch killed mid-copy leaves its sibling behind. Cleared only once
        // the store is in place: before, it could be another first launch's copy
        // in progress, and none can be renamed over the store now.
        for e in siblings.flatten() {
            if e.file_name().to_string_lossy().starts_with("Local Storage.migrating-") {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }
    Some(copied)
}

/// Recursively copy a directory tree, leaving out files named in `skip`. Used
/// once by each of the identifier-rename migrations.
fn copy_dir_recursive(
    from: &std::path::Path,
    to: &std::path::Path,
    skip: &[&str],
) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let src = entry.path();
        let dst = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir_recursive(&src, &dst, skip)?;
        } else if !skip.iter().any(|s| entry.file_name() == *s) {
            std::fs::copy(&src, &dst)?;
        }
    }
    Ok(())
}

/// Read every boolean flag from one already-loaded settings map.
///
/// One read for the whole startup rather than one per key: nine reads of the
/// same file gave nine chances to hit a transient failure, and a missed
/// `keep_history` costs the user their restored history.
fn bool_setting(map: Option<&crate::settings_file::Map>, key: &str, default: bool) -> bool {
    map.and_then(|m| m.get(key)?.as_bool()).unwrap_or(default)
}

/// Kill any other running instance of this executable before we start.
/// This releases OS-level global hotkeys held by the old process, preventing
/// the "HotKey already registered" panic on rapid restarts during development.
/// Failures are silently ignored.
fn kill_previous_instance() {
    let victims = other_instances();
    if victims.is_empty() {
        return;
    }

    wait_out_rotation(&victims);
    for pid in &victims {
        kill_pid(*pid);
    }

    // Give the OS a moment to reclaim the global hotkeys.
    let ms = if cfg!(windows) { 400 } else { 300 };
    std::thread::sleep(std::time::Duration::from_millis(ms));
}

/// The other running copies of this executable.
fn other_instances() -> Vec<u32> {
    let exe = std::env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_default();
    if exe.is_empty() {
        return Vec::new();
    }
    let current_pid = std::process::id();
    list_instance_pids(&exe)
        .into_iter()
        .filter(|pid| *pid != current_pid && *pid != 0)
        .collect()
}

/// Path of the marker a self-initiated restart drops so the replacement launch
/// knows to take over the running copy instead of deferring to it.
///
/// Temp dir for the same reason as the rotation marker: `run()` executes before
/// Tauri is built, so there is no `AppHandle` to resolve an app-data path from,
/// and `%TEMP%` / `$TMPDIR` is the one place both processes agree on.
fn restart_takeover_marker_path() -> std::path::PathBuf {
    // `%TEMP%` is already per-user; `/tmp` is not.
    #[cfg(windows)]
    let scope = String::new();
    #[cfg(not(windows))]
    let scope = std::env::var("USER")
        .map(|u| format!("-{u}"))
        .unwrap_or_default();
    std::env::temp_dir().join(format!("orange-copy-paste-restart-takeover{scope}.lock"))
}

/// Announce that this process is about to restart itself (update install or
/// health recovery), so its replacement replaces the running copy rather than
/// surfacing it. Best-effort: if the write fails the worst case is the
/// replacement surfacing the dying process instead of taking over, which
/// resolves on the next launch.
pub(crate) fn mark_self_restart() {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let _ = std::fs::write(restart_takeover_marker_path(), now.to_string());
}

/// Consume the self-restart marker, returning `true` when a fresh one was
/// present. The marker is removed either way. A stale marker - left by a crash
/// between the mark and a relaunch that never happened - is ignored, so it can
/// never force a user's later relaunch to replace the running app instead of
/// focusing it.
fn consume_self_restart_marker() -> bool {
    let path = restart_takeover_marker_path();
    let Ok(contents) = std::fs::read_to_string(&path) else {
        return false;
    };
    let _ = std::fs::remove_file(&path);
    let Ok(stamped) = contents.trim().parse::<u128>() else {
        return false;
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    // A restart takes seconds; two minutes is a wide margin that still rejects a
    // marker orphaned by a crash.
    now.saturating_sub(stamped) < 120_000
}

/// Hold off the kill while the instance being replaced is spending a refresh
/// token.
///
/// The exit drain cannot help here: the victim never learns it is about to die,
/// and a forced termination gives it nothing to finish with. So the killer has
/// to be the one that waits, which is why the rotation marker is a file rather
/// than the in-process counter the drain reads.
///
/// The marker names the process that claimed it, and that name is what keeps
/// this cheap. A marker abandoned by a crash belongs to a pid that is not among
/// the instances we are about to kill, so it costs a single file read rather
/// than the full wait on every launch that follows.
fn wait_out_rotation(victims: &[u32]) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(EXIT_DRAIN_MS);
    loop {
        match crate::sync::client::rotation_marker_pid() {
            Some(pid) if victims.contains(&pid) => {}
            // Either nothing is rotating, or what is rotating belongs to a
            // process we are not about to kill.
            _ => return,
        }
        if std::time::Instant::now() >= deadline {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(DRAIN_POLL_MS));
    }
}

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

/// PIDs of all running processes whose image name is `exe`.
#[cfg(windows)]
fn list_instance_pids(exe: &str) -> Vec<u32> {
    use std::os::windows::process::CommandExt;
    let Ok(output) = std::process::Command::new("tasklist")
        .args(["/FI", &format!("IMAGENAME eq {exe}"), "/FO", "CSV", "/NH"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    else {
        return Vec::new();
    };
    // CSV lines look like: "executable.exe","12345","Console","1","10,000 K"
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| {
            line.split(',')
                .nth(1)?
                .trim()
                .trim_matches('"')
                .parse()
                .ok()
        })
        .collect()
}

#[cfg(windows)]
fn kill_pid(pid: u32) {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/F"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
}

#[cfg(not(windows))]
fn list_instance_pids(exe: &str) -> Vec<u32> {
    let Ok(output) = std::process::Command::new("pgrep").args(["-x", exe]).output() else {
        return Vec::new();
    };
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.trim().parse().ok())
        .collect()
}

#[cfg(not(windows))]
fn kill_pid(pid: u32) {
    let _ = std::process::Command::new("kill")
        .args(["-9", &pid.to_string()])
        .output();
}

fn create_shared_history() -> SharedHistory {
    Arc::new(Mutex::new(ClipboardHistory::new()))
}

fn setup_runtime(
    app: &mut tauri::App,
    history: &SharedHistory,
    suppress: &SuppressFlag,
) -> Result<(), Box<dyn std::error::Error>> {
    // Resolve paths once, reuse everywhere.
    let app_data = crate::folders::data_dir(app.handle()).ok();
    crate::folders::allow_media(app.handle());
    let path = |name: &str| app_data.as_ref().map(|d| d.join(name));

    let images_dir = path("images");
    let received_files_dir = path("received-files");
    let settings_file = path("settings.json");

    // Configure the images directory so pushed images are saved to disk.
    if let Some(ref dir) = images_dir {
        history.lock().set_images_dir(dir.clone());
    }
    // And the dir where synced file entries are extracted, so a save can
    // delete the subdir of an entry that was removed.
    if let Some(ref dir) = received_files_dir {
        history.lock().set_received_files_dir(dir.clone());
    }

    // Before anything is written to the data folder.
    let first_launch = app_data.as_deref().is_some_and(crate::first_launch::is_first);
    if first_launch {
        let map = crate::first_launch::settings();
        let written = settings_file.as_deref().is_some_and(|p| {
            serde_json::to_string_pretty(&map)
                .is_ok_and(|json| crate::health::write_atomic(p, json.as_bytes()).is_ok())
        });
        if !written {
            log::warn!(target: "storage", "the settings of a new install were not written");
        }
        if app_data.as_deref().is_none_or(crate::first_launch::runs_on_startup) {
            crate::runtime::commands::set_autostart(app.handle().clone(), true);
        }
    }

    // One read of settings.json for every flag below.
    let settings = settings_file.as_deref().and_then(|p| {
        match crate::settings_file::read_map(p) {
            // Keys from before 0.8.0 take their new names, here and in the file.
            Ok(mut map) => {
                if crate::storage::renames::settings(&mut map) {
                    let written = serde_json::to_string_pretty(&map)
                        .is_ok_and(|json| crate::health::write_atomic(p, json.as_bytes()).is_ok());
                    if !written {
                        log::warn!(target: "storage", "settings.json kept its old names: not written");
                    }
                }
                Some(map)
            }
            Err(crate::settings_file::ReadError::Absent) => None,
            Err(crate::settings_file::ReadError::Unreadable(e))
            | Err(crate::settings_file::ReadError::Malformed(e)) => {
                crate::health::note(
                    "startup: settings.json could not be read",
                    &format!("{e} - every preference falls back to its default this launch"),
                );
                None
            }
        }
    });
    let keep_enabled = bool_setting(settings.as_ref(), "keep_history", true);

    // The database, before any store loads. A file that will not open leaves
    // the app on a private in-memory database for the session - everything
    // works, nothing persists - and the write notice tells the user.
    let mut db_on_disk = false;
    let db = match app_data.as_ref().map(|d| d.join(crate::storage::DB_FILE)) {
        Some(path) => match crate::storage::Db::open(&path) {
            Ok(db) => {
                db_on_disk = true;
                db
            }
            Err(e) => {
                crate::health::note_store_write_failed("open app.db", &e);
                crate::storage::Db::open_in_memory()
            }
        },
        None => crate::storage::Db::open_in_memory(),
    };
    let _ = app.state::<AppState>().db.set(Arc::clone(&db));
    let db = Some(db);

    // An old data folder goes only once the database opened from the new one.
    if db_on_disk {
        crate::folders::clear_leftovers();
    }

    // Encryption at rest, before any store loads or imports: a key that is
    // there opens the sealed rows, and an import under it writes sealed rows.
    let startup_cipher = crate::storage::cipher::at_startup(bool_setting(
        settings.as_ref(),
        crate::storage::commands::SETTING_KEY,
        false,
    ));
    history.lock().set_cipher(startup_cipher.cipher.clone());
    history.lock().set_secret_cipher(crate::storage::cipher::secrets_at_startup());
    crate::clipboard::secret::apply_formats(&crate::clipboard::secret::FormatSettings::from_value(
        settings.as_ref().and_then(|m| m.get(crate::clipboard::secret::FORMATS_SETTING)),
    ));
    app.state::<AppState>().notes.lock().set_cipher(startup_cipher.cipher.clone());
    // Whether any file of an older build was imported this launch. The retired
    // copies are removed on the next launch, not this one.
    let mut imported = false;
    if let (Some(dir), Some(db)) = (&app_data, &db) {
        imported |= crate::storage::import::sync_records(dir, db);
    }

    // Load history: from the database, or from the files of an older build the
    // first time, which moves them into the database. An older build defaulted
    // Keep history to off and, when off, never read history.bin, so a stale copy
    // there must not come back. Settings that are absent or unreadable keep it:
    // dropping what the user expected to keep cannot be undone, keeping extra
    // entries can.
    if let (Some(dir), Some(db)) = (&app_data, &db) {
        let legacy_keep = settings.as_ref().is_none_or(|m| {
            m.get("keep_history")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false)
        });
        let mut hist = history.lock();
        if crate::storage::import::history(dir, &mut hist, db, legacy_keep) {
            imported = true;
        } else {
            hist.attach_db(Arc::clone(db));
            hist.load_from_db();
        }
    }

    // Notes and the notification feed, the same way: the table, or the older
    // build's file once, moved into the table.
    if let (Some(dir), Some(db)) = (&app_data, &db) {
        let state_ref: tauri::State<'_, AppState> = app.state();
        let mut notes = state_ref.notes.lock();
        if crate::storage::import::notes(dir, &mut notes, db) {
            imported = true;
        } else {
            notes.attach_db(Arc::clone(db));
            notes.load_from_db();
        }
        drop(notes);
        let mut feed = state_ref.notifications.lock();
        if crate::storage::import::notifications(dir, &mut feed, db) {
            imported = true;
        } else {
            feed.attach_db(Arc::clone(db));
            feed.load_from_db();
        }
    }
    // Reminders are younger than the database, so there is no file to import.
    if let Some(db) = &db {
        let state_ref: tauri::State<'_, AppState> = app.state();
        let mut reminders = state_ref.reminders.lock();
        reminders.set_cipher(startup_cipher.cipher.clone());
        reminders.attach_db(Arc::clone(db));
        reminders.load_from_db(crate::clock::local_ms());
    }
    // The launch after the import, on the real file, is proof enough that the
    // database holds what the files did: the retired copies go, with the
    // files older builds left that nothing reads.
    if let Some(dir) = &app_data {
        if db_on_disk && !imported {
            crate::storage::import::remove_retired(dir);
        }
    }
    if startup_cipher.finish_turning_off {
        let state_ref: tauri::State<'_, AppState> = app.state();
        crate::storage::commands::finish_turning_off(&history, &state_ref.notes, &state_ref.reminders);
    }

    // Drop anything a history written before the capture cap can be holding.
    // Placed after the loads, so it sees everything that made it into memory,
    // and after the notification store is up so the notice can be recorded.
    {
        let state_ref: tauri::State<'_, AppState> = app.state();
        let dropped = state_ref.history.lock().drop_oversized();
        if !dropped.is_empty() {
            crate::clipboard::commands::notify_oversized_dropped(app.handle(), &dropped);
        }
    }

    // Seed the in-memory boolean flags from disk.
    let state_ref: tauri::State<'_, AppState> = app.state();
    state_ref
        .keep_history
        .store(keep_enabled, Ordering::Relaxed);
    for (key, flag, default) in [
        ("close_to_tray", &state_ref.close_to_tray, false),
        ("os_notifications", &state_ref.os_notifications, true),
        ("start_minimized", &state_ref.start_minimized, false),
        ("autosave", &state_ref.autosave, true),
        ("move_repeats", &state_ref.move_repeats, true),
        ("show_splash", &state_ref.show_splash, true),
        // notification defaults to true when the key is absent from settings.json.
        // Operation-based notification flags also default to true.
        ("notification", &state_ref.notification_enabled, true),
        ("notif_copy", &state_ref.notif_copy, true),
        ("notif_paste", &state_ref.notif_paste, true),
        (crate::reminders::OFFER_SETTING, &state_ref.link_reminders, true),
    ] {
        flag.store(bool_setting(settings.as_ref(), key, default), Ordering::Relaxed);
    }

    // Set up system tray icon and menu.
    crate::runtime::tray::setup_tray(app)?;

    // Liveness probe: takes and releases every store lock every couple of
    // seconds, so a completed pass proves none of them are wedged. The watchdog
    // warns the user when the beats stop arriving.
    {
        let handle = app.handle().clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(std::time::Duration::from_millis(BEAT_INTERVAL_MS));
            {
                let state: tauri::State<'_, AppState> = handle.state();
                drop(state.sync_client.lock());
                drop(state.history.lock());
                drop(state.notes.lock());
                drop(state.notifications.lock());
                drop(state.reminders.lock());
            }
            crate::health::beat();
        });

        crate::health::start_stall_watchdog(app.handle().clone());
    }

    crate::runtime::popup_windows::setup_popup_windows(app)?;
    crate::runtime::hotkeys::register_global_shortcuts(app)?;
    crate::runtime::clipboard_watcher::start_clipboard_watcher(
        &app.handle().clone(),
        Arc::clone(history),
        Arc::clone(suppress),
    );
    crate::reminders::start_sweep(app.handle());
    crate::runtime::popup_windows::setup_main_window_focus_handler(app);
    // A move restarts the app from Settings, so the window comes back after it.
    crate::runtime::window_state::restore(app, first_launch || crate::folders::moved_now());
    crate::folders::report_move(app.handle());
    crate::runtime::window_state::setup_tracking(app);

    // Initialize cloud sync if it was enabled when the app last quit.
    //
    // Through the same helper the commands use, not a second hand-rolled
    // construction: building the client is only half of starting sync, and the
    // half this path used to skip - the background pull and reminder loops - could
    // never be repaired later, because every command that would have started
    // them returns the client this path already installed. The gate stays out
    // here because the helper deliberately does not consult `enabled`; a
    // sign-in has to be able to build a client before sync was ever turned on.
    let sync_config = crate::sync::config::SyncConfig::load(&app.handle().clone());
    if sync_config.enabled {
        let handle = app.handle().clone();
        let state = app.state::<AppState>();
        if let Err(e) = crate::sync::commands::get_or_create_client_with(&state, &handle, sync_config)
        {
            log::warn!(target: "sync", "init failed: {e}");
            crate::health::note("sync: could not start at launch", &e);
        }
    }

    // An in-place update reinstalls the app, and on Windows that rewrites the
    // executable the startup entry points at. Rewrite the entry from where this
    // build actually lives, so "Run on startup" survives an update instead of
    // silently pointing at a path the installer replaced.
    crate::runtime::commands::reconcile_autostart(&app.handle().clone());

    // Last: the update check is the least urgent thing the app does, and it
    // sleeps before running anyway.
    crate::updater::spawn_startup_check(&app.handle().clone());

    Ok(())
}

/// Parse a `--trigger <action>` argument out of a process argv, returning the
/// action string (`"copy"` / `"paste"`). Accepts both the group-separated
/// (`--trigger copy`) and `=`-joined (`--trigger=copy`) forms.
///
/// This backs the Wayland popup fallback: users bind a compositor keybind to
/// `rovertools --trigger copy|paste`, and that relaunch is routed to the
/// running instance by the single-instance plugin.
fn parse_trigger_action(args: &[String]) -> Option<String> {
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let Some(rest) = arg.strip_prefix("--trigger") else {
            continue;
        };
        if let Some(val) = rest.strip_prefix('=') {
            if !val.is_empty() {
                return Some(val.to_string());
            }
        } else if rest.is_empty() {
            // Group-separated form: the value is the next argument.
            if let Some(next) = it.next() {
                return Some(next.clone());
            }
        }
    }
    None
}

/// What an `orange://` URL is asking for.
#[derive(Debug, PartialEq)]
enum DeepLink {
    /// `orange://join?code=<invite code>`
    Join(String),
    /// `orange://reset?code=<one-time code>` - the password-reset mail, by way of
    /// the web page the link actually points at.
    Reset(String),
}

/// Read an `orange://` URL.
///
/// Keyed on the host, with one deliberate exception: anything other than `reset`
/// that carries a code is a join. Invite links in the wild predate the host being
/// meaningful (`orange://join?code=`, and older lax forms), and they have been
/// pasted into mail that is not going to be re-sent.
fn parse_deep_link(url: &str) -> Option<DeepLink> {
    let rest = url.strip_prefix("orange://")?;
    let (host, query) = rest.split_once('?')?;
    let code = query.split('&').find_map(|pair| {
        let value = pair.strip_prefix("code=")?.trim();
        (!value.is_empty()).then(|| value.to_string())
    })?;
    let host = host.trim_end_matches('/');
    Some(if host == "reset" {
        DeepLink::Reset(code)
    } else {
        DeepLink::Join(code)
    })
}

/// Hand an opened `orange://` URL to the UI. A URL that asks for nothing we
/// recognize is ignored rather than surfacing an error for something the user
/// never typed.
///
/// Raising the window happens *before* the parse, so a bare `orange://` is a
/// usable "bring the app forward" link. The OAuth callback page in the browser
/// uses exactly that as its manual fallback.
fn dispatch_deep_link(app: &tauri::AppHandle, url: &str) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.set_focus();
    }
    match parse_deep_link(url) {
        Some(DeepLink::Join(code)) => {
            let _ = app.emit("groups:join-code", serde_json::json!({ "code": code }));
        }
        Some(DeepLink::Reset(code)) => {
            let _ = app.emit("sync:password-reset", serde_json::json!({ "code": code }));
        }
        None => {}
    }
}

/// Dispatch a forwarded CLI invocation to the matching popup handler.
/// A no-op for unrecognized actions.
fn dispatch_trigger(app: &tauri::AppHandle, args: &[String]) {
    match parse_trigger_action(args).as_deref() {
        Some("copy") => crate::runtime::hotkeys::trigger_copy_popup(app),
        Some("paste") => crate::runtime::hotkeys::trigger_paste_popup(app),
        _ => {}
    }
}

/// `tauri.conf.json`, for the app and for the tests that need an app handle.
pub(crate) fn context() -> tauri::Context {
    tauri::generate_context!()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // First, so every line below has somewhere to go. The file is attached in
    // `setup`, once the app data directory is known.
    crate::logging::init();
    // Before any network client exists; see the function.
    crate::sync::tls::install_default_provider();
    let launch_args: Vec<String> = std::env::args().collect();
    let context = context();
    // The installer's own window, and its clean-up. Before anything that is for the
    // app itself: neither may touch the data or a running copy.
    #[cfg(windows)]
    if let Some(code) = crate::setup::run(&launch_args, context.config(), &context.package_info().version) {
        std::process::exit(code);
    }
    // Before the builder: a failure while tauri builds the windows would
    // otherwise close the app with nothing logged and nothing shown.
    crate::health::install_startup_report(&context.config().identifier);
    crate::folders::init(&context.config().identifier);
    // Every window is a WebView2 webview: without the runtime nothing below can
    // open, so offer to install it first. The installer runs the app with
    // `--ensure-webview2` to do only this, before anything below can touch a
    // running copy or the restart marker.
    #[cfg(windows)]
    {
        use crate::runtime::webview_runtime;
        let ready = webview_runtime::ensure();
        if launch_args.iter().any(|a| a == webview_runtime::ENSURE_FLAG) {
            std::process::exit(if ready { 0 } else { 1 });
        }
        if !ready {
            std::process::exit(1);
        }
    }
    // A deep link is handled like a trigger: it belongs to the running instance,
    // so this process must forward it rather than replace the app the user is
    // already looking at.
    let is_deep_link = launch_args.iter().any(|a| a.starts_with("orange://"));
    let is_trigger = parse_trigger_action(&launch_args).is_some() || is_deep_link;

    // A `--trigger` launch must reach the ALREADY-RUNNING instance (via the
    // single-instance plugin) and fire the popup there, so it must NOT kill the
    // primary.
    //
    // A plain relaunch must not kill it either: killing the running copy before
    // the single-instance plugin can hand off is exactly what made every
    // relaunch cold-start behind a splash instead of surfacing the window the
    // user already had. So a normal launch now defers to the plugin (below),
    // which forwards to the running instance and raises it.
    //
    // Two launches genuinely need to REPLACE a running copy: a dev rebuild
    // (`tauri dev`), and the app restarting itself for an update or health
    // recovery. The self-restart leaves a marker so this launch can tell it
    // apart from a user relaunch; dev is gated on the debug build.
    if !is_trigger && (cfg!(debug_assertions) || consume_self_restart_marker()) {
        kill_previous_instance();
    }

    // Before anything opens a file in the data folder.
    // The copy that asked for a move can take a moment to close.
    let alone = || {
        (0..10).any(|i| {
            if i > 0 {
                std::thread::sleep(std::time::Duration::from_millis(300));
            }
            other_instances().is_empty()
        })
    };
    if !crate::folders::settle(alone) {
        return;
    }

    // Here rather than in `setup`: tauri builds the tauri.conf.json windows, and
    // WebView2 its profile with them, before `setup` runs. Logged from `setup`,
    // once the diag log has a directory. TEMPORARY - remove with
    // migrate_legacy_webview_storage.
    #[cfg(windows)]
    let webview_migration = dirs::data_local_dir().and_then(|local| {
        let old = local.join(LEGACY_APP_DATA_IDENTIFIER);
        let new = local.join(&context.config().identifier);
        let paths = format!("{} -> {}", old.display(), new.display());
        Some(match migrate_legacy_webview_storage(&old, &new)? {
            Ok(()) => ("migrate: carried webview storage across the identifier rename", paths),
            Err(e) => ("migrate: webview storage copy failed", format!("{paths}: {e}")),
        })
    });

    let history = create_shared_history();
    let suppress: SuppressFlag = Arc::new(AtomicBool::new(false));

    let app_state = AppState {
        db: std::sync::OnceLock::new(),
        history: Arc::clone(&history),
        suppress_next_capture: Arc::clone(&suppress),
        keep_history: Arc::new(AtomicBool::new(true)),
        close_to_tray: Arc::new(AtomicBool::new(false)),
        os_notifications: Arc::new(AtomicBool::new(true)),
        start_minimized: Arc::new(AtomicBool::new(false)),
        notification_enabled: Arc::new(AtomicBool::new(true)),
        notif_copy: Arc::new(AtomicBool::new(true)),
        notif_paste: Arc::new(AtomicBool::new(true)),
        autosave: Arc::new(AtomicBool::new(true)),
        move_repeats: Arc::new(AtomicBool::new(true)),
        show_splash: Arc::new(AtomicBool::new(true)),
        splash_updating: Arc::new(AtomicBool::new(false)),
        active_clipboard_ids: Arc::new(parking_lot::Mutex::new(Vec::new())),
        notes: Arc::new(parking_lot::Mutex::new(crate::notes::NoteStore::new())),
        notifications: Arc::new(parking_lot::Mutex::new(
            crate::notifications::NotificationStore::new(),
        )),
        reminders: Arc::new(parking_lot::Mutex::new(crate::reminders::ReminderStore::new())),
        link_reminders: Arc::new(AtomicBool::new(true)),
        link_popup: Arc::new(parking_lot::Mutex::new(crate::reminders::LinkPopup::default())),
        sync_client: parking_lot::Mutex::new(None),
        ui_view: Arc::new(parking_lot::Mutex::new(
            crate::state::app_state::UiView::default(),
        )),
    };

    tauri::Builder::default()
        // MUST be the first plugin registered. Runs the closure in the primary
        // instance whenever a second instance launches: a `--trigger` relaunch
        // fires the popup here; any other relaunch just surfaces the main window.
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            if parse_trigger_action(&argv).is_some() {
                dispatch_trigger(app, &argv);
                return;
            }
            // An invite link opened while the app is already running arrives
            // here as an argument to the second launch, not through the
            // deep-link plugin's own callback.
            if let Some(url) = argv.iter().find(|a| a.starts_with("orange://")) {
                dispatch_deep_link(app, url);
            }
            // Opened again while a quit waits for sync: the user wants the app,
            // so the quit is called off and the drain puts the window back.
            if QUIT_DRAINING.load(Ordering::SeqCst) {
                QUIT_CANCELLED.store(true, Ordering::SeqCst);
                return;
            }
            // Surface the already-running window the same way the tray does -
            // show, unminimize, and force to the foreground past the Windows
            // background-process focus block.
            crate::runtime::tray::show_main_window(app);
        }))
        .manage(app_state)
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_deep_link::init())
        .register_asynchronous_uri_scheme_protocol(
            crate::clipboard::thumbs::SCHEME,
            |ctx, request, responder| {
                let app = ctx.app_handle().clone();
                let id = request.uri().path().trim_start_matches('/').to_string();
                tauri::async_runtime::spawn(async move {
                    responder.respond(crate::clipboard::thumbs::respond(app, id).await);
                });
            },
        )
        .invoke_handler(tauri::generate_handler![
            crate::health::health_degraded_reason,
            crate::health::health_trouble,
            crate::health::health_restart_app,
            crate::clipboard::commands::get_history,
            crate::clipboard::commands::delete_entry,
            crate::clipboard::commands::clear_history,
            crate::clipboard::commands::pin_entry,
            crate::clipboard::commands::unpin_entry,
            crate::clipboard::commands::copy_entry,
            crate::clipboard::commands::copy_entries,
            crate::clipboard::commands::paste_entry,
            crate::clipboard::commands::get_image_file_preview,
            crate::clipboard::thumbs::image_sizes,
            crate::clipboard::commands::open_external_url,
            crate::clipboard::commands::check_missing_files,
            crate::clipboard::commands::stat_files,
            crate::clipboard::commands::get_setting,
            crate::clipboard::commands::set_setting,
            crate::clipboard::commands::set_entry_labels,
            crate::clipboard::commands::entry_set_secret,
            crate::clipboard::commands::entry_reveal,
            crate::clipboard::commands::secret_search,
            crate::clipboard::commands::entry_set_name,
            crate::clipboard::commands::secret_formats_get,
            crate::clipboard::commands::secret_formats_set,
            crate::clipboard::commands::purge_label_from_entries,
            crate::clipboard::commands::rename_label_in_entries,
            crate::clipboard::commands::bulk_delete_entries,
            crate::clipboard::commands::bulk_pin_entries,
            crate::clipboard::commands::bulk_add_label,
            crate::clipboard::commands::bulk_remove_label,
            crate::clipboard::commands::get_active_clipboard_ids,
            crate::runtime::hotkeys::hotkeys_get,
            crate::runtime::hotkeys::hotkeys_set_shortcut,
            crate::runtime::hotkeys::hotkeys_set_popup_enabled,
            crate::runtime::hotkeys::hotkeys_pause,
            crate::runtime::commands::close_copy_popup,
            crate::runtime::commands::present_copy_popup,
            crate::runtime::commands::close_paste_popup,
            crate::runtime::commands::resize_paste_popup,
            crate::runtime::commands::resize_copy_popup,
            crate::runtime::commands::open_data_folder,
            crate::runtime::commands::open_log_folder,
            crate::folders::folders_get,
            crate::folders::folders_choose_data,
            crate::folders::folders_move_data,
            crate::folders::folders_stop_move,
            crate::folders::folders_set_logs,
            crate::storage::commands::storage_set_encrypt_at_rest,
            crate::storage::commands::storage_encryption_active,
            crate::runtime::commands::log_from_webview,
            crate::runtime::commands::get_autostart,
            crate::runtime::commands::set_autostart,
            crate::updater::updater_check,
            crate::updater::updater_pending,
            crate::updater::updater_current_version,
            crate::updater::updater_download,
            crate::updater::updater_install,
            crate::updater::updater_skip_version,
            crate::runtime::commands::close_notification,
            crate::runtime::commands::close_splash,
            crate::runtime::commands::splash_set_updating,
            crate::runtime::commands::ui_screen_changed,
            crate::runtime::commands::ui_group_changed,
            crate::notes::commands::get_notes,
            crate::notes::commands::create_note,
            crate::notes::commands::update_note,
            crate::notes::commands::delete_note,
            crate::notes::commands::pin_note,
            crate::notes::commands::unpin_note,
            crate::notes::commands::set_note_labels,
            crate::notes::commands::purge_label_from_notes,
            crate::notes::commands::rename_label_in_notes,
            crate::notes::commands::save_note_image,
            crate::notes::commands::save_note_file,
            crate::notes::commands::open_note_attachment,
            crate::notes::commands::get_note_attachments_dirs,
            crate::notes::commands::export_note_text,
            crate::notifications::commands::notifications_list,
            crate::notifications::commands::notifications_refresh,
            crate::notifications::commands::notifications_image,
            crate::notifications::commands::notifications_mark_read,
            crate::notifications::commands::notifications_mark_all_read,
            crate::notifications::commands::notifications_dismiss,
            crate::notifications::commands::notifications_clear_read,
            crate::reminders::commands::reminders_list,
            crate::reminders::commands::reminder_create,
            crate::reminders::commands::reminder_update,
            crate::reminders::commands::reminder_finish,
            crate::reminders::commands::reminder_delete,
            crate::reminders::commands::reminder_open,
            crate::reminders::commands::link_popup_content,
            crate::reminders::commands::present_link_popup,
            crate::reminders::commands::close_link_popup,
            // Cloud sync commands
            crate::sync::commands::sync_login,
            crate::sync::commands::sync_signup,
            crate::sync::commands::sync_oauth_begin,
            crate::sync::commands::sync_oauth_complete,
            crate::sync::commands::sync_oauth_cancel,
            crate::sync::commands::sync_oauth_pending,
            crate::sync::commands::sync_reset_password,
            crate::sync::commands::sync_complete_password_reset,
            crate::sync::commands::sync_cancel_password_reset,
            crate::sync::commands::sync_change_password,
            crate::sync::commands::sync_create_recovery_code,
            crate::sync::commands::sync_has_recovery_code,
            crate::sync::commands::sync_restore_session,
            crate::sync::commands::sync_logout,
            crate::sync::commands::sync_get_user,
            crate::sync::commands::sync_get_status,
            crate::sync::commands::sync_clear_skipped,
            crate::sync::commands::sync_retry_skipped,
            crate::sync::commands::sync_preview_unsynced,
            crate::sync::commands::sync_push_unsynced,
            crate::sync::commands::sync_push_entries,
            crate::sync::commands::sync_unpush_entries,
            crate::sync::commands::sync_unpush_all,
            crate::sync::commands::sync_server_entry_count,
            crate::sync::commands::sync_server_breakdown,
            crate::sync::commands::sync_bulk_progress,
            crate::sync::commands::sync_get_entry_shares,
            crate::sync::commands::sync_get_share_times,
            crate::sync::commands::sync_get_remote_entries,
            crate::sync::commands::sync_get_entry_owners,
            crate::sync::commands::sync_get_entry_arrivals,
            crate::sync::commands::clock_offset_ms,
            crate::sync::commands::sync_get_deleted_markers,
            crate::sync::commands::group_clear_removed,
            crate::sync::commands::sync_get_entry_states,
            crate::sync::commands::sync_get_refusal_reasons,
            crate::sync::commands::sync_now,
            crate::sync::commands::sync_reconnect,
            crate::sync::commands::sync_restore_from_cloud,
            crate::sync::commands::sync_catch_up,
            crate::sync::commands::sync_set_enabled,
            crate::sync::commands::sync_get_connection,
            crate::sync::developer::dev_get_config,
            crate::sync::developer::dev_discover,
            crate::sync::developer::dev_test_backend,
            crate::sync::developer::dev_set_backend,
            crate::sync::developer::dev_reset_backend,
            crate::sync::developer::dev_set_update_override,
            crate::sync::developer::dev_connection_status,
            crate::sync::developer::dev_ping_server,
            crate::sync::commands::sync_schedule_settings,
            crate::sync::commands::sync_settings,
            crate::sync::commands::sync_settings_refused,
            crate::sync::commands::groups_list,
            crate::sync::commands::groups_cached,
            crate::sync::commands::group_create,
            crate::sync::commands::group_join,
            crate::sync::commands::group_join_requests,
            crate::sync::commands::group_my_join_requests,
            crate::sync::commands::group_approve_join,
            crate::sync::commands::group_decline_join,
            crate::sync::commands::group_set_members_can_approve,
            crate::sync::commands::group_invite_link,
            crate::sync::commands::group_leave,
            crate::sync::commands::group_delete,
            crate::sync::commands::group_remove_member,
            crate::sync::commands::person_security,
            crate::sync::commands::person_security_confirm,
            crate::sync::commands::group_remove_entry,
            crate::sync::commands::group_set_entry_shares,
            crate::sync::commands::group_set_autocopy,
            crate::sync::commands::group_set_share_history,
            crate::sync::commands::group_set_appearance,
            crate::sync::commands::group_comment_add,
            crate::sync::commands::group_comments_list,
            crate::sync::commands::group_comment_counts,
            crate::sync::commands::group_comment_delete,
            crate::sync::commands::group_set_send_filter,
            crate::sync::commands::group_get_send_filters,
            crate::sync::commands::sync_set_mode,
            crate::sync::commands::sync_get_mode,
            crate::sync::commands::sync_get_quota,
            crate::sync::commands::sync_list_devices,
            crate::sync::commands::sync_revoke_device,
            crate::sync::commands::sync_list_invites,
            crate::sync::commands::sync_send_invite,
            crate::sync::commands::sync_accept_invite,
            crate::sync::commands::sync_decline_invite,
            crate::sync::commands::sync_revoke_invite,
        ])
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            match event {
                tauri::WindowEvent::CloseRequested { api, .. } => {
                    let close_to_tray = window
                        .app_handle()
                        .state::<AppState>()
                        .close_to_tray
                        .load(Ordering::Relaxed);
                    if close_to_tray {
                        api.prevent_close();
                        let _ = window.hide();
                        crate::runtime::webview_memory::set_low(window.app_handle(), true);
                    }
                }
                tauri::WindowEvent::Focused(true) => {
                    crate::runtime::webview_memory::set_low(window.app_handle(), false);
                }
                tauri::WindowEvent::Destroyed => {
                    window.app_handle().exit(0);
                }
                _ => {}
            }
        })
        .setup(move |app| {
            // The notification centre mutes its sounds for a while after this.
            crate::notifications::mark_started();
            // Before anything reads app_data_dir: carry an existing install's
            // data across the identifier rename (see migrate_legacy_app_data),
            // so the diag dir and every store below resolve to the migrated
            // folder rather than a fresh empty one. TEMPORARY - remove this line
            // with migrate_legacy_app_data once the rename has propagated.
            let app_data_migration = migrate_legacy_app_data(app.handle());
            // Installed before any other setup work, so a panic inside it lands
            // in the log too.
            crate::folders::attach_log();
            log::info!(
                target: "app",
                "started v{} ({})",
                env!("CARGO_PKG_VERSION"),
                if cfg!(debug_assertions) { "debug" } else { "release" }
            );
            crate::health::install_panic_hook(app.handle().clone());
            // Both migrations ran before the log had a directory. TEMPORARY -
            // remove with them.
            if let Some((headline, detail)) = app_data_migration {
                crate::health::note(headline, &detail);
            }
            #[cfg(windows)]
            if let Some((headline, detail)) = webview_migration {
                crate::health::note(headline, &detail);
            }
            #[cfg(target_os = "macos")]
            {
                // A tray app, as on Windows: no Dock icon and no Cmd+Tab entry.
                // The window is reached from the menu bar icon. Must be set
                // before the event loop runs.
                app.set_activation_policy(tauri::ActivationPolicy::Accessory);
                // The system's Accessibility prompt, once, at first launch
                // rather than in the middle of the first paste. Nothing waits
                // on the answer: until it is granted the app captures and
                // shows popups as usual and only the synthetic Cmd+C / Cmd+V
                // is skipped.
                crate::runtime::platform::macos::request_input_permission();
                // NSScreen is main-thread-only; fill the table the off-thread
                // callers read. See platform/macos.rs.
                crate::runtime::platform::macos::prime_screens();
            }
            #[cfg(target_os = "linux")]
            {
                // The cursor and monitor queries go through tao, which needs
                // the app handle. See platform/linux.rs.
                crate::runtime::platform::linux::init(app.handle());
            }
            setup_runtime(app, &history, &suppress)?;
            crate::clipboard::thumbs::warm(app.handle().clone());
            {
                use tauri_plugin_deep_link::DeepLinkExt;
                // Installed builds get the scheme from the installer; a dev or
                // portable run has to claim it at startup or the link has no
                // handler at all.
                let _ = app.deep_link().register_all();
                let handle = app.handle().clone();
                app.deep_link().on_open_url(move |event| {
                    for url in event.urls() {
                        dispatch_deep_link(&handle, url.as_str());
                    }
                });
            }
            // The startup splash is a compact toast docked at the bottom-right
            // corner, by the tray. It is created hidden (tauri.conf.json) so it
            // can be positioned before it appears - otherwise it would flash at
            // the default location first. Reuses the same corner math and margin
            // as the app's notification toast.
            //
            // The window is 320x122 (tauri.conf.json) and keeps about 25px clear around
            // the card for its shadow (splash.css). 19 of those may run past the margin,
            // so that the card itself lies 17px from the right and 19px from the bottom.
            let state = app.state::<AppState>();
            let show  = state.show_splash.load(Ordering::Relaxed);
            let ah = app.handle().clone();
            if show {
                if let Some(w) = ah.get_webview_window("splash") {
                    let (px, py) = crate::runtime::platform::notification_position(320 - 19, 122 - 19);
                    let _ = w.set_position(crate::runtime::platform::position_at(px, py));
                    let _ = w.show();
                    // Non-interactive: never blocks a click in the corner it
                    // covers. Must run after show() (see notifications.rs).
                    let _ = w.set_ignore_cursor_events(true);
                }
                // Hard-cap fallback close. The splash normally closes itself via
                // the `close_splash` command once its sequence finishes - it owns
                // the timing because it holds longer when it has an update to
                // announce. This timer only fires if that never arrives (a stalled
                // webview), so it sits well above every JS-driven close time in
                // SplashScreen.tsx. Routed through Rust because a JS close() on
                // this conf.json window can leave a click-blocking handle behind.
                //
                // While the splash is auto-installing an update, hold off: a
                // download can take far longer than any normal splash, and the
                // install restarts the process anyway. If it fails, the splash
                // clears the flag and closes itself.
                let updating = Arc::clone(&state.splash_updating);
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(11_000));
                    while updating.load(Ordering::Relaxed) {
                        std::thread::sleep(std::time::Duration::from_millis(2_000));
                    }
                    if let Some(w) = ah.get_webview_window("splash") {
                        let _ = w.close();
                    }
                });
            } else if let Some(w) = ah.get_webview_window("splash") {
                // Splash disabled in settings: it was never shown, just discard it.
                let _ = w.close();
            }
            crate::health::startup_done();
            Ok(())
        })
        .build(context)
        .expect("error while running tauri application")
        .run(|app, event| match event {
            // Two things are worth delaying a quit for: a refresh-token rotation
            // caught mid-flight (it costs the user their session), and sync work
            // already running (it costs them the upload or download). Everything
            // else about this arm leaves the ordinary quit untouched: with
            // neither running, the handler returns before allocating a thread or
            // preventing anything.
            tauri::RunEvent::ExitRequested { api, code, .. } => {
                // Two flags, because there are two independent ways to arrive
                // here - the last window being destroyed, and an explicit
                // `exit` - and the drain re-issues the exit itself. One flag
                // stops the drain starting twice; the other stops us blocking
                // the very exit we asked for. Collapsing them into one gives
                // either a skipped drain or an app that cannot be quit.
                static DRAIN_STARTED: AtomicBool = AtomicBool::new(false);
                static EXIT_REISSUED: AtomicBool = AtomicBool::new(false);
                if EXIT_REISSUED.load(Ordering::SeqCst) {
                    return;
                }
                // A restart: the runtime ignores `prevent_exit` for it, and the
                // command that asked has drained already.
                if code == Some(tauri::RESTART_EXIT_CODE) {
                    RESTARTING.store(true, Ordering::SeqCst);
                    return;
                }
                // Nothing new starts from here, waited for or not.
                let sync = app.state::<AppState>().sync_client.lock().clone();
                if let Some(sync) = &sync {
                    sync.begin_quit();
                }
                let syncing = sync.as_ref().is_some_and(|s| s.work_running());
                if !syncing && !crate::sync::client::rotation_in_flight() {
                    return;
                }
                api.prevent_exit();
                if DRAIN_STARTED.swap(true, Ordering::SeqCst) {
                    return;
                }
                // Off the main thread: the event loop has to keep running for
                // the toast to show and the re-issued exit to be delivered.
                let handle = app.clone();
                std::thread::spawn(move || {
                    let left = drain_sync_work(&handle, false);
                    if QUIT_CANCELLED.swap(false, Ordering::SeqCst) {
                        DRAIN_STARTED.store(false, Ordering::SeqCst);
                        resume_after_failed_restart(&handle);
                        return;
                    }
                    drain_token_rotation(left.min(EXIT_DRAIN_MS));
                    EXIT_REISSUED.store(true, Ordering::SeqCst);
                    handle.exit(0);
                });
            }
            // The last thing the process does with user data. `app.exit(0)` on
            // window destroy lands here too, and so does a restart the two
            // restart commands asked for off the main thread; that one keeps
            // everything, since it may be an update that hands the app back.
            tauri::RunEvent::Exit => {
                if !RESTARTING.load(Ordering::SeqCst) {
                    prune_unkept_on_exit(app);
                }
                log::info!(target: "app", "exit{}", if RESTARTING.load(Ordering::SeqCst) { " (restart)" } else { "" });
                log::logger().flush();
            }
            _ => {}
        });
}

#[cfg(test)]
mod tests {
    use super::{parse_deep_link, DeepLink};

    #[test]
    fn reset_links_are_told_apart_from_invites() {
        assert_eq!(
            parse_deep_link("orange://reset?code=abc123"),
            Some(DeepLink::Reset("abc123".into()))
        );
        assert_eq!(
            parse_deep_link("orange://join?code=KX7Q2M4X"),
            Some(DeepLink::Join("KX7Q2M4X".into()))
        );
    }

    /// Links already in the wild predate the host carrying meaning, so anything
    /// with a code that is not a reset must still join.
    #[test]
    fn an_unknown_host_with_a_code_still_joins() {
        assert_eq!(
            parse_deep_link("orange://anything?code=KX7Q2M4X"),
            Some(DeepLink::Join("KX7Q2M4X".into()))
        );
        assert_eq!(
            parse_deep_link("orange://?code=KX7Q2M4X"),
            Some(DeepLink::Join("KX7Q2M4X".into()))
        );
    }

    #[test]
    fn a_bare_link_carries_no_action() {
        // Still raises the window - that happens before this parse.
        assert_eq!(parse_deep_link("orange://"), None);
        assert_eq!(parse_deep_link("orange://reset"), None);
        assert_eq!(parse_deep_link("orange://join?code="), None);
        assert_eq!(parse_deep_link("https://example.com/?code=x"), None);
    }

    #[test]
    fn a_code_is_read_from_any_position_and_stops_at_the_separator() {
        assert_eq!(
            parse_deep_link("orange://reset?type=recovery&code=abc123"),
            Some(DeepLink::Reset("abc123".into()))
        );
    }

    /// TEMPORARY - goes with `migrate_legacy_webview_storage`.
    #[cfg(windows)]
    #[test]
    fn legacy_webview_storage_is_copied_once_and_never_over_a_store() {
        use super::migrate_legacy_webview_storage as migrate;
        let dir = std::env::temp_dir().join(format!("rovertools-webview-{}", uuid::Uuid::new_v4()));
        let (old, new) = (dir.join("old"), dir.join("new"));
        let store = std::path::Path::new("EBWebView/Default/Local Storage/leveldb");

        // No old profile: nothing to do.
        assert!(migrate(&old, &new).is_none());

        std::fs::create_dir_all(old.join(store)).unwrap();
        std::fs::write(old.join(store).join("000003.log"), b"sc-theme").unwrap();
        std::fs::write(old.join(store).join("LOCK"), b"").unwrap();
        std::fs::create_dir_all(old.join("EBWebView/Default/Cache")).unwrap();
        // What a launch killed mid-copy leaves behind.
        std::fs::create_dir_all(new.join("EBWebView/Default/Local Storage.migrating-1")).unwrap();
        assert!(matches!(migrate(&old, &new), Some(Ok(()))));
        assert_eq!(std::fs::read(new.join(store).join("000003.log")).unwrap(), b"sc-theme");
        assert!(!new.join(store).join("LOCK").exists());
        assert!(!new.join("EBWebView/Default/Cache").exists());
        let default = std::fs::read_dir(new.join("EBWebView/Default")).unwrap().count();
        assert_eq!(default, 1, "only Local Storage lands, no staging folder is left");

        // The new profile has a store now: never merged into or overwritten.
        std::fs::write(old.join(store).join("000003.log"), b"changed").unwrap();
        assert!(migrate(&old, &new).is_none());
        assert_eq!(std::fs::read(new.join(store).join("000003.log")).unwrap(), b"sc-theme");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TEMPORARY - goes with `migrate_legacy_webview_storage`.
    #[cfg(windows)]
    #[test]
    fn a_failed_webview_storage_copy_leaves_no_partial_store() {
        use super::migrate_legacy_webview_storage as migrate;
        use std::os::windows::fs::OpenOptionsExt;
        let dir = std::env::temp_dir().join(format!("rovertools-webview-{}", uuid::Uuid::new_v4()));
        let (old, new) = (dir.join("old"), dir.join("new"));
        let store = std::path::Path::new("EBWebView/Default/Local Storage/leveldb");
        std::fs::create_dir_all(old.join(store)).unwrap();
        std::fs::write(old.join(store).join("CURRENT"), b"MANIFEST-000001").unwrap();
        std::fs::write(old.join(store).join("MANIFEST-000001"), b"manifest").unwrap();

        // A file the old app's webview still holds fails the copy partway,
        // after CURRENT has already been copied.
        let held = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(old.join(store).join("MANIFEST-000001"))
            .unwrap();
        assert!(matches!(migrate(&old, &new), Some(Err(_))));
        let default = std::fs::read_dir(new.join("EBWebView/Default")).unwrap().count();
        assert_eq!(default, 0, "neither a store nor a staging folder is left");

        // Nothing left blocks a later copy. In the app that later copy happens
        // only if WebView2 made no store of its own in between, and it usually
        // makes one on the same launch.
        drop(held);
        assert!(matches!(migrate(&old, &new), Some(Ok(()))));
        assert_eq!(std::fs::read(new.join(store).join("MANIFEST-000001")).unwrap(), b"manifest");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
