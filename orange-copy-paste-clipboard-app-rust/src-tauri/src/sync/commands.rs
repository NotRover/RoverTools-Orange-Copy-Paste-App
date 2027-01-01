//! Tauri command handlers for cloud sync.
//!
//! Commands that perform network I/O are declared `async` so they run on
//! Tauri's internal async runtime without blocking the UI thread.
//! Fire-and-forget operations (on_new_entry hooks) are sync — they just
//! spawn tasks on the sync module's dedicated background runtime.

use std::sync::Arc;

use tauri::{Emitter, Manager, State};

use crate::state::AppState;
use crate::sync::client::{CreateGroupRequest, JoinGroupRequest};
use crate::sync::config::SyncConfig;
use crate::sync::crypto;
use crate::sync::types::{
    EntryType, PersonSecurity, SendFilter, Group, GroupComment, GroupCommentCount, SyncDevice,
    SyncMode, SyncQuota, SyncStatusInfo, SyncUser,
};
use crate::sync::SyncClient;

// ── Helpers ──────────────────────────────────────────────────────────

fn sync_client(state: &State<'_, AppState>) -> Result<Arc<SyncClient>, String> {
    state
        .sync_client
        .lock()
        .clone()
        .ok_or_else(|| "sync not enabled".into())
}

/// Get the `SyncClient`, creating one if this is the first auth attempt (a
/// login can happen before sync was ever enabled in settings).
///
/// The lock is held across construction on purpose. Releasing it to build the
/// client leaves a window where two commands — startup session restore and a
/// sign-in click, say — each build one and the second replaces the first. That
/// discarded client is then dropped by whichever of its own worker threads holds
/// the last reference, which used to abort the process. `SyncClient::new` is
/// synchronous and only builds a runtime, so nothing can await while we hold it.
/// Startup has already read the config, so it passes the one it has; commands
/// load their own. Either way this is the only place a `SyncClient` is built,
/// which is what keeps the two periodic loops to one apiece - neither guards
/// against a second spawn, and the `Some` installed below is the guard.
pub(crate) fn get_or_create_client_with(
    state: &State<'_, AppState>,
    app: &tauri::AppHandle,
    config: SyncConfig,
) -> Result<Arc<SyncClient>, String> {
    let mut guard = state.sync_client.lock();
    if let Some(existing) = guard.clone() {
        return Ok(existing);
    }
    let client = Arc::new(SyncClient::new(app.clone(), config)?);
    // The loops need the Arc (they hold a Weak), so they start here rather
    // than inside `new`.
    client.spawn_background_pull_loop();
    client.spawn_reminder_loop();
    client.spawn_receipt_loop();
    *guard = Some(Arc::clone(&client));
    Ok(client)
}

fn get_or_create_client(
    state: &State<'_, AppState>,
    app: &tauri::AppHandle,
) -> Result<Arc<SyncClient>, String> {
    get_or_create_client_with(state, app, SyncConfig::load(app))
}

/// Resolve both the SyncClient and its authenticated HTTP client, or fail
/// with the same errors the individual lookups produced.
fn sync_http(
    state: &State<'_, AppState>,
) -> Result<(Arc<SyncClient>, Arc<crate::sync::client::SyncHttpClient>), String> {
    let sync = sync_client(state)?;
    let http = sync.http().ok_or("not authenticated")?;
    Ok((sync, http))
}

/// Read-modify-write `settings.json` under app_data. True only when the file
/// was written.
pub(crate) fn update_settings(
    app: &tauri::AppHandle,
    f: impl FnOnce(&mut serde_json::Map<String, serde_json::Value>),
) -> bool {
    let Ok(dir) = app.path().app_data_dir() else {
        return false;
    };
    let path = dir.join("settings.json");
    // Read-modify-write, so a read that failed must not become an empty map:
    // writing that back erases every preference in the file, sync_enabled
    // included, which is a sign-out the user never asked for and cannot undo.
    // Only a genuinely absent file starts from empty.
    let mut map = match crate::settings_file::read_map(&path) {
        Ok(map) => map,
        Err(crate::settings_file::ReadError::Absent) => crate::settings_file::Map::new(),
        Err(crate::settings_file::ReadError::Unreadable(e))
        | Err(crate::settings_file::ReadError::Malformed(e)) => {
            crate::health::note(
                "settings write skipped: settings.json could not be read",
                &format!("{e} - refusing to overwrite it with a blank file"),
            );
            return false;
        }
    };
    f(&mut map);
    // Read-modify-write of the whole settings file: a truncated write here
    // silently resets preferences, so replace it atomically.
    serde_json::to_string_pretty(&map)
        .is_ok_and(|json| crate::health::write_atomic(&path, json.as_bytes()).is_ok())
}

fn write_setting(app: &tauri::AppHandle, key: &str, value: serde_json::Value) {
    update_settings(app, |map| {
        map.insert(key.to_string(), value);
    });
}

// ── Auth commands ─────────────────────────────────────────────────────

#[tauri::command]
pub async fn sync_login(
    email: String,
    password: String,
    device_name: String,
    state: State<'_, AppState>,
    app: tauri::AppHandle,
) -> Result<SyncUser, String> {
    // Ensure a SyncClient exists (create one on first login even if sync was
    // not yet enabled in settings).
    let sync = get_or_create_client(&state, &app)?;

    // Supabase login → bootstrap → device registration, all inside the client.
    let user = sync.perform_login(email, password, device_name).await?;
    // Catch up on entries created elsewhere, in the background.
    Arc::clone(&sync).trigger_initial_sync();
    Ok(user)
}

#[tauri::command]
pub async fn sync_signup(
    email: String,
    password: String,
    device_name: String,
    state: State<'_, AppState>,
    app: tauri::AppHandle,
) -> Result<SyncUser, String> {
    let sync = get_or_create_client(&state, &app)?;

    // Supabase signup → (if confirmed) bootstrap → device registration.
    let user = sync.perform_signup(email, password, device_name).await?;
    Arc::clone(&sync).trigger_initial_sync();
    Ok(user)
}

/// Phase 1 of OAuth sign-in (e.g. Google): runs the browser handshake and
/// returns whether the user must create or enter their account password.
#[tauri::command]
pub async fn sync_oauth_begin(
    provider: String,
    device_name: String,
    state: State<'_, AppState>,
    app: tauri::AppHandle,
) -> Result<crate::sync::OAuthBegin, String> {
    let sync = get_or_create_client(&state, &app)?;
    sync.begin_oauth(provider, device_name).await
}

/// Phase 2 of OAuth sign-in: finalize the stashed session with the account
/// password (the E2E secret).
#[tauri::command]
pub async fn sync_oauth_complete(
    password: String,
    state: State<'_, AppState>,
) -> Result<SyncUser, String> {
    let sync = sync_client(&state)?;
    let user = sync.complete_oauth(password).await?;
    Arc::clone(&sync).trigger_initial_sync();
    Ok(user)
}

/// The OAuth attempt already waiting on a password, if the browser handshake
/// landed while the sign-in screen was not mounted.
#[tauri::command]
pub fn sync_oauth_pending(
    state: State<'_, AppState>,
) -> Result<Option<crate::sync::OAuthBegin>, String> {
    let sync = state.sync_client.lock().clone();
    Ok(sync.and_then(|s| s.pending_oauth()))
}

/// Discard a stashed OAuth session when the user backs out of the password step.
#[tauri::command]
pub fn sync_oauth_cancel(state: State<'_, AppState>) -> Result<(), String> {
    let sync = state.sync_client.lock().clone();
    if let Some(sync) = sync {
        sync.cancel_oauth();
    }
    Ok(())
}

/// Send a password-reset email via Supabase.
#[tauri::command]
pub async fn sync_reset_password(
    email: String,
    state: State<'_, AppState>,
    app: tauri::AppHandle,
) -> Result<(), String> {
    let sync = get_or_create_client(&state, &app)?;
    sync.reset_password(email).await
}

/// Finish a password reset started from the emailed link.
///
/// `startOver` is the deliberate escape hatch: it mints a fresh encryption key
/// when this machine cannot produce the old one, and everything synced under the
/// old key stops being readable. The UI only offers it after the plain attempt
/// has failed and said why.
#[tauri::command]
pub async fn sync_complete_password_reset(
    code: String,
    new_password: String,
    recovery_code: Option<String>,
    device_name: String,
    start_over: bool,
    state: State<'_, AppState>,
    app: tauri::AppHandle,
) -> Result<SyncUser, String> {
    let sync = get_or_create_client(&state, &app)?;
    let user = sync
        .complete_password_reset(code, new_password, recovery_code, device_name, start_over)
        .await?;
    Arc::clone(&sync).trigger_initial_sync();
    Ok(user)
}

/// Forget a reset that was opened and not finished.
///
/// Finishing a reset can take more than one attempt, so the session the emailed
/// link was exchanged for is held between them. Closing the panel is the user
/// saying they are done with it, and it is a live credential, so it goes.
#[tauri::command]
pub async fn sync_cancel_password_reset(
    state: State<'_, AppState>,
    app: tauri::AppHandle,
) -> Result<(), String> {
    get_or_create_client(&state, &app)?.cancel_password_reset();
    Ok(())
}

/// Change the password of the account this app is signed into.
///
/// Nothing is re-derived and nothing can be lost: the key is already in memory,
/// so this only re-wraps it. The lossless path, which is why the account screen
/// points a signed-in user here rather than at a reset link.
///
/// The current password is checked first, against the envelope on the server.
/// The key is in memory, so the re-wrap does not need it - but without the
/// check, anything that could run a command in the webview could set a
/// password of its own and sign in from anywhere.
#[tauri::command]
pub async fn sync_change_password(
    current_password: String,
    new_password: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    sync_client(&state)?
        .change_password(current_password, new_password)
        .await
}

/// Mint a recovery code and store its envelope, returning the code once.
///
/// The only time the code exists outside the user's own records: it is not stored
/// anywhere, and asking again produces a different one which invalidates this.
///
/// Asks for the password first, for the same reason as a password change: the
/// code it returns opens the account on any machine.
#[tauri::command]
pub async fn sync_create_recovery_code(
    password: String,
    state: State<'_, AppState>,
) -> Result<String, String> {
    sync_client(&state)?.create_recovery_code(password).await
}

/// Whether this account has a recovery code saved. `None` means not known yet
/// (no session), which the UI must not treat as "no".
#[tauri::command]
pub async fn sync_has_recovery_code(state: State<'_, AppState>) -> Result<Option<bool>, String> {
    let sync = state.sync_client.lock().clone();
    Ok(match sync {
        Some(sync) => sync.has_recovery_code().await,
        None => None,
    })
}

