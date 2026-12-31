//! Reminders - links to come back to at a chosen time, each with a note.
//!
//! Copying a link to a post or a video offers one (`offer`), in a small popup
//! at the bottom right that never takes the keyboard. When its time comes
//! (`start_sweep`) the same popup brings it back. Both are the `link-popup`
//! window, which shows one thing at a time: see [`LinkPopup`].
//!
//! On this device only. Nothing here goes through sync.

pub mod commands;
pub mod links;
pub mod store;

pub use store::{Reminder, ReminderStore};

use std::collections::VecDeque;
use std::sync::atomic::Ordering;
use std::time::Duration;

use serde::Serialize;
use tauri::{Emitter, Manager};

use crate::clipboard::history::{ClipboardEntry, EntryKind};
use crate::notifications::{Cue, Notification, NotificationKind};
use crate::state::AppState;

/// Emitted after any change to the reminders, for the screens to read again.
pub const CHANGED_EVENT: &str = "reminders:changed";
/// Tells the popup window to read [`LinkPopup::current`].
const POPUP_EVENT: &str = "reminders:popup";
/// The setting that turns the offer off. Reminders already made still arrive.
pub const OFFER_SETTING: &str = "link_reminders";

/// Linux has no popup of ours in the corner (`runtime/popup_windows.rs` says
/// why), so there is no offer there and a due reminder is a desktop
/// notification.
pub const HAS_POPUP: bool = cfg!(not(target_os = "linux"));

const SWEEP_EVERY: Duration = Duration::from_secs(5);
/// What came due while the app was closed is told once the windows are up. On
/// Linux that is after the quiet the notification centre keeps at launch, which
/// would swallow it.
const FIRST_SWEEP: Duration = Duration::from_secs(if HAS_POPUP { 5 } else { 21 });

/// What the popup is showing.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "mode", rename_all = "camelCase")]
pub enum PopupContent {
    /// A link was just copied. Goes away by itself.
    Offer { url: String, site: String },
    /// A reminder's time has come. Stays until it is answered.
    Due { reminder: Reminder },
}

/// The popup's one place on screen, and the reminders waiting for it.
#[derive(Debug, Default)]
pub struct LinkPopup {
    current: Option<PopupContent>,
    waiting: VecDeque<String>,
    /// Where the cursor was when it opened, which picks its monitor. Kept so a
    /// resize does not move the popup to another one.
    pub anchor: (i32, i32),
}

impl LinkPopup {
    pub fn current(&self) -> Option<&PopupContent> {
        self.current.as_ref()
    }

    /// A copy just now is what the user is doing, so it goes in front. A due
    /// reminder it covers comes back when the offer closes.
    fn offer(&mut self, url: String, site: String) {
        if let Some(PopupContent::Due { reminder }) = &self.current {
            self.waiting.push_front(reminder.id.clone());
        }
        self.current = Some(PopupContent::Offer { url, site });
    }

    /// Queue due reminders. An offer on screen may have a note half typed into
    /// it, so nothing here replaces what is showing.
    fn due(&mut self, ids: impl IntoIterator<Item = String>) {
        self.waiting.extend(ids);
    }

    /// Move on to the next waiting reminder that is still unanswered.
    fn next(&mut self, reminders: &ReminderStore) -> bool {
        self.current = None;
        while let Some(id) = self.waiting.pop_front() {
            if let Some(r) = reminders.find(&id).filter(|r| r.fired_at.is_some() && r.done_at.is_none()) {
                self.current = Some(PopupContent::Due { reminder: r.clone() });
                return true;
            }
        }
        false
    }
}

/// The link in this copy, if it should get the offer. A secret never does.
pub fn link_to_offer(app: &tauri::AppHandle, entry: &ClipboardEntry) -> Option<String> {
    let state = app.state::<AppState>();
    if !HAS_POPUP
        || !state.link_reminders.load(Ordering::Relaxed)
        || entry.kind != EntryKind::Text
        || entry.is_secret()
    {
        return None;
    }
    let url = links::offered(&entry.content)?;
    let waiting = state.reminders.lock().is_waiting(&url);
    (!waiting).then_some(url)
}

/// Offer a reminder for a link that was just copied.
pub fn offer(app: &tauri::AppHandle, url: String) {
    let site = links::site_name(&url);
    app.state::<AppState>().link_popup.lock().offer(url, site);
    announce_popup(app);
}

