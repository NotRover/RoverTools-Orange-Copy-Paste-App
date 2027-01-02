//! Tauri command handlers for clipboard history operations, plus internal
//! helpers for reading and writing clipboard content.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};

use base64::{engine::general_purpose::STANDARD as B64, Engine};

use arboard::Clipboard;
use parking_lot::Mutex;
use tauri::{Emitter, Manager, State};

use crate::clipboard::files::{
    content_to_files, files_to_content, read_files_from_clipboard, write_files_to_clipboard,
};
use crate::clipboard::history::{ClipboardEntry, MAX_TEXT_BYTES};
use crate::clipboard::thumbs;
use crate::runtime::platform::simulate_paste;
use crate::runtime::popup_windows::hide_popup;
use crate::state::AppState;
use crate::sync::types::EntryType;

#[cfg(not(windows))]
use crate::clipboard::image::data_url_to_rgba;
#[cfg(not(windows))]
use std::borrow::Cow;

const IMAGE_READ_RETRY_COUNT: usize = 5;
const IMAGE_READ_RETRY_DELAY_MS: u64 = 90;
const PASTE_DELAY_MS: u64 = 80;
const MAX_IMAGE_PREVIEW_BYTES: usize = 12 * 1024 * 1024;

/// Retries for `Clipboard::new()` — the clipboard can be locked by the
/// watcher thread or by external applications (e.g. Discord).
const CLIPBOARD_OPEN_RETRIES: usize = 6;
const CLIPBOARD_OPEN_RETRY_DELAY_MS: u64 = 50;

fn mime_from_image_ext(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_lowercase();
    match ext.as_str() {
        "jpg" | "jpeg" => Some("image/jpeg"),
        "png" => Some("image/png"),
        "gif" => Some("image/gif"),
        "bmp" => Some("image/bmp"),
        "webp" => Some("image/webp"),
        "svg" => Some("image/svg+xml"),
        "ico" => Some("image/x-icon"),
        "tif" | "tiff" => Some("image/tiff"),
        "avif" => Some("image/avif"),
        _ => None,
    }
}

fn find_entry_by_id(state: &State<'_, AppState>, id: &str) -> Option<ClipboardEntry> {
    state.history.lock().find(id).cloned()
}

fn schedule_paste() {
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_millis(PASTE_DELAY_MS));
        simulate_paste();
    });
}

#[tauri::command]
pub fn get_history(app: tauri::AppHandle, state: State<'_, AppState>) -> Vec<ClipboardEntry> {
    let entries = state.history.lock().all().to_vec();
    for entry in &entries {
        allow_entry_assets(&app, entry);
    }
    entries
}

/// Let the webview load the files a file entry points at.
///
/// The asset protocol's static scope covers only the app's own folders. A file
/// entry names files wherever the user copied them from, and the viewers show
/// those (a video, the full image) through the asset protocol - so each path is
/// allowed here, one at a time, by the side that captured it. The webview never
/// gets to pick a path itself.
pub(crate) fn allow_entry_assets(app: &tauri::AppHandle, entry: &ClipboardEntry) {
    if entry.kind != crate::clipboard::history::EntryKind::File {
        return;
    }
    let scope = app.asset_protocol_scope();
    for line in entry.content.lines() {
        let path = line.trim();
        if path.is_empty() {
            continue;
        }
        if let Err(e) = scope.allow_file(path) {
            log::warn!(target: "assets", "{path}: {e}");
        }
    }
}

#[tauri::command]
pub fn delete_entry(id: String, state: State<'_, AppState>, app: tauri::AppHandle) -> bool {
    // Read before the removal: an entry shared into a group leaves a
    // placeholder, and the placeholder sits where the entry sat.
    let entry_ts = state.history.lock().find(&id).map(|e| e.timestamp);
    let removed = state.history.lock().remove(&id);
    if removed {
        let _ = app.emit("clipboard:entry-deleted", &id);
        // Tombstone must propagate to sync even when offline (invariant #5)
        crate::sync::forward_deletes(&app, EntryType::Clipboard, vec![(id, entry_ts)]);
    }
    removed
}

#[tauri::command]
pub fn clear_history(state: State<'_, AppState>, app: tauri::AppHandle) -> bool {
    // clear() returns exactly the entries it dropped, so tombstones propagate
    // for those and no others (invariant #5): a saved entry is kept locally,
    // and a delete for it would wipe it from the cloud and other devices.
    let deleted = state.history.lock().clear();
    crate::sync::forward_deletes(
        &app,
        EntryType::Clipboard,
        deleted.into_iter().map(|(id, ts)| (id, Some(ts))).collect(),
    );
    true
}

fn app_data_file(app: &tauri::AppHandle, name: &str) -> Option<std::path::PathBuf> {
    Some(crate::folders::data_dir(app).ok()?.join(name))
}

fn get_settings_file_path(app: &tauri::AppHandle) -> Option<std::path::PathBuf> {
    app_data_file(app, "settings.json")
}

#[tauri::command]
pub fn pin_entry(id: String, state: State<'_, AppState>, app: tauri::AppHandle) -> bool {
    toggle_pin(&state, &app, &id, true)
}

#[tauri::command]
pub fn unpin_entry(id: String, state: State<'_, AppState>, app: tauri::AppHandle) -> bool {
    toggle_pin(&state, &app, &id, false)
}

const MAX_PINNED: usize = 10;

fn toggle_pin(state: &State<'_, AppState>, app: &tauri::AppHandle, id: &str, pin: bool) -> bool {
    let success = {
        let mut hist = state.history.lock();
        // Enforce pin limit — pinning is now paste-popup only.
        if pin && hist.pinned_entries().len() >= MAX_PINNED {
            return false;
        }
        if pin {
            hist.pin(id)
        } else {
            hist.unpin(id)
        }
    };
    if success {
        let _ = app.emit(
            "clipboard:entry-pinned",
            serde_json::json!({ "id": id, "pinned": pin }),
        );
        // Propagate pin metadata change to sync
        let entry = state.history.lock().find(id).cloned();
        let sync = state.sync_client.lock().clone();
        if let (Some(entry), Some(s)) = (entry, sync) {
            s.on_update_clipboard_entry(entry);
        }
    }
    success
}