/// What a startup restore attempt concluded.
///
/// Two outcomes used to share one `null`: "there is nothing to restore, show the
/// sign-in form" and "the credentials are fine, the server is just not reachable
/// yet". The second one is not a sign-out, but the UI could not tell and drew a
/// password field anyway - so the user typed their password for a session that
/// was about to come back on its own.
#[derive(serde::Serialize)]
pub struct RestoreOutcome {
    pub user: Option<SyncUser>,
    /// A background retry is running and expected to succeed. Ends with
    /// `sync:session-restored` or `sync:restore-gave-up`.
    pub restoring: bool,
}

/// Start a silent restore of the previous session (refresh token +
/// device-wrapped UMK). Called once on app startup.
///
/// Returns as soon as it knows *whether* a session is coming back, not once it
/// has come back. That distinction is the whole point of this command: the
/// attempt can take minutes behind a backend that spins down when idle, and
/// while it was awaited here the account screen had nothing to go on and drew a
/// password field over a live session. The answer arrives on
/// `sync:session-restored` or `sync:restore-gave-up`, which the UI already
/// listens for.
#[tauri::command]
pub async fn sync_restore_session(
    state: State<'_, AppState>,
    app: tauri::AppHandle,
) -> Result<RestoreOutcome, String> {
    let idle = || RestoreOutcome { user: None, restoring: false };

    // A client this launch already built settles the enabled question: startup
    // read the setting once and acted on it, and re-reading `settings.json`
    // here only adds a second chance to misread it.
    let existing = state.sync_client.lock().clone();
    let sync = match existing {
        Some(sync) => sync,
        None => {
            let config = SyncConfig::load(&app);
            if !config.is_configured() {
                return Ok(idle());
            }
            // `enabled == false` is only believed when the file actually said
            // so. A settings.json that would not open reads as off, and acting
            // on that puts the sign-in screen in front of credentials sitting
            // untouched in the keychain, with nothing to correct it until the
            // app is restarted.
            if !config.enabled && config.enabled_known {
                return Ok(idle());
            }
            get_or_create_client(&state, &app)?
        }
    };

    // Already signed in: a remount, a second window, or a login that beat us.
    if let Some(user) = sync.current_user() {
        return Ok(RestoreOutcome { user: Some(user), restoring: false });
    }

    // Local state only, so this answer does not wait on the network. Nothing
    // stored is a real sign-out and the password field is correct.
    if !sync.has_stored_session() {
        sync.forget_groups_if_signed_out();
        return Ok(idle());
    }

    Arc::clone(&sync).spawn_session_restore();
    Ok(RestoreOutcome { user: None, restoring: true })
}

#[tauri::command]
pub async fn sync_logout(
    state: State<'_, AppState>,
) -> Result<(), String> {
    let sync = state.sync_client.lock().clone();
    if let Some(sync) = sync {
        sync.sign_out().await;
    }
    Ok(())
}

#[tauri::command]
pub fn sync_get_user(state: State<'_, AppState>) -> Option<SyncUser> {
    state
        .sync_client
        .lock()
        .as_ref()
        .and_then(|s| s.current_user())
}

// ── Status & control ─────────────────────────────────────────────────

#[tauri::command]
pub fn sync_get_status(state: State<'_, AppState>) -> SyncStatusInfo {
    state
        .sync_client
        .lock()
        .as_ref()
        .map(|s| s.status_info())
        .unwrap_or_default()
}

/// Per-entry sync state (`"synced"` | `"pending"` | `"refused"`), keyed `"clipboard:{id}"` /
/// `"note:{id}"`.  Entry cards read the cloud badge from this: the state is
/// sync bookkeeping and is deliberately not persisted in the entry itself.
#[tauri::command]
pub fn sync_get_entry_states(
    state: State<'_, AppState>,
) -> std::collections::HashMap<String, String> {
    state
        .sync_client
        .lock()
        .as_ref()
        .map(|s| {
            s.entry_states()
                .into_iter()
                .map(|(k, v)| (k, v.to_string()))
                .collect()
        })
        .unwrap_or_default()
}

/// Why each refused entry was refused, keyed like [`sync_get_entry_states`]:
/// what the "not synced" badge says.
#[tauri::command]
pub fn sync_get_refusal_reasons(
    state: State<'_, AppState>,
) -> std::collections::HashMap<String, &'static str> {
    state
        .sync_client
        .lock()
        .as_ref()
        .map(|s| s.refusal_reasons())
        .unwrap_or_default()
}

/// Which shared groups each entry belongs to, keyed `"clipboard:{id}"` /
/// `"note:{id}"` with server group ids as values.  The Sync screen joins this
/// against its feed; entries themselves only carry user-chosen label names.
#[tauri::command]
pub fn sync_get_entry_shares(
    state: State<'_, AppState>,
) -> std::collections::HashMap<String, Vec<String>> {
    state
        .sync_client
        .lock()
        .as_ref()
        .map(|s| s.entry_shares())
        .unwrap_or_default()
}

/// Which account wrote each entry, keyed like `sync_get_entry_shares`.  Only
/// entries received from another member appear; the Groups feed resolves the
/// id against the group's member list to name and picture the sender.
#[tauri::command]
pub fn sync_get_entry_owners(
    state: State<'_, AppState>,
) -> std::collections::HashMap<String, String> {
    state
        .sync_client
        .lock()
        .as_ref()
        .map(|s| s.entry_owners())
        .unwrap_or_default()
}

/// This machine's measured error against the server's clock, in ms.
///
/// Every timestamp the app stores is already corrected by it, so the webview
/// has to apply the same correction to its own `Date.now()` before subtracting
/// one - otherwise the labels are off by exactly the amount this fixes. Zero
/// until the first API response has been seen. See `crate::clock`.
#[tauri::command]
pub fn clock_offset_ms() -> i64 {
    crate::clock::offset_ms()
}

/// When each received entry reached this device, keyed like
/// `sync_get_entry_shares`, in ms since epoch on *this* machine's clock.
///
/// An entry's own timestamp is the wall clock of whichever device wrote it, and
/// nothing reconciles the two, so a sender running slow makes an item that just
/// arrived read as minutes old. The screens show the later of the two, which
/// leaves an item's real age alone and only stops it claiming to predate its
/// own arrival.
#[tauri::command]
pub fn sync_get_entry_arrivals(
    state: State<'_, AppState>,
) -> std::collections::HashMap<String, u64> {
    state
        .sync_client
        .lock()
        .as_ref()
        .map(|s| s.entry_arrivals())
        .unwrap_or_default()
}

/// When each item was shared into each group, keyed like `sync_get_entry_shares`.
/// The Groups feed is in this order.
#[tauri::command]
pub fn sync_get_share_times(
    state: State<'_, AppState>,
) -> std::collections::HashMap<String, std::collections::HashMap<String, u64>> {
    state
        .sync_client
        .lock()
        .as_ref()
        .map(|s| s.share_times())
        .unwrap_or_default()
}

/// Items removed from a group, keyed like `sync_get_entry_shares`.  The Groups
/// feed renders these as placeholders so a removal is visible rather than a row
/// quietly disappearing.
#[tauri::command]
pub fn sync_get_deleted_markers(
    state: State<'_, AppState>,
) -> std::collections::HashMap<String, crate::sync::id_map::DeletedMarker> {
    state
        .sync_client
        .lock()
        .as_ref()
        .map(|s| s.deleted_markers())
        .unwrap_or_default()
}

/// Drop the placeholders for one group.  They are a record of what went, not a
/// queue, so clearing them loses nothing — but the items stay gone, because the
/// markers also stop a pull re-merging what this device removed.
#[tauri::command]
pub fn group_clear_removed(group_id: String, state: State<'_, AppState>) -> usize {
    state
        .sync_client
        .lock()
        .as_ref()
        .map(|s| s.clear_removed_in_group(&group_id))
        .unwrap_or(0)
}

/// Entry keys (`"clipboard:{id}"` / `"note:{id}"`) another member wrote.  The
/// Groups screen marks these as coming in and everything else as going out.
#[tauri::command]
pub fn sync_get_remote_entries(state: State<'_, AppState>) -> Vec<String> {
    state
        .sync_client
        .lock()
        .as_ref()
        .map(|s| s.remote_entries())
        .unwrap_or_default()
}

/// Dismiss the list of refused entries once the user has read it.  They stay
/// marked as not synced; clearing neither sends nor deletes anything.
#[tauri::command]
pub fn sync_clear_skipped(state: State<'_, AppState>) {
    if let Some(sync) = state.sync_client.lock().as_ref() {
        sync.clear_skipped();
    }
}

/// Send the refused entries again. Nothing else does: a refusal is final until
/// the user asks, or changes the item. Returns how many were sent.
#[tauri::command]
pub fn sync_retry_skipped(state: State<'_, AppState>) -> Result<usize, String> {
    Ok(sync_client(&state)?.retry_refused())
}

/// Whether a bulk upload may send this key.
///
/// "The server has never seen it" is not enough on its own. A copy of another
/// member's item that this device has dropped is also absent from
/// `entry_states`, and publishing one would insert a rival row under this
/// account for an entry someone else wrote - see `docs/permissions.md`. The
/// push guard would refuse it, but the key would still be counted and the
/// progress bar would wait forever for something that is never going to send.
///
/// A refused entry is sent again: asking for an upload is asking for a retry.
fn sendable(
    key: &str,
    known: &std::collections::HashMap<String, &'static str>,
    received: &std::collections::HashSet<String>,
) -> bool {
    known.get(key).is_none_or(|s| *s == "refused") && !received.contains(key)
}

/// Push every local item the server has never seen. Sync only ever picks up
/// items as they are created, so anything captured before signing in (or while
/// sync was off) stays local forever without this. Already-synced items are
/// left alone.
///
/// Returns the id_map keys it started a push for, not a count: each push is an
/// independent background task, so the only way the UI can show progress is to
/// watch these keys land in [`sync_settled_count`].
#[tauri::command]
pub fn sync_push_unsynced(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let sync = sync_client(&state)?;
    sync.invalidate_blob_budget();
    let known = sync.entry_states();
    let received: std::collections::HashSet<String> = sync.remote_entries().into_iter().collect();

    let entries: Vec<_> = state
        .history
        .lock()
        .all()
        .iter()
        .filter(|e| sendable(&format!("clipboard:{}", e.id), &known, &received))
        .cloned()
        .collect();
    let notes: Vec<_> = state
        .notes
        .lock()
        .all()
        .iter()
        .filter(|n| sendable(&format!("note:{}", n.id), &known, &received))
        .cloned()
        .collect();

    let mut keys = Vec::with_capacity(entries.len() + notes.len());
    for entry in entries {
        keys.push(format!("clipboard:{}", entry.id));
        sync.on_manual_push_clipboard_entry(entry);
    }
    for note in notes {
        keys.push(format!("note:{}", note.id));
        sync.on_manual_push_note(note);
    }
    Ok(keys)
}

