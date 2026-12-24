//! Tauri commands for the notification centre.
//!
//! Everything that mutates the store goes through [`commit`], which persists,
//! emits `notifications:changed`, and lets the caller stay a one-liner. The
//! frontend never writes to the feed directly - it asks for the list, acts on a
//! row, and re-reads.


use tauri::{Emitter, Manager, State};

use crate::notifications::store::ANNOUNCEMENT_PREFIX;
use crate::notifications::{Notification, NotificationKind};
use crate::state::AppState;

/// Emitted whenever the feed changes, so the sidebar badge and an open popout
/// re-read together rather than drifting apart.
const CHANGED_EVENT: &str = "notifications:changed";

/// Mark the store dirty and tell the UI, but only when something really moved.
///
/// `changed` comes from the store methods, which return false for a no-op.
/// Reconcile runs on every reconnect, so without that guard a user sitting on
/// an unchanged feed would get a write and a re-render every time the socket
/// came back.
pub(crate) fn commit(app: &tauri::AppHandle, changed: bool) {
    if !changed {
        return;
    }
    let _ = app.emit(CHANGED_EVENT, ());
}

/// The whole feed, newest first.
#[tauri::command]
pub fn notifications_list(state: State<'_, AppState>) -> Vec<Notification> {
    state.notifications.lock().all().to_vec()
}

#[tauri::command]
pub fn notifications_mark_read(app: tauri::AppHandle, ids: Vec<String>) {
    let changed = app.state::<AppState>().notifications.lock().mark_read(&ids);
    commit(&app, changed);
}

#[tauri::command]
pub fn notifications_mark_all_read(app: tauri::AppHandle) {
    let changed = app.state::<AppState>().notifications.lock().mark_all_read();
    commit(&app, changed);
}

#[tauri::command]
pub fn notifications_dismiss(app: tauri::AppHandle, id: String) {
    let changed = app.state::<AppState>().notifications.lock().dismiss(&id);
    commit(&app, changed);
}

/// Clear everything already read, leaving unread items in place.
#[tauri::command]
pub fn notifications_clear_read(app: tauri::AppHandle) {
    let changed = app.state::<AppState>().notifications.lock().clear_read();
    commit(&app, changed);
}

/// The picture of a notice, as a data URL.
#[tauri::command]
pub async fn notifications_image(app: tauri::AppHandle, id: String) -> Result<String, String> {
    use base64::Engine;
    let (sync, mime) = {
        let state = app.state::<AppState>();
        let sync = state.sync_client.lock().clone();
        let mime = state.notifications.lock().all().iter().find(|n| n.id == id).and_then(|n| n.data.get("image").cloned());
        (sync, mime)
    };
    let http = sync.and_then(|s| s.http()).ok_or("Not signed in.")?;
    let mime = mime
        .filter(|m| matches!(m.as_str(), "image/png" | "image/jpeg" | "image/webp"))
        .ok_or("This notice has no picture.")?;
    let bytes = http.announcement_image(id.trim_start_matches(ANNOUNCEMENT_PREFIX)).await?;
    Ok(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

/// Bring the feed in line with the server.
///
/// Two sources, both of which only the server can answer for: announcements it
/// wrote (see [`crate::sync::SyncClient::pull_announcements`]) and the current
/// state of this user's invites.
///
/// Invites are the server's record, not ours: one can be accepted on a phone,
/// revoked by the sender, or expire while this device was closed. So rather
/// than trusting what was stored, every refresh re-reads the list and retires
/// the rows that are no longer pending. Signed out, this is a no-op - the feed
/// stays as the last sign-in left it instead of being emptied by a network
/// state.
#[tauri::command]
pub async fn notifications_refresh(app: tauri::AppHandle) -> Result<(), String> {
    let sync = {
        let state = app.state::<AppState>();
        let client = state.sync_client.lock().clone();
        match client {
            Some(client) => client,
            None => return Ok(()),
        }
    };
    let Some(http) = sync.http() else { return Ok(()) };
    // Announcements first: they raise their own rows and are independent of the
    // invite reconcile below, so a failure there should not cost the user a
    // message from the server.
    sync.pull_announcements().await;
    let invites = http.list_invites().await?;
    let mut changed = false;
    {
        let state = app.state::<AppState>();
        let mut store = state.notifications.lock();
        for invite in &invites.received {
            let id = format!("invite:{}", invite.id);
            match invite.status.as_str() {
                "pending" => {
                    let mut n = Notification::new(
                        id,
                        NotificationKind::GroupInvite,
                        format!(
                            "{} invited you to \"{}\"",
                            invite.inviter_name, invite.group_name
                        ),
                    )
                    .with_body(format!(
                        "Join to get what is shared in \"{}\", or decline to clear this.",
                        invite.group_name
                    ))
                    .with_data("invite_id", invite.id.clone())
                    .with_data("group_id", invite.group_id.clone())
                    .with_data("group_name", invite.group_name.clone());
                    // Invites arrive with the server's own timestamp, so a
                    // catch-up after days offline files them under the day they
                    // were sent rather than bunching them all under "Today".
                    n.created_at = invite.created_at;
                    changed |= store.upsert(n);
                }
                // Answered or withdrawn: keep the row as history if we already
                // showed it, and never introduce one for an invite the user was
                // never told about.
                other => {
                    let outcome = match other {
                        "accepted" => "Joined",
                        "declined" => "Declined",
                        _ => "No longer available",
                    };
                    changed |= store.resolve(&id, outcome);
                }
            }
        }
    }
    commit(&app, changed);
    Ok(())
}