#[tauri::command]
pub fn get_setting(key: String, app: tauri::AppHandle) -> Option<serde_json::Value> {
    let path = get_settings_file_path(&app)?;
    read_settings(&path)?.get(&key).cloned()
}

/// Load `settings.json`, recording a read that failed rather than letting it
/// pass for "no settings saved". `None` means genuinely nothing to read.
fn read_settings(path: &std::path::Path) -> Option<crate::settings_file::Map> {
    match crate::settings_file::read_map(path) {
        Ok(map) => Some(map),
        Err(crate::settings_file::ReadError::Absent) => None,
        Err(crate::settings_file::ReadError::Unreadable(e))
        | Err(crate::settings_file::ReadError::Malformed(e)) => {
            crate::health::note("settings.json could not be read", &e);
            None
        }
    }
}

/// Read a boolean setting straight from `settings.json`, for the places that
/// need a preference before a webview is up to answer (window placement at
/// popup-show time). Falls back to `default` when unset or unreadable.
pub(crate) fn read_bool_setting(app: &tauri::AppHandle, key: &str, default: bool) -> bool {
    get_settings_file_path(app)
        .and_then(|p| read_settings(&p))
        .and_then(|m| m.get(key).and_then(serde_json::Value::as_bool))
        .unwrap_or(default)
}

/// The in-memory copy of a boolean preference, for the keys that have one.
pub(crate) fn setting_flag<'a>(state: &'a AppState, key: &str) -> Option<&'a Arc<AtomicBool>> {
    match key {
        "keep_history" => Some(&state.keep_history),
        "close_to_tray" => Some(&state.close_to_tray),
        "os_notifications" => Some(&state.os_notifications),
        "start_minimized" => Some(&state.start_minimized),
        "notification" => Some(&state.notification_enabled),
        "notif_copy" => Some(&state.notif_copy),
        "notif_paste" => Some(&state.notif_paste),
        "autosave" => Some(&state.autosave),
        "move_repeats" => Some(&state.move_repeats),
        crate::reminders::OFFER_SETTING => Some(&state.link_reminders),
        _ => None,
    }
}