/// What a bulk upload would cost, checked before anything is sent.
#[derive(serde::Serialize)]
pub struct UnsyncedPreview {
    /// Items the server has never seen.
    pub total: usize,
    /// How many of those are images that need storage. The smallest do not.
    pub images: usize,
    /// What those images will occupy once encrypted.
    pub image_bytes: u64,
    /// Storage still available, from a fresh quota check.
    pub free_bytes: u64,
    /// How many images fit in what is free, filled in push order.
    pub images_that_fit: usize,
}

/// Cloud storage one image will occupy: the file on disk (or the decoded
/// length of an inline data URL) plus AES-GCM's nonce and tag. `None` for one
/// of up to `inline_max` bytes, which travels inside its item.
fn image_upload_size(content: &str, inline_max: u64) -> Option<u64> {
    const GCM_OVERHEAD: u64 = 12 + 16;
    let raw = if let Some(pos) = content.find(";base64,") {
        // 4 base64 chars carry 3 bytes, and the padding none.
        content[pos + 8..].trim_end_matches('=').len() as u64 * 3 / 4
    } else {
        std::fs::metadata(content).map(|m| m.len()).unwrap_or(0)
    };
    (raw > inline_max).then_some(raw + GCM_OVERHEAD)
}

/// Measure a bulk upload before starting it.
///
/// Images are externalized to disk, so this is one `stat` each - no reading and
/// no encrypting. Worth doing: without it an account that is out of room finds
/// out one refusal at a time, and the user reads a list of failures instead of
/// a sentence they could have acted on.
#[tauri::command]
pub async fn sync_preview_unsynced(state: State<'_, AppState>) -> Result<UnsyncedPreview, String> {
    let (sync, http) = sync_http(&state)?;
    let known = sync.entry_states();
    let received: std::collections::HashSet<String> = sync.remote_entries().into_iter().collect();

    // Sizes first, so no store lock is held across the quota request.
    let inline_max = sync.inline_image_bytes();
    let image_sizes: Vec<u64> = {
        let history = state.history.lock();
        history
            .all()
            .iter()
            .filter(|e| sendable(&format!("clipboard:{}", e.id), &known, &received))
            .filter(|e| e.kind == crate::clipboard::history::EntryKind::Image)
            .filter_map(|e| image_upload_size(&e.content, inline_max))
            .collect()
    };
    let clipboard_total = state
        .history
        .lock()
        .all()
        .iter()
        .filter(|e| sendable(&format!("clipboard:{}", e.id), &known, &received))
        .count();
    let notes_total = state
        .notes
        .lock()
        .all()
        .iter()
        .filter(|n| sendable(&format!("note:{}", n.id), &known, &received))
        .count();

    let quota = http.blob_quota().await?;
    sync.set_blob_budget(quota.used_bytes, quota.quota_bytes);
    let free_bytes = quota.quota_bytes.saturating_sub(quota.used_bytes);

    let mut spent = 0u64;
    let mut images_that_fit = 0usize;
    for size in &image_sizes {
        if spent + size > free_bytes {
            break;
        }
        spent += size;
        images_that_fit += 1;
    }

    Ok(UnsyncedPreview {
        total: clipboard_total + notes_total,
        images: image_sizes.len(),
        image_bytes: image_sizes.iter().sum(),
        free_bytes,
        images_that_fit,
    })
}

/// Push the named local items, whether or not they have been pushed before.
/// The bulk bar's "Upload" action - `sync_push_unsynced` for a chosen set.
#[tauri::command]
pub fn sync_push_entries(
    client_ids: Vec<String>,
    entry_type: String,
    state: State<'_, AppState>,
) -> Result<usize, String> {
    let sync = sync_client(&state)?;
    let mut pushed = 0;
    for id in client_ids {
        // Not ours to publish; the push would be dropped anyway.
        if sync.is_remote_entry(&entry_type, &id) {
            continue;
        }
        if entry_type == "note" {
            let note = state.notes.lock().all().iter().find(|n| n.id == id).cloned();
            if let Some(note) = note {
                sync.on_manual_push_note(note);
                pushed += 1;
            }
        } else {
            let entry = state
                .history
                .lock()
                .all()
                .iter()
                .find(|e| e.id == id)
                .cloned();
            if let Some(entry) = entry {
                sync.on_manual_push_clipboard_entry(entry);
                pushed += 1;
            }
        }
    }
    Ok(pushed)
}

/// Take the named items off the server, keeping the local copies. This is the
/// delete path, so it is a tombstone: the items also disappear from your other
/// devices and from any group they were shared into. Only this device keeps
/// them, which is the whole point of the action.
#[tauri::command]
pub fn sync_unpush_entries(
    client_ids: Vec<String>,
    entry_type: String,
    state: State<'_, AppState>,
) -> Result<usize, String> {
    let sync = sync_client(&state)?;
    // Entries another member wrote have no server copy of ours to take down,
    // so they are skipped rather than counted - the caller reports this number
    // back to the user, and counting the whole request claimed removals that
    // never happened.
    let ids: Vec<String> = client_ids
        .into_iter()
        .filter(|id| !sync.is_remote_entry(&entry_type, id))
        .collect();
    let count = ids.len();
    let kind = if entry_type == "note" { EntryType::Notes } else { EntryType::Clipboard };
    sync.unpush_owned(kind, ids);
    Ok(count)
}

/// Take everything this account has off the server, keeping the local copies.
/// Same tombstone semantics as [`sync_unpush_entries`].
///
/// The list comes from the server, not from this device's records, so rows
/// another device pushed are removed too — otherwise they sat there unreachable
/// and, for images, went on using storage after the account looked empty. If
/// the server cannot be reached the local records are used instead, which is
/// still better than doing nothing.
///
/// Returns the keys it tombstoned, so the UI can follow them out of
/// [`sync_settled_count`] the same way an upload follows keys in.
#[tauri::command]
pub async fn sync_unpush_all(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let sync = sync_client(&state)?;
    // `owned_entry_keys`, not `entry_states`: the latter covers everything this
    // device pushed *or pulled*, so it includes items other members shared into
    // a group. Sweeping those took the user's copy of someone else's item away
    // and left a "Removed your copy of this item" placeholder, from an action
    // that only promises to clear this account off the server.
    let mut keys = sync.owned_entry_keys();
    if let Ok(remote) = sync.server_entry_keys().await {
        for key in remote {
            // That sweep already narrows to rows owned by this account, but it
            // can only do so when the server reports an owner; the same filter
            // is applied here so an older server that omits one cannot put a
            // received item back into the list.
            if !sync.is_remote_key(&key) && !keys.contains(&key) {
                keys.push(key);
            }
        }
    }
    let (mut notes, mut clips) = (Vec::new(), Vec::new());
    for key in &keys {
        let Some((kind, id)) = key.split_once(':') else {
            continue;
        };
        let list = if kind == "note" { &mut notes } else { &mut clips };
        list.push(id.to_string());
    }
    sync.unpush_owned(EntryType::Notes, notes);
    sync.unpush_owned(EntryType::Clipboard, clips);
    Ok(keys)
}

/// How many entries this account still has on the server.
///
/// Checked after a bulk removal rather than trusted: the removal used to work
/// off this device's own records, so rows another device pushed were left
/// behind while the UI reported everything gone - an image row went on using
/// storage with nothing to show for it. Asking the server closes that gap for
/// good, whatever the local records happen to say.
#[tauri::command]
pub async fn sync_server_entry_count(state: State<'_, AppState>) -> Result<usize, String> {
    let sync = sync_client(&state)?;
    Ok(sync.server_entry_keys().await?.len())
}

/// The same account-wide sweep, split by what the entries are.
#[derive(serde::Serialize)]
pub struct ServerBreakdown {
    pub clipboard: usize,
    pub notes: usize,
    pub total: usize,
    /// Clipboard rows by kind, using the server's plaintext `kind` label. The
    /// local bar splits URLs, documents and folders out of text as well, but
    /// those are read from the content, which the server cannot see.
    pub text: usize,
    pub image: usize,
    pub file: usize,
    pub html: usize,
}

/// What this account holds on the server, by kind.
///
/// Fast path first: `cloud_breakdown` asks the server to tally its own rows in
/// one query. Only when the server is too old for that route (`None`) does this
/// fall back to the sweep - paging every row down and counting the keys here,
/// which those keys carry the kind for (`"clipboard:{id}"` / `"note:{id}"`). The
/// account screen shows clipboard and notes on their own rows, and a single
/// total could not say which of the two an unexpected number came from.
#[tauri::command]
pub async fn sync_server_breakdown(
    state: State<'_, AppState>,
) -> Result<ServerBreakdown, String> {
    let sync = sync_client(&state)?;
    if let Some(b) = sync.cloud_breakdown().await? {
        return Ok(ServerBreakdown {
            clipboard: b.clipboard,
            notes: b.notes,
            text: b.text,
            image: b.image,
            file: b.file,
            html: b.html,
            total: b.total,
        });
    }
    let keys = sync.server_entries().await?;
    let notes = keys.iter().filter(|(k, _)| k.starts_with("note:")).count();
    let count = |want: &str| {
        keys.iter()
            .filter(|(k, kind)| !k.starts_with("note:") && kind == want)
            .count()
    };
    let image = count("image");
    let file = count("file");
    let html = count("html");
    Ok(ServerBreakdown {
        clipboard: keys.len() - notes,
        notes,
        // Whatever is not one of the three named kinds is text: an older client
        // that pushed no kind at all should land somewhere, and the bar must
        // add up to the total it is drawn against.
        text: keys.len() - notes - image - file - html,
        image,
        file,
        html,
        total: keys.len(),
    })
}