/// Have the popup window draw what is current. It shows itself once it has
/// (`commands::present_link_popup`), so it never appears with the last one in it.
fn announce_popup(app: &tauri::AppHandle) {
    app.state::<AppState>().link_popup.lock().anchor = crate::runtime::platform::cursor_pos();
    let _ = app.emit_to("link-popup", POPUP_EVENT, ());
}

/// Close what the popup shows and bring up the next due reminder, if any.
pub fn close_popup(app: &tauri::AppHandle) {
    let state = app.state::<AppState>();
    // Reminders before the popup, the order everything here takes them in.
    let more = {
        let reminders = state.reminders.lock();
        state.link_popup.lock().next(&reminders)
    };
    if more {
        announce_popup(app);
    } else {
        crate::runtime::popup_windows::hide_popup(app, "link-popup");
    }
}

/// Watch the clock for reminders coming due.
pub fn start_sweep(app: &tauri::AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(FIRST_SWEEP);
        loop {
            sweep(&app);
            std::thread::sleep(SWEEP_EVERY);
        }
    });
}

fn sweep(app: &tauri::AppHandle) {
    let state = app.state::<AppState>();
    let (due, encrypted) = {
        let mut reminders = state.reminders.lock();
        (reminders.take_due(crate::clock::local_ms()), reminders.encrypted())
    };
    if due.is_empty() {
        return;
    }
    for r in &due {
        let row = feed_row(r, encrypted);
        if HAS_POPUP {
            // The popup is the alert, so the row comes without a second one.
            crate::notifications::raise_rolling_quiet(app, row);
        } else {
            crate::notifications::raise(app, row);
        }
    }
    let _ = app.emit(CHANGED_EVENT, ());
    if !HAS_POPUP {
        return;
    }
    crate::notifications::cue(app, Cue::Arrived);
    let idle = {
        let mut popup = state.link_popup.lock();
        popup.due(due.into_iter().map(|r| r.id));
        popup.current().is_none()
    };
    if idle {
        close_popup(app);
    }
}

/// The row a due reminder leaves in the notification centre. That table is not
/// encrypted, so the note stays out of it when the reminders are.
fn feed_row(r: &Reminder, encrypted: bool) -> Notification {
    let body = if encrypted { "" } else { r.note.as_str() };
    Notification::new(
        // A reminder put off and due again is news again.
        format!("reminder:{}:{}", r.id, r.due_at),
        NotificationKind::Reminder,
        format!("Reminder: {} link", r.site),
    )
    .with_body(body)
    .with_data("reminder_id", r.id.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn due_store(n: u64) -> (ReminderStore, Vec<String>) {
        let mut s = ReminderStore::new();
        for i in 1..=n {
            s.add(format!("https://youtu.be/{i}"), String::new(), i, 0);
        }
        let ids = s.take_due(n).into_iter().map(|r| r.id).collect();
        (s, ids)
    }

    fn shown(p: &LinkPopup) -> Option<&str> {
        match p.current() {
            Some(PopupContent::Due { reminder }) => Some(&reminder.id),
            _ => None,
        }
    }

    #[test]
    fn due_reminders_take_turns_and_answered_ones_are_passed_over() {
        let (mut s, ids) = due_store(3);
        let mut p = LinkPopup::default();
        p.due(ids.clone());
        assert!(p.next(&s));
        assert_eq!(shown(&p), Some(ids[0].as_str()));
        // The second was finished on the Reminders screen meanwhile.
        s.finish(&ids[1], 5);
        assert!(p.next(&s));
        assert_eq!(shown(&p), Some(ids[2].as_str()));
        assert!(!p.next(&s));
        assert_eq!(p.current(), None);
    }

    #[test]
    fn an_offer_covers_a_due_reminder_and_gives_it_back() {
        let (s, ids) = due_store(1);
        let mut p = LinkPopup::default();
        p.due(ids.clone());
        p.next(&s);
        p.offer("https://youtu.be/9".into(), "YouTube".into());
        assert_eq!(shown(&p), None);
        assert!(p.next(&s));
        assert_eq!(shown(&p), Some(ids[0].as_str()));
    }

    #[test]
    fn the_feed_leaves_the_note_out_when_reminders_are_encrypted() {
        let mut s = ReminderStore::new();
        let r = s.add("https://youtu.be/1".into(), "private".into(), 1, 0);
        assert_eq!(feed_row(&r, false).body, "private");
        assert_eq!(feed_row(&r, true).body, "");
    }
}