/// Write a user setting to `settings.json`.
#[tauri::command]
pub fn set_setting(
    key: String,
    value: serde_json::Value,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> bool {
    // The sync endpoints and the Supabase key are not preferences. Anything
    // that can run in the webview can call this command, and a rewritten
    // server URL would carry the next sign-in to whoever wrote it.
    if crate::sync::config::SyncConfig::is_endpoint_key(&key) {
        crate::health::note("settings write refused", &format!("{key} is not settable over IPC"));
        return false;
    }
    // Keep the in-memory cache in sync when boolean flags change.
    if let Some(flag) = setting_flag(&state, &key) {
        flag.store(value.as_bool().unwrap_or(false), Ordering::Relaxed);
    }
    let roams = crate::sync::commands::ROAMING_JSON_KEYS.contains(&key.as_str());
    let written = crate::sync::commands::update_settings(&app, |m| {
        m.insert(key, value);
    });
    if written && roams {
        let sync = state.sync_client.lock().clone();
        if let Some(s) = sync {
            s.schedule_settings_sync();
        }
    }

    written
}

// ── Bulk operations ─────────────────────────────────────────────────

/// Shared tail of the bulk update commands: propagate the updated entries to
/// sync.
fn finish_bulk_update(state: &State<'_, AppState>, ids: &[String]) {
    let sync = state.sync_client.lock().clone();
    if let Some(s) = sync {
        for id in ids {
            let entry = state.history.lock().find(id).cloned();
            if let Some(entry) = entry {
                s.on_update_clipboard_entry(entry);
            }
        }
    }
}

/// Shared body of the bulk label commands: apply `mutate` per entry, emit
/// `clipboard:entry-labels-changed` with the entry's resulting labels, then
/// persist and sync. Returns the number of entries changed.
fn bulk_modify_labels(
    ids: &[String],
    state: &State<'_, AppState>,
    app: &tauri::AppHandle,
    mutate: impl Fn(&mut crate::clipboard::history::ClipboardHistory, &str) -> bool,
) -> u32 {
    let mut hist = state.history.lock();
    let mut changed = 0u32;
    for id in ids {
        if mutate(&mut hist, id) {
            if let Some(e) = hist.find(id) {
                let _ = app.emit(
                    "clipboard:entry-labels-changed",
                    serde_json::json!({ "id": id, "labels": e.labels }),
                );
            }
            changed += 1;
        }
    }
    drop(hist);
    if changed > 0 {
        finish_bulk_update(state, ids);
    }
    changed
}

/// Delete multiple entries at once. Returns the number of entries actually removed.
#[tauri::command]
pub fn bulk_delete_entries(
    ids: Vec<String>,
    state: State<'_, AppState>,
    app: tauri::AppHandle,
) -> u32 {
    let mut hist = state.history.lock();
    let mut removed = 0u32;
    let mut deleted_ids: Vec<(String, Option<u64>)> = Vec::new();
    for id in &ids {
        // Timestamp first: it is gone from the store a line later, and a group
        // placeholder has to sort where the entry did.
        let entry_ts = hist.find(id).map(|e| e.timestamp);
        if hist.remove(id) {
            let _ = app.emit("clipboard:entry-deleted", id);
            deleted_ids.push((id.clone(), entry_ts));
            removed += 1;
        }
    }
    drop(hist);
    if removed > 0 {
        crate::sync::forward_deletes(&app, EntryType::Clipboard, deleted_ids);
    }
    removed
}

/// Pin or unpin multiple entries at once. Returns the number of entries changed.
/// Respects the MAX_PINNED limit — stops pinning once the limit is reached.
#[tauri::command]
pub fn bulk_pin_entries(
    ids: Vec<String>,
    pin: bool,
    state: State<'_, AppState>,
    app: tauri::AppHandle,
) -> u32 {
    let mut hist = state.history.lock();
    let mut changed = 0u32;

    for id in &ids {
        if pin {
            // Enforce pin limit
            if hist.pinned_entries().len() >= MAX_PINNED {
                break;
            }
            if hist.pin(id) {
                let _ = app.emit(
                    "clipboard:entry-pinned",
                    serde_json::json!({ "id": id, "pinned": true }),
                );
                changed += 1;
            }
        } else if hist.unpin(id) {
            let _ = app.emit(
                "clipboard:entry-pinned",
                serde_json::json!({ "id": id, "pinned": false }),
            );
            changed += 1;
        }
    }

    drop(hist);
    if changed > 0 {
        finish_bulk_update(&state, &ids);
    }
    changed
}

/// Add a single label to multiple entries (without replacing existing labels).
/// Returns the number of entries changed.
#[tauri::command]
pub fn bulk_add_label(
    ids: Vec<String>,
    label: String,
    state: State<'_, AppState>,
    app: tauri::AppHandle,
) -> u32 {
    bulk_modify_labels(&ids, &state, &app, |hist, id| hist.add_label(id, &label))
}

/// Remove a single label from multiple entries.
/// Returns the number of entries changed.
#[tauri::command]
pub fn bulk_remove_label(
    ids: Vec<String>,
    label: String,
    state: State<'_, AppState>,
    app: tauri::AppHandle,
) -> u32 {
    bulk_modify_labels(&ids, &state, &app, |hist, id| hist.remove_label(id, &label))
}

/// Set the labels for a clipboard entry.
#[tauri::command]
pub fn set_entry_labels(
    id: String,
    labels: Vec<String>,
    state: State<'_, AppState>,
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
) -> bool {
    change_labels(id, labels, window.label() == "copy-popup", state, app)
}

/// `capturing` when the copy popup asks, for the entry it opened for.
fn change_labels(
    id: String,
    labels: Vec<String>,
    capturing: bool,
    state: State<'_, AppState>,
    app: tauri::AppHandle,
) -> bool {
    let was_secret = state.history.lock().find(&id).is_some_and(|e| e.is_secret());
    let success = state.history.lock().set_labels(&id, labels.clone());
    if success {
        let _ = app.emit(
            "clipboard:entry-labels-changed",
            serde_json::json!({ "id": id, "labels": labels }),
        );
        let entry = state.history.lock().find(&id).cloned();
        // Becoming a secret, or no longer one, changes what the windows may
        // hold of it, so they get the whole entry again.
        if let Some(e) = entry.as_ref().filter(|e| e.is_secret() != was_secret) {
            let _ = app.emit("clipboard:entry-updated", e);
        }
        let sync = state.sync_client.lock().clone();
        match (entry, sync) {
            (Some(entry), Some(s)) if capturing => s.on_capture_labels(entry),
            (Some(entry), Some(s)) => s.on_update_clipboard_entry(entry),
            _ => {}
        }
    }
    success
}

/// Mark an entry as a secret, or not. Text and HTML only: a secret has to
/// have text to hide. Returns the entry as the windows may see it.
#[tauri::command]
pub fn entry_set_secret(
    id: String,
    secret: bool,
    state: State<'_, AppState>,
    app: tauri::AppHandle,
) -> Result<ClipboardEntry, String> {
    use crate::clipboard::history::EntryKind;
    use crate::clipboard::secret::SECRET_LABEL;
    let Some(entry) = find_entry_by_id(&state, &id) else {
        return Err("That item is no longer in your history.".into());
    };
    if secret && !matches!(entry.kind, EntryKind::Text | EntryKind::Html) {
        return Err("Only text can be marked as a secret.".into());
    }
    let mut labels: Vec<String> = entry.labels.into_iter().filter(|g| g != SECRET_LABEL).collect();
    if secret {
        labels.push(SECRET_LABEL.to_string());
    }
    if !change_labels(id.clone(), labels, false, state.clone(), app) {
        return Err("That item is no longer in your history.".into());
    }
    find_entry_by_id(&state, &id).ok_or_else(|| "That item is no longer in your history.".into())
}

/// Longest name an entry may have, in characters.
const MAX_NAME_CHARS: usize = 80;

/// Name an entry, or clear its name with an empty one. A secret shows its
/// name as its title, in place of the text it hides. The name rides in the
/// entry's encrypted metadata, so it syncs with the entry. Returns the entry
/// as the windows may see it.
#[tauri::command]
pub fn entry_set_name(
    id: String,
    name: String,
    state: State<'_, AppState>,
    app: tauri::AppHandle,
) -> Result<ClipboardEntry, String> {
    let name = name.trim();
    if name.chars().count() > MAX_NAME_CHARS {
        return Err(format!("Use a name of {MAX_NAME_CHARS} characters or fewer."));
    }
    if name.chars().any(char::is_control) {
        return Err("A name can't contain line breaks or tabs.".into());
    }
    let value = (!name.is_empty()).then(|| name.to_string());
    let found = state.history.lock().set_name(&id, value);
    let entry = found
        .then(|| find_entry_by_id(&state, &id))
        .flatten()
        .ok_or("That item is no longer in your history.")?;
    let _ = app.emit("clipboard:entry-updated", &entry);
    let sync = state.sync_client.lock().clone();
    if let Some(s) = sync {
        s.on_update_clipboard_entry(entry.clone());
    }
    Ok(entry)
}

/// A secret's text, for the one window that asked to show it. The only path
/// by which a secret's text reaches a webview.
///
/// Off the main thread: a sync command runs there, and waiting on the history
/// lock while a capture or a sync merge holds it left Show feeling dead.
#[tauri::command]
pub async fn entry_reveal(id: String, state: State<'_, AppState>) -> Result<String, String> {
    let history = Arc::clone(&state.history);
    let entry = tauri::async_runtime::spawn_blocking(move || history.lock().find(&id).cloned())
        .await
        .map_err(|e| format!("reveal task: {e}"))?
        .ok_or("That item is no longer in your history.")?;
    Ok(crate::clipboard::secret::secret_text(&entry))
}

/// The ids of secrets whose hidden text contains `query`, ignoring case. The
/// text itself never crosses IPC: search learns which secrets match, and the
/// card says the match is hidden rather than showing it.
#[tauri::command]
pub async fn secret_search(query: String, state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let history = Arc::clone(&state.history);
    tauri::async_runtime::spawn_blocking(move || {
        history
            .lock()
            .all()
            .iter()
            .filter(|e| e.is_secret() && crate::clipboard::secret::text_matches(e, &query))
            .map(|e| e.id.clone())
            .collect()
    })
    .await
    .map_err(|e| format!("search task: {e}"))
}

/// One built-in token format as the Settings list shows it.
#[derive(serde::Serialize)]
pub struct BuiltinFormatView {
    prefix: &'static str,
    name: &'static str,
    enabled: bool,
}

/// The token formats a secret is labelled by: every built-in with whether it
/// is on, and the user's own.
#[derive(serde::Serialize)]
pub struct SecretFormatsView {
    off: bool,
    builtin: Vec<BuiltinFormatView>,
    custom: Vec<crate::clipboard::secret::CustomFormat>,
}

fn secret_formats_view(s: &crate::clipboard::secret::FormatSettings) -> SecretFormatsView {
    SecretFormatsView {
        off: s.off,
        builtin: crate::clipboard::secret::BUILTIN_FORMATS
            .iter()
            .map(|(prefix, name)| BuiltinFormatView {
                prefix,
                name,
                enabled: !s.disabled.iter().any(|d| d == prefix),
            })
            .collect(),
        custom: s.custom.clone(),
    }
}

#[tauri::command]
pub fn secret_formats_get(app: tauri::AppHandle) -> SecretFormatsView {
    let stored = get_settings_file_path(&app)
        .and_then(|p| read_settings(&p))
        .and_then(|m| m.get(crate::clipboard::secret::FORMATS_SETTING).cloned());
    secret_formats_view(&crate::clipboard::secret::FormatSettings::from_value(stored.as_ref()))
}

/// Replace the user's token formats and the built-ins switched off, and switch
/// detection itself on or off. Takes
/// effect at once, and the windows re-read their entries so every secret is
/// labelled by the new list. Roams with the account.
#[tauri::command]
pub fn secret_formats_set(
    custom: Vec<crate::clipboard::secret::CustomFormat>,
    disabled: Vec<String>,
    off: bool,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<SecretFormatsView, String> {
    let settings = crate::clipboard::secret::FormatSettings { off, custom, disabled }.validated()?;
    let value = serde_json::to_value(&settings).map_err(|e| e.to_string())?;
    if !crate::sync::commands::update_settings(&app, |m| {
        m.insert(crate::clipboard::secret::FORMATS_SETTING.to_string(), value);
    }) {
        return Err("Your changes could not be saved. Try again.".into());
    }
    crate::clipboard::secret::apply_formats(&settings);
    let _ = app.emit("clipboard:secret-formats-changed", ());
    let sync = state.sync_client.lock().clone();
    if let Some(s) = sync {
        s.schedule_settings_sync();
    }
    Ok(secret_formats_view(&settings))
}

/// Remove a label tag from every entry that has it.
#[tauri::command]
pub fn purge_label_from_entries(label: String, state: State<'_, AppState>) -> bool {
    state.history.lock().purge_label(&label);
    true
}

/// Rename a label across all entries that have it.
#[tauri::command]
pub fn rename_label_in_entries(
    old_name: String,
    new_name: String,
    state: State<'_, AppState>,
) -> bool {
    state.history.lock().rename_label(&old_name, &new_name);
    true
}

/// Write an entry to the clipboard on the app's own behalf (a manual copy, or
/// sync auto-copy from a group).  Sets the watcher suppress flag *before* the
/// write so the change is not re-captured as a duplicate (and reverts it on
/// failure so the next legit copy is not swallowed), then keeps the
/// active-clipboard-id consistent with a manual copy.  Safe from any thread.
pub(crate) fn copy_entry_suppressed(
    app: &tauri::AppHandle,
    entry: &crate::clipboard::history::ClipboardEntry,
) -> bool {
    let state: tauri::State<'_, AppState> = app.state();
    state.suppress_next_capture.store(true, Ordering::Relaxed);
    match write_entry_to_clipboard(entry) {
        Ok(()) => {
            set_active_clipboard_id(app, &entry.id);
            true
        }
        Err(e) => {
            log::warn!(target: "clipboard", "suppressed write failed: {e}");
            state.suppress_next_capture.store(false, Ordering::Relaxed);
            false
        }
    }
}

#[tauri::command]
pub fn copy_entry(id: String, state: State<'_, AppState>, app: tauri::AppHandle) -> bool {
    let Some(entry) = find_entry_by_id(&state, &id) else {
        return false;
    };
    let ok = copy_entry_suppressed(&app, &entry);
    if ok {
        crate::notifications::cue(&app, crate::notifications::Cue::Copy);
        crate::runtime::notifications::notify_if_enabled(&app, &entry);
    }
    ok
}

/// Copy several selected entries at once as a single clipboard payload.
///
/// The OS clipboard holds one item, so a bulk copy has to collapse to one thing:
/// an all-text selection is joined into a single block, and an all file/image
/// selection becomes one multi-file drop (CF_HDROP). A selection mixing the two
/// is refused - the UI disables the action for that case, and this is the safety
/// net. Entries are taken in history order, not the order they were ticked, so
/// the paste is stable; the single write is suppressed so the merged result is
/// not re-captured as a new history entry.
#[tauri::command]
pub fn copy_entries(ids: Vec<String>, state: State<'_, AppState>, app: tauri::AppHandle) -> bool {
    use crate::clipboard::history::EntryKind;

    if ids.is_empty() {
        return false;
    }
    let wanted: std::collections::HashSet<&str> = ids.iter().map(String::as_str).collect();

    // History order (newest first), independent of the order items were selected.
    let selected: Vec<ClipboardEntry> = {
        let hist = state.history.lock();
        hist.all()
            .iter()
            .filter(|e| wanted.contains(e.id.as_str()))
            .cloned()
            .collect()
    };
    if selected.is_empty() {
        return false;
    }

    let is_text = |k: &EntryKind| matches!(k, EntryKind::Text | EntryKind::Html);
    let all_text = selected.iter().all(|e| is_text(&e.kind));
    let all_files = selected.iter().all(|e| !is_text(&e.kind));
    if !all_text && !all_files {
        // Mixed text + files: the clipboard cannot carry both cleanly here.
        return false;
    }

    // One write for the whole batch, so suppress the watcher once and revert the
    // flag if the write fails, so the next real copy is not swallowed.
    state.suppress_next_capture.store(true, Ordering::Relaxed);
    let written = if all_text {
        let joined = selected
            .iter()
            .map(|e| match e.kind {
                EntryKind::Html => e.html_parts().1.to_string(),
                _ => e.content.clone(),
            })
            .collect::<Vec<_>>()
            .join("\n");
        if selected.iter().any(|e| e.is_secret()) {
            crate::clipboard::secret::write_private_text(&joined)
        } else {
            open_clipboard_with_retry().and_then(|mut cb| cb.set_text(joined).map_err(|e| e.to_string()))
        }
    } else {
        // Every file-backed path in the selection becomes one drop. A legacy
        // inline data-URL image carries no path and cannot join a multi-file
        // copy; images are file-backed on capture, so this is rare.
        let mut paths: Vec<String> = Vec::new();
        for e in &selected {
            match e.kind {
                EntryKind::File => paths.extend(content_to_files(&e.content)),
                EntryKind::Image if !e.content.starts_with("data:") => paths.push(e.content.clone()),
                _ => {}
            }
        }
        if paths.is_empty() {
            // e.g. a single legacy inline image - fall back to the normal write.
            write_entry_to_clipboard(&selected[0])
        } else {
            write_files_to_clipboard(&paths)
        }
    };

    match written {
        Ok(()) => {
            // Every entry of the batch is on the clipboard now.
            let ids: Vec<String> = selected.iter().map(|e| e.id.clone()).collect();
            set_active_clipboard_ids(&app, ids);
            crate::notifications::cue(&app, crate::notifications::Cue::Copy);
            true
        }
        Err(e) => {
            log::warn!(target: "clipboard", "bulk copy failed: {e}");
            state.suppress_next_capture.store(false, Ordering::Relaxed);
            false
        }
    }
}

#[tauri::command]
pub fn paste_entry(id: String, state: State<'_, AppState>, app: tauri::AppHandle) -> bool {
    // Hide the OS window immediately before any heavy image decoding blocks the thread.
    hide_popup(&app, "paste-popup");

    let Some(entry) = find_entry_by_id(&state, &id) else {
        return false;
    };

    let suppress_next_capture = state.suppress_next_capture.clone();
    let app_handle = app.clone();

    // Spawn a background thread so we don't block the Tauri event loop
    // during heavy image decoding/clipboard writing.
    std::thread::spawn(move || {
        // Set the suppress flag BEFORE the clipboard write so the watcher
        // ignores the clipboard change we are about to make.
        suppress_next_capture.store(true, Ordering::Relaxed);

        match write_entry_to_clipboard(&entry) {
            Ok(()) => {
                set_active_clipboard_id(&app_handle, &entry.id);
                crate::notifications::cue(&app_handle, crate::notifications::Cue::Paste);
                crate::runtime::notifications::notify_paste_if_enabled(&app_handle, &entry);
                schedule_paste();
            }
            Err(e) => {
                log::warn!(target: "paste_entry", "clipboard write failed: {e}");
                // Revert suppress so the next legit copy is not swallowed.
                suppress_next_capture.store(false, Ordering::Relaxed);
            }
        }
    });

    true
}

fn get_file_preview(
    path_str: &str,
    mime_fn: fn(&Path) -> Option<&'static str>,
    max_bytes: usize,
) -> Option<String> {
    let path = Path::new(path_str);
    let mime = mime_fn(path)?;
    // Measure before reading. Reading first and rejecting the length afterwards
    // meant asking for a preview of a 30 GB video pulled all 30 GB into memory
    // just to throw it away.
    let len = std::fs::metadata(path).ok()?.len();
    if len == 0 || len > max_bytes as u64 {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    if bytes.is_empty() || bytes.len() > max_bytes {
        return None;
    }
    // Every caller shows it small. The viewers load the file itself.
    if let Some((small, mime)) = thumbs::shrink(&bytes, thumbs::Fit::Whole) {
        return Some(format!("data:{mime};base64,{}", B64.encode(small)));
    }
    Some(format!("data:{mime};base64,{}", B64.encode(bytes)))
}

// ── Image preview cache ──────────────────────────────────────────────
//
// Encoding an image preview reads the whole file and base64-encodes it. This
// cache lets repeat requests — including from separate windows (grid, copy /
// paste popups), which don't share JS memory — skip that work. Bounded by total
// bytes to respect the app's file-backed / low-RAM image strategy, and keyed by
// (path, mtime, len) so an on-disk change transparently refreshes the entry.
const PREVIEW_CACHE_MAX_BYTES: usize = 32 * 1024 * 1024;

struct PreviewEntry {
    mtime: u64,
    len: u64,
    data_url: String,
}

#[derive(Default)]
struct PreviewCache {
    entries: HashMap<String, PreviewEntry>,
    /// Access order, front = least-recently used.
    order: Vec<String>,
    bytes: usize,
}

impl PreviewCache {
    fn detach(&mut self, path: &str) {
        if let Some(pos) = self.order.iter().position(|p| p == path) {
            self.order.remove(pos);
        }
    }

    fn get(&mut self, path: &str, mtime: u64, len: u64) -> Option<String> {
        match self.entries.get(path) {
            Some(e) if e.mtime == mtime && e.len == len => {
                let url = e.data_url.clone();
                self.detach(path);
                self.order.push(path.to_string());
                Some(url)
            }
            // Missing or stale (file changed): drop any stale copy.
            Some(_) => {
                self.remove(path);
                None
            }
            None => None,
        }
    }

    fn remove(&mut self, path: &str) {
        if let Some(e) = self.entries.remove(path) {
            self.bytes -= e.data_url.len();
            self.detach(path);
        }
    }

    fn insert(&mut self, path: String, mtime: u64, len: u64, data_url: String) {
        // A single item larger than the whole budget is served but not cached.
        if data_url.len() > PREVIEW_CACHE_MAX_BYTES {
            return;
        }
        self.remove(&path);
        self.bytes += data_url.len();
        self.entries
            .insert(path.clone(), PreviewEntry { mtime, len, data_url });
        self.order.push(path);
        while self.bytes > PREVIEW_CACHE_MAX_BYTES {
            let Some(lru) = self.order.first().cloned() else {
                break;
            };
            self.remove(&lru);
        }
    }
}

static PREVIEW_CACHE: LazyLock<Mutex<PreviewCache>> =
    LazyLock::new(|| Mutex::new(PreviewCache::default()));

/// Current (mtime-secs, len) stamp for cache validation, or None if missing.
fn file_stamp(path: &Path) -> Option<(u64, u64)> {
    let md = std::fs::metadata(path).ok()?;
    let mtime = md
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    Some((mtime, md.len()))
}

/// A small copy of an image file as a data URL. Async, because decoding a large
/// photo on the main thread would freeze every window.
#[tauri::command(async)]
pub fn get_image_file_preview(path: String) -> Option<String> {
    let stamp = file_stamp(Path::new(&path));
    if let Some((mtime, len)) = stamp {
        let cached = PREVIEW_CACHE.lock().get(&path, mtime, len);
        if let Some(hit) = cached {
            return Some(hit);
        }
    }
    let data_url = get_file_preview(&path, mime_from_image_ext, MAX_IMAGE_PREVIEW_BYTES)?;
    if let Some((mtime, len)) = stamp {
        PREVIEW_CACHE
            .lock()
            .insert(path, mtime, len, data_url.clone());
    }
    Some(data_url)
}

/// Given a list of file paths, return those that no longer exist on disk.
#[tauri::command]
pub fn check_missing_files(paths: Vec<String>) -> Vec<String> {
    paths
        .into_iter()
        .filter(|p| !Path::new(p).exists())
        .collect()
}

/// On-disk facts a multi-file entry shows next to each row: whether the path is
/// a directory, a file's byte size, a directory's top-level item count, and
/// whether it is gone. One call for the whole list, so a viewer does not fire an
/// invoke per row.
#[derive(serde::Serialize)]
pub struct FileStat {
    pub path: String,
    pub is_dir: bool,
    /// Byte size for a file; `None` for a directory or a missing path.
    pub size: Option<u64>,
    /// Top-level entry count for a directory; `None` for a file or if the
    /// directory could not be read.
    pub item_count: Option<u64>,
    pub missing: bool,
}

/// Stat a batch of paths. Never errors: an unreadable path comes back as
/// `missing`, which is what the row already renders for a vanished file.
#[tauri::command]
pub fn stat_files(paths: Vec<String>) -> Vec<FileStat> {
    paths
        .into_iter()
        .map(|p| match std::fs::symlink_metadata(Path::new(&p)) {
            Ok(md) if md.is_dir() => {
                let item_count = std::fs::read_dir(Path::new(&p))
                    .map(|rd| rd.count() as u64)
                    .ok();
                FileStat {
                    path: p,
                    is_dir: true,
                    size: None,
                    item_count,
                    missing: false,
                }
            }
            Ok(md) => FileStat {
                path: p,
                is_dir: false,
                size: Some(md.len()),
                item_count: None,
                missing: false,
            },
            Err(_) => FileStat {
                path: p,
                is_dir: false,
                size: None,
                item_count: None,
                missing: true,
            },
        })
        .collect()
}

/// Open an arboard clipboard handle, retrying a few times if the clipboard
/// is temporarily locked by another thread or application.
pub(crate) fn open_clipboard_with_retry() -> Result<Clipboard, String> {
    let mut last_err = String::new();
    for attempt in 0..CLIPBOARD_OPEN_RETRIES {
        match Clipboard::new() {
            Ok(cb) => return Ok(cb),
            Err(e) => {
                last_err = e.to_string();
                if attempt + 1 < CLIPBOARD_OPEN_RETRIES {
                    std::thread::sleep(std::time::Duration::from_millis(
                        CLIPBOARD_OPEN_RETRY_DELAY_MS,
                    ));
                }
            }
        }
    }
    Err(format!(
        "failed to open clipboard after {CLIPBOARD_OPEN_RETRIES} attempts: {last_err}"
    ))
}

/// One entry is now on the OS clipboard.
pub(crate) fn set_active_clipboard_id(app: &tauri::AppHandle, id: &str) {
    set_active_clipboard_ids(app, vec![id.to_owned()]);
}

/// Replace the set of entries on the OS clipboard and notify the frontend.
pub(crate) fn set_active_clipboard_ids(app: &tauri::AppHandle, ids: Vec<String>) {
    let state: tauri::State<'_, AppState> = app.state();
    *state.active_clipboard_ids.lock() = ids.clone();
    let _ = app.emit("clipboard:active-ids", ids);
}

#[tauri::command]
pub fn get_active_clipboard_ids(state: State<'_, AppState>) -> Vec<String> {
    state.active_clipboard_ids.lock().clone()
}

pub(crate) fn write_entry_to_clipboard(entry: &ClipboardEntry) -> Result<(), String> {
    use crate::clipboard::history::EntryKind;

    // A secret goes down as plain text marked private, so OS clipboard
    // history and other clipboard tools leave it out.
    if entry.is_secret() && matches!(entry.kind, EntryKind::Text | EntryKind::Html) {
        return crate::clipboard::secret::write_private_text(&crate::clipboard::secret::secret_text(entry));
    }

    match entry.kind {
        EntryKind::Text => {
            let mut cb = open_clipboard_with_retry()?;
            cb.set_text(entry.content.clone())
                .map_err(|e| e.to_string())?;
        }
        EntryKind::Html => {
            let (html, plain) = entry.html_parts();
            crate::clipboard::html::write_html_to_clipboard(html, plain)?;
        }
        EntryKind::Image => {
            #[cfg(windows)]
            {
                if entry.content.starts_with("data:") {
                    // In-memory data-URL (legacy or migration path).
                    crate::clipboard::image::write_image_to_clipboard(&entry.content)?;
                } else {
                    // File-backed image: write as CF_HDROP so the paste target
                    // receives the file directly — no image decode or pixel
                    // conversion, matching Explorer-copy performance.
                    write_files_to_clipboard(std::slice::from_ref(&entry.content))?;
                }
            }
            #[cfg(not(windows))]
            {
                if entry.content.starts_with("data:") {
                    let (w, h, bytes) =
                        data_url_to_rgba(&entry.content).map_err(|e| e.to_string())?;
                    let mut cb = open_clipboard_with_retry()?;
                    cb.set_image(arboard::ImageData {
                        width: w,
                        height: h,
                        bytes: Cow::Owned(bytes),
                    })
                    .map_err(|e| e.to_string())?;
                } else {
                    // File-backed image: hand over the file, as on Windows, so
                    // the paste target gets the original bytes and no decode
                    // runs here.
                    write_files_to_clipboard(std::slice::from_ref(&entry.content))?;
                }
            }
        }
        EntryKind::File => {
            let files = content_to_files(&entry.content);
            write_files_to_clipboard(&files)?;
        }
    }

    Ok(())
}

// Capture size guard

/// What one attempt to read the clipboard produced.
///
/// The three cases have to stay apart: content to keep, a payload deliberately
/// refused, and a read that did not work. An `Option` collapsed the last two,
/// and the watcher treats "did not work" as retry-on-the-next-poll - so a
/// refused payload would be re-measured every 220 ms for as long as it sat on
/// the clipboard.
pub(crate) enum Capture {
    /// Content worth keeping.
    Entry(ClipboardEntry),
    /// Readable, but past [`MAX_TEXT_BYTES`]. `what` names the shape for the
    /// message; `bytes` is the measured size.
    TooLarge { what: &'static str, bytes: usize },
    /// Nothing to take: an empty clipboard, a format this app does not handle,
    /// or a clipboard another app has locked. The caller should retry.
    Nothing,
}

/// What the OS will say about one clipboard format's size.
///
/// `Locked` has to stay distinct from `Absent`. Collapsing them into "no
/// opinion" is what let a refused payload get read anyway: the app that just
/// put a 500 MB selection on the clipboard is still holding it when the next
/// poll lands, the measurement cannot be taken, and falling through to the
/// ordinary read means waiting out the lock and then decoding the whole thing -
/// the exact allocation the measurement exists to prevent.
#[cfg(windows)]
enum FormatSize {
    /// Measured, in bytes.
    Bytes(usize),
    /// The format is not on the clipboard.
    Absent,
    /// Another app holds the clipboard. Nothing can be measured, and nothing
    /// should be read either - try again on the next poll.
    Locked,
}

/// Byte size of one clipboard format's payload, without copying it.
///
/// The point of the size guard is to never allocate what it is about to refuse,
/// so it measures the OS handle rather than a `String` already built from it.
#[cfg(windows)]
fn clipboard_format_bytes(fmt: u32) -> FormatSize {
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, GetClipboardData, OpenClipboard,
    };
    use windows_sys::Win32::System::Memory::GlobalSize;

    if fmt == 0 {
        return FormatSize::Absent;
    }
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return FormatSize::Locked;
        }
        let handle = GetClipboardData(fmt);
        let size = if handle.is_null() {
            FormatSize::Absent
        } else {
            FormatSize::Bytes(GlobalSize(handle) as usize)
        };
        CloseClipboard();
        size
    }
}

/// The verdict on `CF_UNICODETEXT` before anything is decoded.
#[cfg(windows)]
enum TextPreflight {
    /// Past the cap by the most generous reading. Refuse without reading.
    Oversized(usize),
    /// Small enough to read, or not text at all.
    WithinCap,
    /// The clipboard could not be opened. Do not read.
    Locked,
}

/// Measure `CF_UNICODETEXT` so a caller can refuse it before `arboard` copies
/// it in.
///
/// The handle holds UTF-16, and the UTF-8 `String` it decodes to is anywhere
/// between half its size (all ASCII) and one and a half times it. Only the
/// lower bound can be trusted here, so this refuses when even the all-ASCII
/// reading would be over and leaves anything nearer the line to the exact
/// post-read check. The most that still gets through is twice the cap, which is
/// the point: bounded.
#[cfg(windows)]
fn text_preflight() -> TextPreflight {
    const CF_UNICODETEXT: u32 = 13;
    match clipboard_format_bytes(CF_UNICODETEXT) {
        FormatSize::Locked => TextPreflight::Locked,
        FormatSize::Absent => TextPreflight::WithinCap,
        FormatSize::Bytes(utf16_bytes) => {
            let min_utf8 = utf16_bytes / 2;
            if min_utf8 > MAX_TEXT_BYTES {
                TextPreflight::Oversized(min_utf8)
            } else {
                TextPreflight::WithinCap
            }
        }
    }
}

/// Tell the user a copy was refused for its size.
///
/// One rolling row rather than one per copy: the same oversized selection often
/// lands several times in a row, and a stack of identical lines would bury
/// everything else in the centre.
pub(crate) fn notify_capture_too_large(app: &tauri::AppHandle, what: &str, bytes: usize) {
    log::warn!(target: "clipboard", "refused a {bytes} byte {what} copy (cap {MAX_TEXT_BYTES})");
    // The toast is the part the user cannot turn off: an item they copied is
    // missing, and the alternative to saying so is letting them find out by
    // looking for it. The row below carries the why.
    crate::runtime::notifications::notify_capture_skipped(app, bytes);
    let cap = crate::sync::format_bytes(MAX_TEXT_BYTES as u64);
    crate::notifications::raise_rolling_quiet(
        app,
        crate::notifications::Notification::new(
            "clipboard-too-large",
            crate::notifications::NotificationKind::Reminder,
            format!("Skipped a {} copy", crate::sync::format_bytes(bytes as u64)),
        )
        .with_body(format!(
            "Keeping it would have cost far more memory than the item is worth, so history skipped it: one item holds up to {cap} of {what}. Nothing was lost. Your system clipboard still holds the copy, so pasting it works as usual - it just will not be here later."
        )),
    );
}

/// Tell the user which history items were too large to keep.
///
/// Raised once at startup, after a history file written before the cap was
/// pruned. Says the size, because "an item was removed" with no number is the
/// kind of notice that reads as a bug.
pub(crate) fn notify_oversized_dropped(app: &tauri::AppHandle, sizes: &[usize]) {
    let total: u64 = sizes.iter().map(|s| *s as u64).sum();
    let title = if sizes.len() == 1 {
        format!("Removed a {} history item", crate::sync::format_bytes(total))
    } else {
        format!("Removed {} oversized history items", sizes.len())
    };
    let cap = crate::sync::format_bytes(MAX_TEXT_BYTES as u64);
    crate::notifications::raise_rolling(
        app,
        crate::notifications::Notification::new(
            "clipboard-oversized-dropped",
            crate::notifications::NotificationKind::Reminder,
            title,
        )
        .with_body(format!(
            "{} in all, past the {cap} one item can hold. Items that large kept the app slow every time it started.",
            crate::sync::format_bytes(total)
        )),
    );
}

/// Read whatever is on the clipboard into a would-be history entry.
///
/// Every capture path goes through here - the watcher, the copy shortcut, and
/// the CLI trigger - so the size guard only has to live in one place.
pub(crate) fn read_clipboard_capture() -> Capture {
    // Handle CF_HDROP (files copied in Explorer) first.
    // All file drops - including single image files - are stored as File entries
    // so that re-copying writes CF_HDROP back and the files can be pasted in
    // Explorer and other apps that expect file paths.  The frontend handles
    // showing the correct "Image" chip for single-image file entries.
    if crate::clipboard::files::any_file_format_available() {
        if let Some(paths) = read_files_from_clipboard() {
            // A path is small; a selection of a few hundred thousand is not.
            let content = files_to_content(&paths);
            if content.len() > MAX_TEXT_BYTES {
                return Capture::TooLarge {
                    what: "file paths",
                    bytes: content.len(),
                };
            }
            return Capture::Entry(ClipboardEntry::new_file(content));
        }
    }

    // CF_HTML - rich text with inline images (Word, Teams, etc.).
    // Only triggers when the HTML contains images mixed with text, or tables.
    // Pure image copies and plain styled text are intentionally skipped.
    #[cfg(windows)]
    if crate::clipboard::html::any_html_format_available() {
        // CF_HTML is UTF-8 on the handle, so its size needs no slack.
        match clipboard_format_bytes(crate::clipboard::html::html_format_id()) {
            FormatSize::Bytes(bytes) if bytes > MAX_TEXT_BYTES => {
                return Capture::TooLarge {
                    what: "rich text",
                    bytes,
                }
            }
            FormatSize::Locked => return Capture::Nothing,
            _ => {}
        }
        if let Some(html_fragment) = crate::clipboard::html::read_html_from_clipboard() {
            // Also grab the plain-text fallback for search/preview.  It is a
            // second rendering of the same content, so it gets the same guard.
            let plain = match text_preflight() {
                TextPreflight::WithinCap => Clipboard::new()
                    .ok()
                    .and_then(|mut cb| cb.get_text().ok())
                    .unwrap_or_default(),
                TextPreflight::Oversized(_) | TextPreflight::Locked => String::new(),
            };
            // Both halves live in one entry, so the cap is on their sum.
            let total = html_fragment.len() + plain.len();
            if total > MAX_TEXT_BYTES {
                return Capture::TooLarge {
                    what: "rich text",
                    bytes: total,
                };
            }
            return Capture::Entry(ClipboardEntry::new_html(html_fragment, plain));
        }
    }

    // The same rich-text capture off Windows, where arboard hands over the
    // HTML with no header and no way to measure it first: the post-read cap
    // is the only guard, as for plain text below.
    #[cfg(not(windows))]
    if let Some(html_fragment) = crate::clipboard::html::read_html_from_clipboard() {
        let plain = Clipboard::new()
            .ok()
            .and_then(|mut cb| cb.get_text().ok())
            .unwrap_or_default();
        let total = html_fragment.len() + plain.len();
        if total > MAX_TEXT_BYTES {
            return Capture::TooLarge {
                what: "rich text",
                bytes: total,
            };
        }
        return Capture::Entry(ClipboardEntry::new_html(html_fragment, plain));
    }

    // Plain text.  Measured off the OS handle first, so a payload this app will
    // not keep is never decoded into it.
    #[cfg(windows)]
    match text_preflight() {
        TextPreflight::Oversized(bytes) => {
            return Capture::TooLarge {
                what: "text",
                bytes,
            }
        }
        // Very often the app that just placed a huge selection is still
        // holding the clipboard. Reading through the lock would mean
        // `arboard` waiting it out and then decoding the payload in full,
        // which is the allocation this guard exists to avoid. Retry instead.
        TextPreflight::Locked => return Capture::Nothing,
        TextPreflight::WithinCap => {}
    }

    let Ok(mut cb) = Clipboard::new() else {
        return Capture::Nothing;
    };

    if let Ok(text) = cb.get_text() {
        // The authoritative check: the pre-flight above exists only on Windows,
        // and deliberately allows some slack.
        if text.len() > MAX_TEXT_BYTES {
            return Capture::TooLarge {
                what: "text",
                bytes: text.len(),
            };
        }
        if !text.trim().is_empty() {
            return Capture::Entry(ClipboardEntry::new_text(text));
        }
    }

    // Non-file images: screenshots, copies from browsers/apps, etc.
    #[cfg(windows)]
    if !crate::clipboard::image::any_image_format_available() {
        return Capture::Nothing;
    }
    for attempt in 0..IMAGE_READ_RETRY_COUNT {
        if let Some(data_url) = crate::clipboard::image::read_image_from_clipboard() {
            return Capture::Entry(ClipboardEntry::new_image(data_url));
        }
        if attempt + 1 < IMAGE_READ_RETRY_COUNT {
            std::thread::sleep(std::time::Duration::from_millis(IMAGE_READ_RETRY_DELAY_MS));
        }
    }

    Capture::Nothing
}

/// Open a link from an entry in the system browser.
///
/// The webview has no navigation of its own (see `webview-guards.ts`), so
/// this is the only way a link in shared content leaves the app. Only web and
/// mail links, and none aimed back at this machine: a link that reaches a
/// local port is a request forged from inside the app, not a page to read.
#[tauri::command]
pub fn open_external_url(url: String) -> Result<(), String> {
    let parsed = reqwest::Url::parse(url.trim()).map_err(|e| format!("not a link: {e}"))?;
    match parsed.scheme() {
        "http" | "https" => {
            let host = parsed.host_str().unwrap_or_default().to_ascii_lowercase();
            let local = host.is_empty()
                || host == "localhost"
                || host.ends_with(".localhost")
                || host == "127.0.0.1"
                || host == "[::1]"
                || host.starts_with("127.")
                || host == "0.0.0.0";
            if local {
                return Err("links to this machine do not open from the app".into());
            }
        }
        "mailto" => {}
        other => return Err(format!("links of type {other}: are not opened")),
    }
    open::that_detached(parsed.as_str()).map_err(|e| format!("could not open the link: {e}"))
}