/// Where a bulk upload or removal has got to.
#[derive(serde::Serialize)]
pub struct BulkProgressOut {
    /// How many of the asked-about keys the server has acknowledged.
    pub settled: usize,
    /// How many are still known to sync at all - acknowledged, queued, or being
    /// pushed right now. This, not `settled`, is what a removal counts down:
    /// "not acknowledged" also describes a tombstone that has not gone out yet,
    /// and a row this device has no local record of would otherwise read as
    /// already removed on the first poll.
    pub present: usize,
    /// How many were refused and will never arrive without a manual retry.
    pub failed: usize,
    /// Pushes talking to the server right now, across the whole app.
    pub in_flight: usize,
}

/// Progress of a bulk upload or removal. Both are fan-outs of independent
/// background tasks with no completion signal of their own, so the UI polls
/// this: an upload watches `settled` rise to the total, a removal watches
/// `present` fall to zero.
///
/// `in_flight` is what keeps the UI honest. A batch of large images can go a
/// long time without a single one finishing, which looks identical to a stall
/// from the outside - and calling that a failure while the upload is still
/// running is worse than saying nothing.
#[tauri::command]
pub fn sync_bulk_progress(keys: Vec<String>, state: State<'_, AppState>) -> BulkProgressOut {
    let guard = state.sync_client.lock();
    let Some(sync) = guard.as_ref() else {
        return BulkProgressOut { settled: 0, present: 0, failed: 0, in_flight: 0 };
    };
    let states = sync.entry_states();
    let settled = keys
        .iter()
        .filter(|k| states.get(*k).is_some_and(|s| *s == "synced"))
        .count();
    let present = keys.iter().filter(|k| states.contains_key(*k)).count();
    let failed = keys
        .iter()
        .filter(|k| states.get(*k).is_some_and(|s| *s == "refused"))
        .count();
    BulkProgressOut {
        settled,
        present,
        failed,
        in_flight: sync.pushes_in_flight(),
    }
}

/// Reconnect the live connection now instead of waiting out the backoff.
/// The result arrives as `sync:status-changed`, like any other connect.
#[tauri::command]
pub async fn sync_reconnect(state: State<'_, AppState>) -> Result<(), String> {
    let sync = sync_client(&state)?;
    sync.check_suspension().await;
    if sync.reconnect_now() {
        Ok(())
    } else {
        Err("You're signed out.".into())
    }
}

#[tauri::command]
pub async fn sync_now(state: State<'_, AppState>) -> Result<(), String> {
    let sync = sync_client(&state)?;
    sync.check_suspension().await;
    sync.flush_and_pull().await?;
    sync.restore_if_owed().await;
    Ok(())
}

/// "Restore from cloud": bring back everything the account holds that is
/// missing here. Deleted items stay deleted. Qualified because this module's
/// own `RestoreOutcome` is the session restore's answer.
#[tauri::command]
pub async fn sync_restore_from_cloud(
    state: State<'_, AppState>,
) -> Result<crate::sync::types::RestoreOutcome, String> {
    let sync = sync_client(&state)?;
    // The queue goes first, so its deletes are already out or kept out.
    sync.flush_and_pull().await?;
    sync.restore_sweep().await
}

/// Shortest gap between two catch-ups. Several screens can ask at once when the
/// window comes back; one pull covers all of them.
const CATCH_UP_MIN_SECS: u64 = 20;

/// Re-read the account after the window comes back to the foreground.
///
/// The socket is the only live channel, and a screen that has been sitting in
/// the background may have missed everything on it. This is the cheap
/// fallback: silent when sync is off, when nobody is signed in, or when a pull
/// already ran within `CATCH_UP_MIN_SECS`.
#[tauri::command]
pub async fn sync_catch_up(state: State<'_, AppState>) -> Result<(), String> {
    let Some(sync) = state.sync_client.lock().clone() else {
        return Ok(());
    };
    if sync.current_user().is_none() || sync.is_suspended() {
        return Ok(());
    }
    // Not `last_synced_at`: one item arriving live says nothing about the rest.
    if crate::sync::now_ms().saturating_sub(sync.last_pull_at()) < CATCH_UP_MIN_SECS * 1000 {
        return Ok(());
    }
    sync.flush_and_pull().await?;
    // Groups, members and invites come from REST, not the socket, so a delta
    // pull alone leaves the Groups screen showing what it loaded on mount.
    sync.reconcile_groups().await;
    Ok(())
}

#[tauri::command]
pub fn sync_set_enabled(
    enabled: bool,
    state: State<'_, AppState>,
    app: tauri::AppHandle,
) -> Result<(), String> {
    write_setting(&app, "sync_enabled", serde_json::Value::Bool(enabled));

    if enabled {
        get_or_create_client(&state, &app)?;
    } else {
        // Log out while still holding our own reference, then release it. The
        // client's runtime is shut down without blocking by its Drop impl, so it
        // no longer matters which thread happens to release the last Arc.
        let previous = state.sync_client.lock().take();
        if let Some(sync) = previous {
            sync.logout();
        }
    }

    Ok(())
}

// ── Connection configuration ──────────────────────────────────────────

/// Whether this build knows which deployment to talk to.
///
/// Endpoints are compiled in (see the `DEFAULT_*` constants in `sync/config.rs`)
/// so a shipped app needs no setup. This exists purely so the sign-in screen can
/// say "not configured" instead of failing silently on a build without them.
/// The endpoint values themselves are deliberately not exposed to the UI.
#[derive(serde::Serialize)]
pub struct SyncConnection {
    pub configured: bool,
}

// Async so the settings read lands on a worker: this is called from the Account
// screen's mount effect, and a non-async command runs on the UI thread.
#[tauri::command]
pub async fn sync_get_connection(app: tauri::AppHandle) -> SyncConnection {
    SyncConnection {
        configured: SyncConfig::load(&app).is_configured(),
    }
}

// ── Groups ────────────────────────────────────────────────────────────

/// Fetch the user's groups from the server, recovering (or, for owners,
/// minting and distributing) group keyrings on the way.  Use on screen mount;
/// this is the source of truth the cached list mirrors.
#[tauri::command]
pub async fn groups_list(state: State<'_, AppState>) -> Result<Vec<Group>, String> {
    let sync = sync_client(&state)?;
    Ok(sync.reconcile_groups().await)
}

/// The code to compare with a member, and whether it was compared.
#[tauri::command]
pub fn person_security(user_id: String, state: State<'_, AppState>) -> Result<PersonSecurity, String> {
    sync_client(&state)?.person_security(&user_id)
}

/// The user compared `code` with this person and it matched.
#[tauri::command]
pub async fn person_security_confirm(
    user_id: String,
    code: String,
    state: State<'_, AppState>,
) -> Result<PersonSecurity, String> {
    let sync = sync_client(&state)?;
    sync.confirm_person(&user_id, &code).await
}

/// The cached group list — no network, no key work.  Presence events only move
/// a dot, so the UI re-reads this instead of paying for a reconcile.
#[tauri::command]
pub fn groups_cached(state: State<'_, AppState>) -> Vec<Group> {
    state
        .sync_client
        .lock()
        .as_ref()
        .map(|s| s.groups())
        .unwrap_or_default()
}

#[tauri::command]
pub async fn group_create(
    name: String,
    share_history: Option<bool>,
    state: State<'_, AppState>,
) -> Result<Group, String> {
    let (sync, http) = sync_http(&state)?;
    let share_history = share_history.unwrap_or(true);
    let created = http
        .create_group(CreateGroupRequest {
            name: name.clone(),
            share_history,
        })
        .await?;
    if let Some(signed) = sync.signed() {
        signed.first_settings(&created.group_id, false, share_history);
    }
    // Mint and distribute the Group Key now, so the first entry shared into
    // this group encrypts under it instead of silently staying personal.
    sync.reconcile_groups().await;
    // Creator is the sole member at this point; surface the invite code so the
    // UI can share it.
    let me = sync.current_user().map(|u| u.user_id).unwrap_or_default();
    let group_id = created.group_id;
    Ok(Group {
        // Minted by the reconcile above; false only if that could not reach the
        // server, in which case the UI correctly refuses to write here yet.
        has_key: sync.has_group_key(&group_id),
        id: group_id,
        name,
        owner_id: me,
        is_owner: true,
        share_history,
        icon: None,
        color: None,
        member_count: 1,
        members: Vec::new(),
        invite_code: Some(created.invite_code),
        invite_expires_at: None,
        // A new group is owner-only until its owner says otherwise, and its
        // creator is the one person who can approve for it.
        members_can_approve: false,
        i_can_approve: true,
        pending_join_requests: 0,
    })
}

/// Ask to join a group by code or pasted link.
///
/// A code introduces a group; it does not open one. This raises a request that
/// somebody inside approves, and their approval is what hands over the Group
/// Key - so there is no reconcile to do here. `group:join_decided` is where the
/// group actually arrives.
///
/// Returns what happened, because the two outcomes need different words on
/// screen: `"pending"` for a knock now waiting, `"declined"` for a code this
/// account was already turned down on.
#[tauri::command]
pub async fn group_join(
    invite_code: String,
    state: State<'_, AppState>,
) -> Result<JoinOutcome, String> {
    let (_sync, http) = sync_http(&state)?;
    let resp = http
        .join_group(JoinGroupRequest {
            // Tolerate pasted links and sloppy casing: the server normalizes
            // short codes, but strip an obvious `?code=`/path prefix here.
            invite_code: extract_invite_code(&invite_code),
        })
        .await?;
    Ok(JoinOutcome {
        status: resp.status,
        group_name: resp.group_name,
    })
}

/// What a code redemption produced. No group id: a pending request is not a
/// membership, and there is nothing for the UI to open yet.
#[derive(Debug, Clone, serde::Serialize)]
pub struct JoinOutcome {
    /// `"pending"` or `"declined"`.
    pub status: String,
    pub group_name: String,
}

/// Groups we have asked to join and are still waiting on.
#[tauri::command]
pub async fn group_my_join_requests(
    state: State<'_, AppState>,
) -> Result<Vec<crate::sync::types::PendingJoin>, String> {
    let (_sync, http) = sync_http(&state)?;
    let rows = http.my_join_requests().await?;
    Ok(rows
        .into_iter()
        .map(|r| crate::sync::types::PendingJoin {
            group_id: r.group_id,
            group_name: r.group_name,
            created_at: r.created_at,
        })
        .collect())
}

