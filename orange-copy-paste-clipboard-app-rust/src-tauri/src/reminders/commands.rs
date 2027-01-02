//! Tauri commands for reminders and for the popup that offers them.

use tauri::{Emitter, Manager, State};

use super::store::MAX_NOTE_CHARS;
use super::{links, PopupContent, Reminder, CHANGED_EVENT};
use crate::state::{AppState, LINK_POPUP_W};

const GONE: &str = "That reminder was deleted.";

fn clean_note(note: &str) -> Result<String, String> {
    let note = note.trim();
    if note.chars().count() > MAX_NOTE_CHARS {
        return Err(format!("Notes can be up to {MAX_NOTE_CHARS} characters. Shorten it and try again."));
    }
    Ok(note.to_string())
}

fn future(due_at: u64) -> Result<u64, String> {
    if due_at <= crate::clock::local_ms() {
        return Err("Pick a time that has not passed yet.".into());
    }
    Ok(due_at)
}

fn changed(app: &tauri::AppHandle) {
    let _ = app.emit(CHANGED_EVENT, ());
}

#[tauri::command]
pub fn reminders_list(state: State<'_, AppState>) -> Vec<Reminder> {
    state.reminders.lock().all()
}

#[tauri::command]
pub fn reminder_create(
    url: String,
    note: String,
    due_at: u64,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<Reminder, String> {
    let url = links::parse(&url).ok_or("Paste a full link, starting with https://.")?;
    let (note, due_at) = (clean_note(&note)?, future(due_at)?);
    let reminder = state
        .reminders
        .lock()
        .add(url.to_string(), note, due_at, crate::clock::local_ms());
    changed(&app);
    Ok(reminder)
}

/// Change the note, the time or both. A new time sets it to come due again.
#[tauri::command]
pub fn reminder_update(
    id: String,
    note: Option<String>,
    due_at: Option<u64>,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<Reminder, String> {
    let note = note.as_deref().map(clean_note).transpose()?;
    let current = state.reminders.lock().find(&id).map(|r| r.due_at);
    // Editing the note of one already due sends its old time back with it.
    let due_at = match due_at {
        Some(t) if Some(t) != current => Some(future(t)?),
        _ => None,
    };
    let reminder = state.reminders.lock().update(&id, note, due_at).ok_or(GONE)?;
    changed(&app);
    Ok(reminder)
}

#[tauri::command]
pub fn reminder_finish(
    id: String,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.reminders.lock().finish(&id, crate::clock::local_ms()).ok_or(GONE)?;
    changed(&app);
    Ok(())
}

#[tauri::command]
pub fn reminder_delete(id: String, app: tauri::AppHandle, state: State<'_, AppState>) {
    if state.reminders.lock().delete(&id) {
        changed(&app);
    }
}

/// Open the link in the browser. Opening one that is due is what it was for,
/// so that finishes it. Looking at one early does not.
#[tauri::command]
pub fn reminder_open(
    id: String,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let (url, due) = {
        let reminders = state.reminders.lock();
        let r = reminders.find(&id).ok_or(GONE)?;
        (r.url.clone(), r.fired_at.is_some() && r.done_at.is_none())
    };
    crate::clipboard::commands::open_external_url(url).map_err(|e| {
        log::warn!(target: "reminders", "open: {e}");
        "Could not open the link in your browser.".to_string()
    })?;
    if due {
        state.reminders.lock().finish(&id, crate::clock::local_ms());
        changed(&app);
    }
    Ok(())
}

/// What the popup should draw. Read when it is told to, and when it loads.
#[tauri::command]
pub fn link_popup_content(state: State<'_, AppState>) -> Option<PopupContent> {
    state.link_popup.lock().current().cloned()
}

/// Size the popup to what it drew, put it at the bottom center of the screen and show it. Called
/// again whenever its height changes.
#[tauri::command]
pub fn present_link_popup(height: f64, app: tauri::AppHandle, state: State<'_, AppState>) {
    let anchor = {
        let popup = state.link_popup.lock();
        // Closed while it was drawing.
        if popup.current().is_none() {
            return;
        }
        popup.anchor
    };
    if let Some(win) = app.get_webview_window("link-popup") {
        crate::runtime::popup_windows::show_at_bottom_center(&win, anchor, LINK_POPUP_W, height);
    }
}

#[tauri::command]
pub fn close_link_popup(app: tauri::AppHandle) {
    super::close_popup(&app);
}