/// People waiting to be let into a group, for anyone who may approve.
#[tauri::command]
pub async fn group_join_requests(
    group_id: String,
    state: State<'_, AppState>,
) -> Result<Vec<crate::sync::types::GroupJoinRequest>, String> {
    let (_sync, http) = sync_http(&state)?;
    let rows = http.list_join_requests(&group_id).await?;
    Ok(rows
        .into_iter()
        .map(|r| crate::sync::types::GroupJoinRequest {
            id: r.id,
            group_id: r.group_id,
            group_name: r.group_name,
            user_id: r.user_id,
            display_name: r.display_name,
            avatar_url: r.avatar_url,
            created_at: r.created_at,
            identity_pubkey: r.identity_pubkey,
        })
        .collect())
}

/// Let somebody in. The Group Key goes with the approval, so they can read the
/// group as soon as this returns rather than waiting on the next reconcile.
#[tauri::command]
pub async fn group_approve_join(
    app: tauri::AppHandle,
    group_id: String,
    request_id: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let (sync, _http) = sync_http(&state)?;
    sync.approve_join_request(&group_id, &request_id).await?;
    resolve_join_knock(&app, &state, &request_id, "Let in");
    let sync2 = Arc::clone(&sync);
    tauri::async_runtime::spawn(async move {
        sync2.reconcile_groups().await;
    });
    Ok(())
}

/// Retire the "asked to join" knock once a request is answered, whichever
/// surface answered it - the notification's own buttons or the Invites list -
/// so a resolved request never sits in the feed with live buttons.
fn resolve_join_knock(
    app: &tauri::AppHandle,
    state: &State<'_, AppState>,
    request_id: &str,
    outcome: &str,
) {
    let changed = state
        .notifications
        .lock()
        .resolve(&format!("group-join:{request_id}"), outcome);
    crate::notifications::commands::commit(app, changed);
}

/// Turn a request down. The server keeps the row, which is what stops the same
/// code producing another knock.
#[tauri::command]
pub async fn group_decline_join(
    app: tauri::AppHandle,
    group_id: String,
    request_id: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let (sync, http) = sync_http(&state)?;
    http.decline_join_request(&group_id, &request_id).await?;
    resolve_join_knock(&app, &state, &request_id, "Declined");
    let sync2 = Arc::clone(&sync);
    tauri::async_runtime::spawn(async move {
        sync2.reconcile_groups().await;
    });
    Ok(())
}

/// Choose who may approve join requests for a group (owner only).
#[tauri::command]
pub async fn group_set_members_can_approve(
    group_id: String,
    allowed: bool,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let (sync, http) = sync_http(&state)?;
    http.set_members_can_approve(&group_id, allowed).await?;
    if let Some(signed) = sync.signed() {
        signed.choose_settings(&group_id, |s| s.members_can_approve = allowed);
    }
    let sync2 = Arc::clone(&sync);
    tauri::async_runtime::spawn(async move {
        sync2.reconcile_groups().await;
    });
    Ok(())
}

/// Pull the code out of a pasted invite link (`…?code=KX7Q-2M4X` or a bare
/// code, dashed or not). Server-side normalization handles case/dashes.
fn extract_invite_code(input: &str) -> String {
    let trimmed = input.trim();
    if let Some(pos) = trimmed.find("code=") {
        let rest = &trimmed[pos + 5..];
        return rest.split(&['&', '#'][..]).next().unwrap_or(rest).to_string();
    }
    trimmed.rsplit('/').next().unwrap_or(trimmed).to_string()
}

/// The shareable https link for a group's invite code.
///
/// Built here rather than in the UI so the base URL stays in one place - the same
/// place the sync client reads it from - and a self-hosted deployment produces
/// links to itself. The `orange://` deep link still works and is what the page at
/// the other end uses; it is not what gets shared, because mail and chat clients
/// strip a custom scheme.
#[tauri::command]
pub fn group_invite_link(invite_code: String, state: State<'_, AppState>) -> Result<String, String> {
    let sync = sync_client(&state)?;
    let base = sync.server_url.trim_end_matches('/').to_string();
    Ok(format!("{base}/join/{}", extract_invite_code(&invite_code)))
}

#[tauri::command]
pub async fn group_leave(group_id: String, state: State<'_, AppState>) -> Result<(), String> {
    let (sync, http) = sync_http(&state)?;
    let user_id = sync
        .current_user()
        .map(|u| u.user_id)
        .ok_or("not authenticated")?;
    // Self-removal (the owner dissolves the group with group_delete instead).
    http.remove_group_member(&group_id, &user_id).await?;
    Ok(())
}

/// Set which groups an entry is shared into — the explicit share gesture.
/// The choice stands until the user changes it (send rules never touch it), and
/// the entry is pushed again so the new envelope reaches the server. A group
/// whose key has not arrived is not refused: the share waits and goes out when
/// the key lands. Refusing would stop the user for a wait they cannot shorten.
/// Un-sharing is best-effort like all revocation — members who already pulled
/// the entry keep what they saw.
#[tauri::command]
pub fn group_set_entry_shares(
    entry_id: String,
    entry_type: String,
    group_ids: Vec<String>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    if entry_type != "clipboard" && entry_type != "note" {
        return Err(format!("unknown entry type: {entry_type}"));
    }
    let sync = sync_client(&state)?;
    let found = if entry_type == "note" {
        state.notes.lock().find(&entry_id).is_some()
    } else {
        state.history.lock().find(&entry_id).is_some()
    };
    if !found {
        return Err(format!("{entry_type} not found"));
    }
    sync.choose_shares(&format!("{entry_type}:{entry_id}"), &group_ids);
    Ok(())
}

/// Per-device toggle: write incoming entries from this group straight to the
/// clipboard.  Stored in settings.json (device-local by design).
#[tauri::command]
pub fn group_set_autocopy(
    group_id: String,
    enabled: bool,
    app: tauri::AppHandle,
) -> Result<(), String> {
    write_setting(
        &app,
        &format!("group_autocopy:{group_id}"),
        serde_json::Value::Bool(enabled),
    );
    Ok(())
}

/// Update one group's send filter.  Persisted under `group_send_filters` in
/// settings.json and scheduled into the encrypted settings blob so it roams.
#[tauri::command]
pub fn group_set_send_filter(
    group_id: String,
    filter: SendFilter,
    state: State<'_, AppState>,
    app: tauri::AppHandle,
) -> Result<(), String> {
    let sync = sync_client(&state)?;
    sync.set_send_filter(&group_id, filter);
    let filters = sync.send_filters();
    let value = serde_json::to_value(&filters).map_err(|e| format!("filters json: {e}"))?;
    write_setting(&app, crate::sync::SEND_FILTERS_KEY, value);
    sync.schedule_settings_sync();
    Ok(())
}

/// The full send-filter map, keyed by group id (absent = explicit only).
#[tauri::command]
pub fn group_get_send_filters(
    state: State<'_, AppState>,
) -> std::collections::HashMap<String, SendFilter> {
    state
        .sync_client
        .lock()
        .as_ref()
        .map(|s| s.send_filters())
        .unwrap_or_default()
}

/// Cloud-sync mode for personal entries ("realtime" | "manual").
/// Device-local; groups stay realtime regardless.
#[tauri::command]
pub fn sync_set_mode(
    mode: String,
    state: State<'_, AppState>,
    app: tauri::AppHandle,
) -> Result<(), String> {
    let parsed = SyncMode::parse(&mode).ok_or_else(|| format!("unknown sync mode: {mode}"))?;
    write_setting(
        &app,
        crate::sync::SYNC_MODE_KEY,
        serde_json::Value::String(parsed.as_str().into()),
    );
    if let Some(sync) = state.sync_client.lock().as_ref() {
        sync.set_sync_mode(parsed);
    }
    Ok(())
}

#[tauri::command]
pub fn sync_get_mode(state: State<'_, AppState>) -> String {
    state
        .sync_client
        .lock()
        .as_ref()
        .map(|s| s.sync_mode())
        .unwrap_or_default()
        .as_str()
        .to_string()
}

// ── Blobs & devices ─────────────────────────────────────────────────────

#[tauri::command]
pub async fn sync_get_quota(state: State<'_, AppState>) -> Result<SyncQuota, String> {
    let (sync, http) = sync_http(&state)?;
    let q = http.blob_quota().await?;
    // Every quota read doubles as the refill for the image-upload precheck.
    sync.set_blob_budget(q.used_bytes, q.quota_bytes);
    Ok(SyncQuota {
        used_bytes: q.used_bytes,
        quota_bytes: q.quota_bytes,
        entry_count: q.entry_count,
        entry_limit: q.entry_limit,
        max_entry_bytes: q.max_entry_bytes,
        inline_image_bytes: sync.inline_image_bytes(),
    })
}

#[tauri::command]
pub async fn sync_list_devices(state: State<'_, AppState>) -> Result<Vec<SyncDevice>, String> {
    let (sync, http) = sync_http(&state)?;
    let my_device = sync.device_id();
    let devices = http.list_devices().await?;
    // Rows this machine registered before (an older install, a sign-out and
    // back in on a build that still minted a fresh row). Marking them lets the
    // user clear them out without guessing which "Spect-PC" is which.
    let my_fingerprint = devices
        .iter()
        .find(|d| my_device.as_deref() == Some(d.id.as_str()))
        .and_then(|d| d.fingerprint.clone());
    Ok(devices
        .into_iter()
        .map(|d| SyncDevice {
            is_current: my_device.as_deref() == Some(d.id.as_str()),
            same_machine: my_device.as_deref() != Some(d.id.as_str())
                && my_fingerprint.is_some()
                && d.fingerprint == my_fingerprint,
            id: d.id,
            device_name: d.device_name,
            platform: d.platform,
            app_version: d.app_version,
            last_seen_at: d.last_seen_at,
            online: d.online,
            rtt_ms: d.rtt_ms,
        })
        .collect())
}

/// Remove a member from a group we own (self-removal uses group_leave).
/// The server clears every remaining member's wrapped keyring; our next
/// reconcile mints a new key the removed member never receives.
#[tauri::command]
pub async fn group_remove_member(
    group_id: String,
    member_user_id: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let (sync, http) = sync_http(&state)?;
    http.remove_group_member(&group_id, &member_user_id).await?;
    if let Some(signed) = sync.signed() {
        signed.disallow(&group_id, &member_user_id);
    }
    Ok(())
}

/// Take a shared entry down from a group. The group owner can do this to any
/// entry, and anyone can do it to their own. The author keeps their personal
/// copy; every member is told to drop theirs over the group channel, and we
/// drop ours here so the action lands without a round trip.
#[tauri::command]
pub async fn group_remove_entry(
    group_id: String,
    client_id: String,
    entry_type: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let sync = sync_client(&state)?;
    sync.remove_group_entry(&group_id, &client_id, &entry_type).await
}

// ── Group comments ───────────────────────────────────────────────────

/// Post a comment on an entry shared into a group. Any member may.
///
/// `body` may carry `@[Name](user-id)` spans; they are encrypted with the rest
/// of the text, so the server never learns who was tagged.
#[tauri::command]
pub async fn group_comment_add(
    group_id: String,
    client_id: String,
    entry_type: String,
    body: String,
    state: State<'_, AppState>,
) -> Result<GroupComment, String> {
    let body = body.trim();
    if body.is_empty() {
        return Err("Write something first.".into());
    }
    let sync = sync_client(&state)?;
    sync.add_group_comment(&group_id, &client_id, &entry_type, body)
        .await
}

/// One entry's thread, oldest first.
#[tauri::command]
pub async fn group_comments_list(
    group_id: String,
    client_id: String,
    entry_type: String,
    state: State<'_, AppState>,
) -> Result<Vec<GroupComment>, String> {
    let sync = sync_client(&state)?;
    sync.list_group_comments(&group_id, &client_id, &entry_type)
        .await
}

/// Comment tallies for every commented-on entry in a group, so the feed can
/// draw its chips in one request instead of one per card.
#[tauri::command]
pub async fn group_comment_counts(
    group_id: String,
    state: State<'_, AppState>,
) -> Result<Vec<GroupCommentCount>, String> {
    let sync = sync_client(&state)?;
    sync.group_comment_counts(&group_id).await
}

/// Delete a comment: its author, or the group owner as moderator. The server
/// is what enforces that; this only asks.
#[tauri::command]
pub async fn group_comment_delete(
    group_id: String,
    comment_id: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let sync = sync_client(&state)?;
    sync.delete_group_comment(&group_id, &comment_id).await
}

/// Delete a group we own (dissolves it for every member).
#[tauri::command]
pub async fn group_delete(group_id: String, state: State<'_, AppState>) -> Result<(), String> {
    let (_sync, http) = sync_http(&state)?;
    http.delete_group(&group_id).await
}

/// Owner action: let (or stop letting) members read what was shared before they
/// joined. Turning it on applies to the members already here, not just the next
/// one - the server clears their history floor and tells them to go back for the
/// entries they were never served. Returns the refreshed group list.
#[tauri::command]
pub async fn group_set_share_history(
    group_id: String,
    share_history: bool,
    state: State<'_, AppState>,
) -> Result<Vec<Group>, String> {
    let (sync, http) = sync_http(&state)?;
    http.set_share_history(&group_id, share_history).await?;
    if let Some(signed) = sync.signed() {
        signed.choose_settings(&group_id, |s| s.share_history = share_history);
    }
    Ok(sync.reconcile_groups().await)
}

/// Owner action: set the group's icon and colour, which every member sees.
/// Either may be left out to keep it, or sent empty to go back to the
/// automatic pick. Returns the refreshed group list.
#[tauri::command]
pub async fn group_set_appearance(
    group_id: String,
    icon: Option<String>,
    color: Option<String>,
    state: State<'_, AppState>,
) -> Result<Vec<Group>, String> {
    let (sync, http) = sync_http(&state)?;
    http.set_group_appearance(&group_id, icon.as_deref(), color.as_deref())
        .await?;
    Ok(sync.reconcile_groups().await)
}

#[tauri::command]
pub async fn sync_revoke_device(
    device_id: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let (sync, http) = sync_http(&state)?;
    // Refuse to revoke the device we're running on — sign out is the way.
    if sync.device_id().as_deref() == Some(device_id.as_str()) {
        return Err("You cannot remove the device you are using. Sign out instead.".into());
    }
    http.revoke_device(&device_id).await
}

// ── Addressed invites ─────────────────────────────────────────────────

#[tauri::command]
pub async fn sync_list_invites(
    state: State<'_, AppState>,
) -> Result<crate::sync::client::InviteListResponse, String> {
    let (_sync, http) = sync_http(&state)?;
    http.list_invites().await
}

#[tauri::command]
pub async fn sync_send_invite(
    group_id: String,
    email: String,
    state: State<'_, AppState>,
) -> Result<crate::sync::client::InviteOut, String> {
    let (sync, http) = sync_http(&state)?;
    let invite = http
        .send_group_invite(&group_id, &email)
        .await
        .map_err(invite_refusal)?;
    // Hand the key over now rather than when they join: the invitee already has
    // an account, so their identity key is registered and the wrap can ride along
    // with the invite. Failures here are silent by design - see attach_invite_key.
    sync.attach_invite_key(&invite).await;
    Ok(invite)
}

/// Say why an invite was refused, in words the owner can act on.
///
/// Every one of these is a normal outcome rather than a fault: the address has
/// no account, they are already in, it is your own address. The reason lived in
/// the frontend as a regex over the error string, so any rewording in
/// `client.rs` silently downgraded all of them to "Could not send the invite."
/// The status is the stable fact and it is only available here.
///
/// 404 is deliberately not decided on status alone - the server uses it for both
/// an unknown invitee and a group that is gone, and telling someone to have
/// their friend sign up when the group was deleted is worse than saying nothing.
fn invite_refusal(err: crate::sync::client::ApiError) -> String {
    let detail = strip_call_tag(&err.message);
    match err.status {
        Some(404) if detail.to_lowercase().contains("group") => {
            "That group no longer exists. Refresh the list and try again.".to_string()
        }
        Some(404) => "No account uses that email yet. Ask them to sign up first.".to_string(),
        Some(409) => "They are already in this group.".to_string(),
        Some(400) => "That is your own email.".to_string(),
        Some(403) => "Only the owner can invite people to this group.".to_string(),
        Some(401) => "Your session expired. Sign in again on the Account screen.".to_string(),
        Some(429) => "Too many invites just now. Try again in a moment.".to_string(),
        _ => "Could not send the invite. Check the email address and your connection, then try again.".to_string(),
    }
}

/// Drop the `"<call> <status>: "` prefix `client.rs` puts on an error. It is
/// there for the log, and reads as noise to whoever is looking at the screen.
fn strip_call_tag(message: &str) -> &str {
    match message.split_once(": ") {
        Some((head, detail)) if head.ends_with(|c: char| c.is_ascii_digit()) => detail,
        _ => message,
    }
}

/// One answer, told to every surface that is showing the invite.
///
/// The invite lists on the Groups screen and the row in the notification centre
/// used to find out separately, and only by asking the server again - so an
/// invite accepted in one of them still offered Join and Decline in the other,
/// and pressing Decline there is what produced "Invite already accepted".
/// Answering it is now what settles it, wherever the answer came from.
/// Swallow a 409 on an invite answer.
///
/// The server says 409 when the invite has already been answered - from
/// another device, or from the app's other surface a moment earlier. The user
/// asked for it to be gone and it is gone, so this is the outcome they wanted,
/// not a failure to put in front of them. The caller still settles the row, so
/// the stale buttons it was pressed on go away.
fn already_answered<T>(result: Result<T, crate::sync::client::ApiError>) -> Result<(), String> {
    match result {
        Ok(_) => Ok(()),
        Err(e) if e.status == Some(409) => Ok(()),
        Err(e) => Err(String::from(e)),
    }
}

fn settle_invite(app: &tauri::AppHandle, invite_id: &str, status: &str, outcome: &str) {
    crate::notifications::resolve(app, &format!("invite:{invite_id}"), outcome);
    let _ = app.emit(
        "sync:invite-answered",
        serde_json::json!({ "invite_id": invite_id, "status": status }),
    );
}

#[tauri::command]
pub async fn sync_accept_invite(
    invite_id: String,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let (sync, http) = sync_http(&state)?;
    already_answered(http.accept_invite(&invite_id).await)?;
    settle_invite(&app, &invite_id, "accepted", "Joined");
    // Catch up in the background: receive the keyring once the owner wraps it,
    // then pull the group's history (subject to its share_history policy).
    let sync2 = Arc::clone(&sync);
    tauri::async_runtime::spawn(async move {
        sync2.reconcile_groups().await;
        let _ = sync2.flush_and_pull().await;
    });
    Ok(())
}

#[tauri::command]
pub async fn sync_decline_invite(
    invite_id: String,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let (_sync, http) = sync_http(&state)?;
    already_answered(http.decline_invite(&invite_id).await)?;
    settle_invite(&app, &invite_id, "declined", "Declined");
    Ok(())
}

#[tauri::command]
pub async fn sync_revoke_invite(
    invite_id: String,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let (_sync, http) = sync_http(&state)?;
    already_answered(http.revoke_invite(&invite_id).await)?;
    settle_invite(&app, &invite_id, "revoked", "Withdrawn");
    Ok(())
}

// ── Settings sync commands ────────────────────────────────────────────

/// Settings keys sourced from settings.json that roam in the encrypted blob.
/// Only what describes the account's data roams; how a device behaves or looks
/// is that device's choice. `group_send_filters` rides here so a group's
/// send rule follows the user across devices without the server seeing the
/// plaintext label names it references. `secret_formats` roams so a secret is
/// labelled the same on every device. The auto-copy toggles, `sync_mode`,
/// `os_notifications` and the popup shortcuts are per-device.
pub(crate) const ROAMING_JSON_KEYS: &[&str] = &[
    crate::sync::SEND_FILTERS_KEY,
    crate::clipboard::secret::FORMATS_SETTING,
];

/// Keys an older build roamed that are now per-device. The blob carries them
/// as the account has them, so an older build still reads its own value, and
/// they are never applied here.
///
/// `theme` joined them because a look is chosen per screen: a dark Mac and a
/// light office PC are both right, and a build that roamed it had every launch
/// pull the account's choice over the one made on this device. The window,
/// notification and clipboard-view keys followed (2026-12-16) for the same
/// reason: a laptop should not start hidden, or lose its layout, because of a
/// choice made on the desktop.
const NO_LONGER_ROAMING: &[&str] = &[
    "keep_history",
    "autosave",
    "theme",
    "close_to_tray",
    "start_minimized",
    "notification",
    "notif_copy",
    "notif_paste",
    "layout",
    "sort",
    "paste_slots",
];

/// An empty value never roams: an older build sent `""` for an unset layout
/// and `"[]"` for no labels, and applying those wiped this PC's choice.
fn is_unset(v: &serde_json::Value) -> bool {
    v.is_null() || matches!(v.as_str(), Some("" | "[]" | "{}"))
}

/// Three-way merge of the account's settings (`server`), this PC's (`local`)
/// and this PC's values as of its last sync (`base`). A key changed here since
/// the base keeps this PC's value; every other key takes the account's. With no
/// base (first sync, or a new account) nothing counts as changed here, so the
/// account wins and local values only fill keys it lacks.
///
/// A value emptied here since the base (the last label deleted, say) is not
/// sent, so the blob keeps the account's value, but that value is not put back
/// here either while the account still holds what the base did. Emptied means
/// the key is here with an empty value: an absent key (localStorage wiped
/// while the base survived) says nothing, and the account's value applies.
///
/// Returns the blob the server should hold and the keys to apply here.
fn merge_settings(
    server: &crate::settings_file::Map,
    local: &crate::settings_file::Map,
    base: Option<&crate::settings_file::Map>,
) -> (crate::settings_file::Map, crate::settings_file::Map) {
    let mut merged = crate::settings_file::Map::new();
    let mut apply = crate::settings_file::Map::new();
    let keys: std::collections::BTreeSet<&String> = server.keys().chain(local.keys()).collect();
    for k in keys {
        if NO_LONGER_ROAMING.contains(&k.as_str()) {
            if let Some(v) = server.get(k) {
                merged.insert(k.clone(), v.clone());
            }
            continue;
        }
        let l = local.get(k).filter(|v| !is_unset(v));
        let s = server.get(k).filter(|v| !is_unset(v));
        let changed_here = base.is_some_and(|b| l.is_some() && l != b.get(k));
        let was = base.and_then(|b| b.get(k)).filter(|v| !is_unset(v));
        let emptied_here = local.get(k).is_some_and(is_unset) && was.is_some() && was == s;
        let value = match s {
            Some(s) if !changed_here => {
                if l != Some(s) && !emptied_here {
                    apply.insert(k.clone(), s.clone());
                }
                Some(s)
            }
            _ => l,
        };
        if let Some(v) = value {
            merged.insert(k.clone(), v.clone());
        }
    }
    (merged, apply)
}

/// Land the account's values here: settings.json keys on disk and in the
/// in-memory flags, the rest to React as `sync:settings` for localStorage.
///
/// Returns the values that landed, and whether the settings.json write did.
/// Only landed values may join the base: one this file never got would read as
/// a change made here next round, and push the file's old value back. The
/// localStorage part lands either way, so a failed file write must not hold it
/// out of the base too.
fn apply_pulled_settings(
    app: &tauri::AppHandle,
    sync: &SyncClient,
    apply: crate::settings_file::Map,
) -> (crate::settings_file::Map, bool) {
    let (file, rest): (crate::settings_file::Map, crate::settings_file::Map) = apply
        .into_iter()
        .partition(|(k, _)| ROAMING_JSON_KEYS.contains(&k.as_str()));
    let landed = file.is_empty() || update_settings(app, |m| m.extend(file.clone()));
    if !file.is_empty() && landed {
        let state = app.state::<AppState>();
        for (k, v) in &file {
            if let Some(flag) = crate::clipboard::commands::setting_flag(state.inner(), k) {
                flag.store(
                    v.as_bool().unwrap_or(false),
                    std::sync::atomic::Ordering::Relaxed,
                );
            }
        }
        if file.contains_key(crate::sync::SEND_FILTERS_KEY) {
            sync.reload_local_sync_prefs();
        }
        if let Some(v) = file.get(crate::clipboard::secret::FORMATS_SETTING) {
            crate::clipboard::secret::apply_formats(
                &crate::clipboard::secret::FormatSettings::from_value(Some(v)),
            );
            let _ = app.emit("clipboard:secret-formats-changed", ());
        }
    }
    if !rest.is_empty() {
        let _ = app.emit("sync:settings", serde_json::Value::Object(rest.clone()).to_string());
    }
    (landed_values(file, rest, landed), landed)
}

/// What an apply put in place: the localStorage part always (React takes it
/// as sent, and a value it refuses comes back through `sync_settings_refused`),
/// the settings.json part only when the file write landed.
fn landed_values(
    file: crate::settings_file::Map,
    mut rest: crate::settings_file::Map,
    file_landed: bool,
) -> crate::settings_file::Map {
    if file_landed {
        rest.extend(file);
    }
    rest
}

/// Whether a settings snapshot taken at round `taken` is still current at
/// round `now`. A round that finished in between may have changed the base and
/// handed React new values, so the snapshot predates both and would read the
/// values it replaced as changes made here.
fn snapshot_is_current(taken: u64, now: u64) -> bool {
    taken == now
}

/// Schedule a settings round for a user edit to React's localStorage part of
/// the roaming settings, which `set_setting` never sees. Gated like
/// `set_setting`'s roaming path: only on the client existing. With none there
/// is nothing to sync, which is not an error.
#[tauri::command]
pub fn sync_schedule_settings(state: State<'_, AppState>) -> Result<(), String> {
    let sync = state.sync_client.lock().clone();
    if let Some(s) = sync {
        s.schedule_settings_sync();
    }
    Ok(())
}

/// One settings round: pull the account's blob, merge it with this PC's values,
/// apply what the account changed, and push only when the merge differs from it.
///
/// Invoked by React on `sync:collect-settings`, which the debounce emits after
/// [`SyncClient::schedule_settings_sync`]; `json` is React's localStorage part.
/// Being offline or signed out is not an error here: the next change or
/// `settings:updated` schedules another round.
///
/// `round` is the count `sync:collect-settings` carried when React took the
/// snapshot. A round that waited on the lock behind another finds the count
/// moved on, and asks for a fresh snapshot instead of pushing a stale one.
#[tauri::command]
pub async fn sync_settings(
    json: String,
    round: u64,
    state: State<'_, AppState>,
    app: tauri::AppHandle,
) -> Result<(), String> {
    let sync = sync_client(&state)?;
    let _one = sync.settings_lock.lock().await;
    if !snapshot_is_current(round, sync.settings_round()) {
        sync.request_settings_snapshot();
        return Ok(());
    }
    // However this round ends from here, a snapshot taken before it is stale.
    let _next = SettingsRoundEnd(&sync);
    let (Some(http), Some(umk)) = (sync.http(), sync.umk_clone()) else {
        return Ok(());
    };

    let signed = sync.signed();
    let pulled = match &signed {
        Some(signed) => signed.pull_settings().await.map(|p| p.map(|plain| (Some(plain), 0))),
        None => Ok(None),
    };
    // Also before an account that is moving has stored them in the new format.
    let from_old = matches!(pulled, Ok(None)) && signed.as_ref().is_none_or(|s| !s.has_moved());
    let pulled = match from_old {
        false => pulled,
        true => http
            .pull_settings()
            .await
            .map(|p| p.map(|p| (crypto::decrypt(&umk, &p.encrypted_blob, "settings").ok(), p.updated_at))),
    };
    let pulled = match pulled {
        Ok(p) => p,
        Err(e) => {
            log::warn!(target: "sync", "settings pull failed: {e}");
            return Ok(());
        }
    };
    let (server, server_ts) = match pulled {
        None => (crate::settings_file::Map::new(), 0),
        // A blob this PC cannot read must not be pushed over: it may be the
        // only copy of the account's settings.
        Some((plain, updated_at)) => {
            let mut map = plain
                .and_then(|plain| serde_json::from_str::<crate::settings_file::Map>(&plain).ok())
                .ok_or("settings blob unreadable")?;
            // The account's copy keeps its old names until this round pushes.
            crate::storage::renames::settings(&mut map);
            (map, updated_at)
        }
    };

    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("app_data: {e}"))?;
    let mut local = match crate::settings_file::read_map(&app_data.join("settings.json")) {
        Ok(map) => map,
        Err(crate::settings_file::ReadError::Absent) => crate::settings_file::Map::new(),
        Err(_) => {
            log::warn!(target: "sync", "settings sync skipped: settings.json could not be read");
            return Ok(());
        }
    };
    local.retain(|k, _| ROAMING_JSON_KEYS.contains(&k.as_str()));
    let from_react: crate::settings_file::Map =
        serde_json::from_str(&json).map_err(|e| format!("settings json: {e}"))?;
    local.extend(
        from_react
            .into_iter()
            .filter(|(k, _)| !ROAMING_JSON_KEYS.contains(&k.as_str())),
    );

    let base = sync.settings_base();
    let (merged, apply) = merge_settings(&server, &local, base.as_ref());
    let (landed, applied) = if apply.is_empty() {
        (crate::settings_file::Map::new(), true)
    } else {
        apply_pulled_settings(&app, &sync, apply)
    };
    // The values that landed here join the base now, before the push. A push
    // that fails, loses to another device's push or never finishes would
    // otherwise leave them reading as changes made here, and the next round
    // would push them back over another device's newer ones. With no base yet
    // (first sync) there is nothing to add them to.
    if let (false, Some(mut base)) = (landed.is_empty(), base) {
        base.extend(landed);
        sync.set_settings_base(base);
    }

    if merged != server || (from_old && signed.is_some()) {
        let blob = serde_json::Value::Object(merged.clone()).to_string();
        // See the end of this block for what `false` means.
        if let Some(signed) = &signed {
            match signed.push_settings(&blob).await {
                Ok(true) => {}
                Ok(false) => {
                    sync.schedule_settings_sync();
                    return Ok(());
                }
                Err(e) => {
                    log::warn!(target: "sync", "settings push failed: {e}");
                    return Ok(());
                }
            }
        } else {
            let encrypted = crypto::encrypt(&umk, &blob, "settings")
                .map_err(|e| format!("encrypt settings: {e}"))?;
            // Compared against other devices' settings pushes, so it goes in the
            // shared frame (see `crate::clock`). It must also beat the blob it was
            // merged from when this clock reads behind that one.
            let updated_at = crate::clock::now_ms().max(server_ts + 1);
            let resp = match http
                .push_settings(crate::sync::client::SettingsPushRequest {
                    encrypted_blob: encrypted,
                    updated_at,
                    // The pulled blob's own stamp, so the server stores this
                    // push only over the blob it was merged from.
                    base_updated_at: Some(server_ts),
                })
                .await
            {
                Ok(r) => r,
                Err(e) => {
                    log::warn!(target: "sync", "settings push failed: {e}");
                    return Ok(());
                }
            };
            // Another device pushed between the pull and this push, and nothing
            // was stored. Merge again against its blob. The base keeps this PC's
            // changes counting, and already holds what the apply above gave it.
            if resp.winner == "server" {
                sync.schedule_settings_sync();
                return Ok(());
            }
        }
    }

    if applied {
        sync.set_settings_base(merged);
    }
    Ok(())
}

/// React refused values a round handed it: a layout, sort or theme this build
/// does not know, from a newer build. Their base goes back to this PC's value,
/// so the next round does not read that value as a change made here and push it
/// over the newer build's choice. `json` maps each refused key to this PC's
/// value, or null when it has none.
#[tauri::command]
pub async fn sync_settings_refused(json: String, state: State<'_, AppState>) -> Result<(), String> {
    let sync = sync_client(&state)?;
    let refused: crate::settings_file::Map =
        serde_json::from_str(&json).map_err(|e| format!("settings json: {e}"))?;
    let _one = sync.settings_lock.lock().await;
    // The base changes below, so a snapshot taken before this is stale too.
    let _next = SettingsRoundEnd(&sync);
    let Some(mut base) = sync.settings_base() else {
        return Ok(());
    };
    for (k, v) in refused {
        if is_unset(&v) {
            base.remove(&k);
        } else {
            base.insert(k, v);
        }
    }
    sync.set_settings_base(base);
    Ok(())
}

/// Moves the settings round on when a round ends, by whatever path.
struct SettingsRoundEnd<'a>(&'a SyncClient);

impl Drop for SettingsRoundEnd<'_> {
    fn drop(&mut self) {
        self.0.bump_settings_round();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The upload check used to count every image, and said some would not fit
    /// that take no storage at all.
    #[test]
    fn an_image_small_enough_for_its_item_takes_no_storage() {
        use base64::Engine;
        let url = |len: usize| {
            format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(vec![0; len]))
        };
        assert_eq!(image_upload_size(&url(65536), 65536), None);
        assert_eq!(image_upload_size(&url(65537), 65536), Some(65537 + 28));
        // An account that still syncs the old way uploads every image.
        assert_eq!(image_upload_size(&url(10), 0), Some(10 + 28));
    }

    /// A settings.json write that fails holds only the file's keys out of the
    /// base. React's values landed, and leaving them out made the next round
    /// read the replaced values as changes made here and push them back.
    #[test]
    fn a_failed_file_write_keeps_only_the_file_keys_out_of_the_base() {
        let map = |pairs: &[(&str, &str)]| -> crate::settings_file::Map {
            pairs.iter().map(|(k, v)| (k.to_string(), json!(v))).collect()
        };
        let file = map(&[("history_limit", "50")]);
        let rest = map(&[("key_a", "dark")]);
        assert_eq!(landed_values(file.clone(), rest.clone(), false), rest);
        let both = landed_values(file, rest, true);
        assert_eq!(both.len(), 2);
        assert_eq!(both.get("history_limit"), Some(&json!("50")));
    }

    #[test]
    fn a_snapshot_from_before_the_last_round_is_stale() {
        assert!(snapshot_is_current(3, 3));
        assert!(!snapshot_is_current(3, 4));
    }

    // `key_*` are placeholders: `merge_settings` treats every key outside
    // `NO_LONGER_ROAMING` alike.
    fn map(v: serde_json::Value) -> crate::settings_file::Map {
        v.as_object().expect("test maps are objects").clone()
    }

    /// With no base nothing counts as changed here: the account's values win,
    /// and this PC's values only fill keys the account does not have.
    #[test]
    fn the_first_sync_takes_the_account_values() {
        let server = map(json!({ "key_a": "dark", "key_d": true }));
        let local = map(json!({ "key_a": "light", "key_d": false, "key_b": "list" }));

        let (merged, apply) = merge_settings(&server, &local, None);

        assert_eq!(merged, map(json!({ "key_a": "dark", "key_d": true, "key_b": "list" })));
        assert_eq!(apply, map(json!({ "key_a": "dark", "key_d": true })));
    }

    /// `theme` is per device now. The blob keeps the account's value for older
    /// builds, but it is never applied here and this PC's choice never replaces it.
    #[test]
    fn the_theme_stays_in_the_blob_but_never_lands_here() {
        let base = map(json!({ "theme": "dark", "key_c": "newest" }));
        let server = map(json!({ "theme": "light", "key_c": "newest" }));
        let local = map(json!({ "theme": "dark", "key_c": "oldest" }));

        let (merged, apply) = merge_settings(&server, &local, Some(&base));

        assert_eq!(merged, map(json!({ "theme": "light", "key_c": "oldest" })));
        assert!(apply.is_empty());
    }

    #[test]
    fn only_keys_changed_here_are_pushed() {
        let base = map(json!({ "key_a": "dark", "key_c": "newest", "key_e": true }));
        let server = base.clone();
        let local = map(json!({ "key_a": "light", "key_c": "newest", "key_e": true }));

        let (merged, apply) = merge_settings(&server, &local, Some(&base));

        assert_eq!(merged, map(json!({ "key_a": "light", "key_c": "newest", "key_e": true })));
        assert!(apply.is_empty());
    }

    #[test]
    fn server_changes_apply_only_to_keys_not_changed_here() {
        let base = map(json!({ "key_a": "dark", "key_b": "tiles" }));
        let server = map(json!({ "key_a": "light", "key_b": "list" }));
        let local = map(json!({ "key_a": "dark", "key_b": "single" }));

        let (merged, apply) = merge_settings(&server, &local, Some(&base));

        assert_eq!(merged, map(json!({ "key_a": "light", "key_b": "single" })));
        assert_eq!(apply, map(json!({ "key_a": "light" })));
    }

    #[test]
    fn empty_values_are_never_pushed_or_applied() {
        let server = map(json!({
            "key_b": "", "label_names": "[]", "label_colors": "{}", "key_c": null, "key_a": "dark"
        }));
        let local = map(json!({
            "key_b": "tiles", "label_names": "[\"Work\"]", "label_colors": "{}", "key_c": "", "key_a": ""
        }));
        let base = map(json!({ "key_a": "light" }));

        for base in [None, Some(&base)] {
            let (merged, apply) = merge_settings(&server, &local, base);

            assert_eq!(
                merged,
                map(json!({ "key_b": "tiles", "label_names": "[\"Work\"]", "key_a": "dark" }))
            );
            assert_eq!(apply, map(json!({ "key_a": "dark" })));
        }
    }

    /// The last label deleted here: the empty list is not sent, and the
    /// account's old list must not come back while it still matches the base.
    /// A newer list from another PC still applies.
    #[test]
    fn a_value_emptied_here_is_not_put_back() {
        let base = map(json!({ "label_names": "[\"Work\"]" }));
        let local = map(json!({ "label_names": "[]" }));

        let (merged, apply) = merge_settings(&base, &local, Some(&base));
        assert_eq!(merged, base);
        assert!(apply.is_empty());

        let newer = map(json!({ "label_names": "[\"Home\"]" }));
        let (_, apply) = merge_settings(&newer, &local, Some(&base));
        assert_eq!(apply, newer);
    }

    /// localStorage wiped while the base survived: an absent key is not an
    /// emptied one, so the account's value comes back.
    #[test]
    fn an_absent_key_takes_the_account_value() {
        let base = map(json!({ "label_names": "[\"Work\"]", "key_a": "dark" }));
        let local = map(json!({}));

        let (merged, apply) = merge_settings(&base, &local, Some(&base));
        assert_eq!(merged, base);
        assert_eq!(apply, base);
    }

    #[test]
    fn keep_history_and_autosave_pass_through_and_never_apply() {
        let server = map(json!({ "keep_history": false, "autosave": false }));
        let local = map(json!({ "keep_history": true }));

        for base in [None, Some(&local)] {
            let (merged, apply) = merge_settings(&server, &local, base);

            assert_eq!(merged, server);
            assert!(apply.is_empty());
        }
        let (merged, _) = merge_settings(&crate::settings_file::Map::new(), &local, Some(&local));
        assert!(merged.is_empty(), "a per-device key never enters the blob from here");
    }

    /// The window, notification and clipboard-view keys are per device now:
    /// an older build's value stays in the blob and never lands here.
    #[test]
    fn device_keys_pass_through_and_never_apply() {
        for key in [
            "close_to_tray", "start_minimized", "notification", "notif_copy",
            "notif_paste", "layout", "sort", "paste_slots",
        ] {
            let server = map(json!({ key: "account" }));
            let local = map(json!({ key: "here" }));
            for base in [None, Some(&server)] {
                let (merged, apply) = merge_settings(&server, &local, base);
                assert_eq!(merged, server, "{key}");
                assert!(apply.is_empty(), "{key}");
            }
        }
    }

    /// A push the server refused because another PC stored a blob first, or one
    /// that failed (offline, an HTTP error). The round applied that PC's theme
    /// here and keeps the base it had, plus the applied values; the next round
    /// merges against the newer blob.
    /// This PC's layout still counts as its change, and the theme a third PC
    /// set meanwhile is taken rather than pushed over with the applied one.
    /// This checks the next merge given that base. That `sync_settings` writes
    /// the base before its push is not covered: it needs an `AppHandle` and a
    /// live push.
    #[test]
    fn a_refused_push_keeps_both_changes_on_the_next_round() {
        let base = map(json!({ "key_a": "light", "key_b": "tiles" }));
        let pulled = map(json!({ "key_a": "dark", "key_b": "tiles" }));
        let mut local = map(json!({ "key_a": "light", "key_b": "list" }));

        let (_, apply) = merge_settings(&pulled, &local, Some(&base));
        assert_eq!(apply, map(json!({ "key_a": "dark" })));
        local.extend(apply.clone());
        let mut kept = base.clone();
        kept.extend(apply);

        let stored = map(json!({ "key_a": "blue", "key_b": "tiles" }));
        let (merged, apply) = merge_settings(&stored, &local, Some(&kept));
        assert_eq!(merged, map(json!({ "key_a": "blue", "key_b": "list" })));
        assert_eq!(apply, map(json!({ "key_a": "blue" })));

        let (stale, _) = merge_settings(&stored, &local, Some(&base));
        assert_eq!(stale["key_a"], "dark", "the old base reads the applied theme as a change here");
    }

    #[test]
    fn nothing_changed_means_merged_equals_server() {
        let server = map(json!({ "key_a": "dark", "key_f": false, "keep_history": true }));
        let local = map(json!({ "key_a": "dark", "key_f": false }));
        let base = local.clone();

        let (merged, apply) = merge_settings(&server, &local, Some(&base));

        assert_eq!(merged, server);
        assert!(apply.is_empty());
    }
}
