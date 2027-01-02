use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use parking_lot::Mutex;
use serde::Serialize;
use tauri::{Emitter, Manager};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

use crate::clipboard::commands::read_bool_setting;

use crate::clipboard::commands::{read_clipboard_capture, Capture};
use crate::{
    clipboard::history::{Captured, ClipboardEntry, ClipboardHistory},
    runtime::platform,
    state::{
        CopyPopupPayload, PasteLayout, PastePopupPayload, PopupLayout, COPY_POPUP_H, COPY_POPUP_W,
        PASTE_HISTORY_CAP,
    },
};

// ── Configuration ──────────────────────────────────────────────────
//
// Each popup has a shortcut the user can change and an on/off switch, both
// per device in `settings.json`. They mean different things for the two:
//
// - Copy popup off: the shortcut stays registered and still saves the
//   selection to history; only the confirmation popup is skipped.
// - Paste popup off: the shortcut is unregistered, so the combo reaches
//   whatever app is focused, and `--trigger paste` does nothing.

const COPY_ENABLED_KEY: &str = "copy_popup";
const PASTE_ENABLED_KEY: &str = "paste_popup";
const COPY_SHORTCUT_KEY: &str = "copy_shortcut";
const PASTE_SHORTCUT_KEY: &str = "paste_shortcut";

/// The primary modifier: `Cmd` on macOS, where Ctrl+Shift+C is nobody's copy
/// key and Cmd is what every other shortcut in the app uses, and `Ctrl`
/// everywhere else.
fn primary_modifier() -> Modifiers {
    if cfg!(target_os = "macos") {
        Modifiers::SUPER
    } else {
        Modifiers::CONTROL
    }
}

/// A fresh install's popup shortcut: primary modifier + Shift + `code`.
fn default_shortcut(code: Code) -> Shortcut {
    Shortcut::new(Some(primary_modifier() | Modifiers::SHIFT), code)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Popup {
    Copy,
    Paste,
}

impl Popup {
    fn parse(name: &str) -> Result<Self, String> {
        match name {
            "copy" => Ok(Self::Copy),
            "paste" => Ok(Self::Paste),
            other => Err(format!("Unknown popup: {other}")),
        }
    }

    fn other(self) -> Self {
        match self {
            Self::Copy => Self::Paste,
            Self::Paste => Self::Copy,
        }
    }

    fn default_shortcut(self) -> Shortcut {
        match self {
            Self::Copy => default_shortcut(Code::KeyC),
            Self::Paste => default_shortcut(Code::KeyV),
        }
    }

    fn enabled_key(self) -> &'static str {
        match self {
            Self::Copy => COPY_ENABLED_KEY,
            Self::Paste => PASTE_ENABLED_KEY,
        }
    }

    fn shortcut_key(self) -> &'static str {
        match self {
            Self::Copy => COPY_SHORTCUT_KEY,
            Self::Paste => PASTE_SHORTCUT_KEY,
        }
    }

    /// How an error message names this popup's shortcut.
    fn noun(self) -> &'static str {
        match self {
            Self::Copy => "copy shortcut",
            Self::Paste => "quick paste shortcut",
        }
    }
}

/// What is configured, and what is registered with the OS right now.
struct Bindings {
    copy: Shortcut,
    paste: Shortcut,
    registered: Vec<Shortcut>,
    /// Set while the Settings screen records a new combo: a registered
    /// shortcut is taken by the OS before the webview sees the keys, so
    /// recording the current combo (or the other popup's) would fire a popup.
    paused: bool,
}

impl Bindings {
    fn shortcut(&self, popup: Popup) -> Shortcut {
        match popup {
            Popup::Copy => self.copy,
            Popup::Paste => self.paste,
        }
    }

    fn set_shortcut(&mut self, popup: Popup, shortcut: Shortcut) {
        match popup {
            Popup::Copy => self.copy = shortcut,
            Popup::Paste => self.paste = shortcut,
        }
    }
}

/// Managed state. The on/off flags are atomics outside the lock: the hotkey
/// handlers run on the main thread, and registering a shortcut waits on the
/// main thread while holding `bindings`, so a handler must never take it.
pub(crate) struct HotkeyState {
    copy_enabled: AtomicBool,
    paste_enabled: AtomicBool,
    bindings: Mutex<Bindings>,
}

impl HotkeyState {
    fn enabled(&self, popup: Popup) -> &AtomicBool {
        match popup {
            Popup::Copy => &self.copy_enabled,
            Popup::Paste => &self.paste_enabled,
        }
    }
}

/// One popup's settings as the Settings and Shortcuts screens show them.
/// Mirrored by `PopupHotkey` in `src/types.ts`.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PopupHotkey {
    enabled: bool,
    /// Key labels in display order, for example `["Ctrl", "Shift", "C"]`.
    keys: Vec<String>,
    is_default: bool,
}

/// Mirrored by `HotkeysConfig` in `src/types.ts`.
#[derive(Clone, Serialize)]
pub struct HotkeysConfig {
    copy: PopupHotkey,
    paste: PopupHotkey,
}

fn snapshot(state: &HotkeyState, bindings: &Bindings) -> HotkeysConfig {
    let one = |popup: Popup| {
        let shortcut = bindings.shortcut(popup);
        PopupHotkey {
            enabled: state.enabled(popup).load(Ordering::Relaxed),
            keys: key_labels(&shortcut),
            is_default: shortcut.id() == popup.default_shortcut().id(),
        }
    };
    HotkeysConfig {
        copy: one(Popup::Copy),
        paste: one(Popup::Paste),
    }
}

/// Key labels for `shortcut`, primary modifier first so the defaults read
/// `Ctrl+Shift+C` and `Cmd+Shift+C` as they always have.
fn key_labels(shortcut: &Shortcut) -> Vec<String> {
    let mac = cfg!(target_os = "macos");
    let mods = shortcut.mods;
    let mut out: Vec<String> = Vec::new();
    let order: [(Modifiers, &str); 4] = if mac {
        [
            (Modifiers::SUPER, "Cmd"),
            (Modifiers::CONTROL, "Ctrl"),
            (Modifiers::ALT, "Option"),
            (Modifiers::SHIFT, "Shift"),
        ]
    } else {
        [
            (Modifiers::CONTROL, "Ctrl"),
            (Modifiers::SUPER, "Win"),
            (Modifiers::ALT, "Alt"),
            (Modifiers::SHIFT, "Shift"),
        ]
    };
    for (m, label) in order {
        if mods.contains(m) {
            out.push(label.to_string());
        }
    }
    out.push(key_label(shortcut.key));
    out
}

fn key_label(code: Code) -> String {
    let symbol = match code {
        Code::Backquote => "`",
        Code::Minus => "-",
        Code::Equal => "=",
        Code::BracketLeft => "[",
        Code::BracketRight => "]",
        Code::Backslash => "\\",
        Code::Semicolon => ";",
        Code::Quote => "'",
        Code::Comma => ",",
        Code::Period => ".",
        Code::Slash => "/",
        _ => "",
    };
    if !symbol.is_empty() {
        return symbol.to_string();
    }
    let name = code.to_string();
    for prefix in ["Key", "Digit", "Arrow"] {
        if let Some(rest) = name.strip_prefix(prefix) {
            return rest.to_string();
        }
    }
    name
}

fn label(shortcut: &Shortcut) -> String {
    key_labels(shortcut).join("+")
}

/// Reject a combo that would break typing or fight the app's own keystrokes.
fn validate(popup: Popup, shortcut: &Shortcut, bindings: &Bindings) -> Result<(), String> {
    if !shortcut
        .mods
        .intersects(Modifiers::CONTROL | Modifiers::ALT | Modifiers::SUPER)
    {
        return Err(if cfg!(target_os = "macos") {
            "A shortcut needs Cmd, Ctrl or Option.".to_string()
        } else {
            "A shortcut needs Ctrl, Alt or Win.".to_string()
        });
    }
    // The copy popup works by sending primary+C itself, so taking one of the
    // system's own clipboard keys would loop, and would block it everywhere.
    if shortcut.mods == primary_modifier()
        && matches!(shortcut.key, Code::KeyC | Code::KeyV | Code::KeyX)
    {
        return Err(format!(
            "{} is your system's copy, cut or paste key.",
            label(shortcut)
        ));
    }
    if bindings.shortcut(popup.other()).id() == shortcut.id() {
        return Err(format!(
            "{} is already the {}.",
            label(shortcut),
            popup.other().noun()
        ));
    }
    Ok(())
}

/// Bring the OS registrations in line with `bindings` and the on/off flags.
/// On failure, names the popup whose shortcut could not be registered;
/// whatever registered before it stays registered.
fn sync_registrations(
    app: &tauri::AppHandle,
    state: &HotkeyState,
    bindings: &mut Bindings,
) -> Result<(), (Popup, String)> {
    let gs = app.global_shortcut();
    for shortcut in bindings.registered.drain(..) {
        let _ = gs.unregister(shortcut);
    }
    if bindings.paused {
        return Ok(());
    }
    // The copy shortcut stays registered with its popup off: it still saves
    // the selection, just without the confirmation.
    let mut wanted = vec![(Popup::Copy, bindings.copy)];
    if state.paste_enabled.load(Ordering::Relaxed) {
        wanted.push((Popup::Paste, bindings.paste));
    }
    for (popup, shortcut) in wanted {
        let registered = gs.on_shortcut(shortcut, move |app, _sc, event| {
            if event.state() == ShortcutState::Pressed {
                match popup {
                    Popup::Copy => trigger_copy_popup(app),
                    Popup::Paste => trigger_paste_popup(app),
                }
            }
        });
        match registered {
            Ok(()) => bindings.registered.push(shortcut),
            Err(e) => {
                log::warn!(target: "hotkeys", "could not register {}: {e}", label(&shortcut));
                return Err((
                    popup,
                    format!("{} is taken by another app. Pick another.", label(&shortcut)),
                ));
            }
        }
    }
    Ok(())
}

fn copy_popup_enabled(app: &tauri::AppHandle) -> bool {
    app.try_state::<HotkeyState>()
        .map(|s| s.copy_enabled.load(Ordering::Relaxed))
        .unwrap_or(true)
}

fn paste_popup_enabled(app: &tauri::AppHandle) -> bool {
    app.try_state::<HotkeyState>()
        .map(|s| s.paste_enabled.load(Ordering::Relaxed))
        .unwrap_or(true)
}

fn changed(app: &tauri::AppHandle, state: &HotkeyState, bindings: &Bindings) -> HotkeysConfig {
    let config = snapshot(state, bindings);
    let _ = app.emit("hotkeys:changed", &config);
    config
}

// ── Commands ───────────────────────────────────────────────────────

/// The managed state, or an error for a call that lands before startup has
/// registered the shortcuts (the splash window can ask that early).
fn hotkey_state(app: &tauri::AppHandle) -> Result<tauri::State<'_, HotkeyState>, String> {
    app.try_state::<HotkeyState>()
        .ok_or_else(|| "Shortcuts are not ready yet.".to_string())
}

/// The current popup switches and shortcuts.
#[tauri::command]
pub async fn hotkeys_get(app: tauri::AppHandle) -> Result<HotkeysConfig, String> {
    let state = hotkey_state(&app)?;
    let bindings = state.bindings.lock();
    Ok(snapshot(&state, &bindings))
}

/// Set `popup`'s shortcut (`"copy"` or `"paste"`) to `shortcut`, an
/// accelerator such as `Ctrl+Shift+KeyK`, or back to the default when it is
/// `None`. Ends a pause. The old shortcut stays if the new one is refused or
/// another app holds it.
#[tauri::command]
pub async fn hotkeys_set_shortcut(
    popup: String,
    shortcut: Option<String>,
    app: tauri::AppHandle,
) -> Result<HotkeysConfig, String> {
    let popup = Popup::parse(&popup)?;
    let next = match shortcut {
        Some(s) => s
            .parse::<Shortcut>()
            .map_err(|_| "That key can't be used in a shortcut.".to_string())?,
        None => popup.default_shortcut(),
    };
    let state = hotkey_state(&app)?;
    let mut bindings = state.bindings.lock();
    validate(popup, &next, &bindings)?;

    let previous = bindings.shortcut(popup);
    bindings.set_shortcut(popup, next);
    bindings.paused = false;
    if let Err((_, message)) = sync_registrations(&app, &state, &mut bindings) {
        bindings.set_shortcut(popup, previous);
        let _ = sync_registrations(&app, &state, &mut bindings);
        return Err(message);
    }

    let is_default = next.id() == popup.default_shortcut().id();
    crate::sync::commands::update_settings(&app, |m| {
        if is_default {
            m.remove(popup.shortcut_key());
        } else {
            m.insert(popup.shortcut_key().into(), next.to_string().into());
        }
    });
    Ok(changed(&app, &state, &bindings))
}

/// Turn `popup`'s popup on or off.
#[tauri::command]
pub async fn hotkeys_set_popup_enabled(
    popup: String,
    enabled: bool,
    app: tauri::AppHandle,
) -> Result<HotkeysConfig, String> {
    let popup = Popup::parse(&popup)?;
    let state = hotkey_state(&app)?;
    let mut bindings = state.bindings.lock();
    let flag = state.enabled(popup);
    let previous = flag.swap(enabled, Ordering::Relaxed);
    if popup == Popup::Paste {
        if let Err((_, message)) = sync_registrations(&app, &state, &mut bindings) {
            flag.store(previous, Ordering::Relaxed);
            let _ = sync_registrations(&app, &state, &mut bindings);
            return Err(message);
        }
    }
    crate::sync::commands::update_settings(&app, |m| {
        m.insert(popup.enabled_key().into(), enabled.into());
    });
    Ok(changed(&app, &state, &bindings))
}

/// Release both shortcuts while a new combo is recorded (`paused: true`), or
/// take them back (`false`).
#[tauri::command]
pub async fn hotkeys_pause(paused: bool, app: tauri::AppHandle) -> Result<(), String> {
    let state = hotkey_state(&app)?;
    let mut bindings = state.bindings.lock();
    if bindings.paused == paused {
        return Ok(());
    }
    bindings.paused = paused;
    sync_registrations(&app, &state, &mut bindings).map_err(|(_, message)| message)
}

fn toggle_popup_if_visible(app: &tauri::AppHandle, label: &str) -> bool {
    if let Some(win) = app.get_webview_window(label) {
        if win.is_visible().unwrap_or(false) {
            let _ = win.hide();
            return true;
        }
    }

    false
}

/// The layout picked for a popup, or the default for a saved one that is no longer
/// offered. Defaults mirror `DEFAULT_LAYOUTS` in
/// `src/popupLayouts.ts`.
fn popup_layout<L: serde::de::DeserializeOwned>(app: &tauri::AppHandle, key: &str, default: L) -> L {
    crate::clipboard::commands::get_setting(key.to_string(), app.clone())
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or(default)
}

/// Whether the popups can be used from the keyboard. Off, keys only search and close.
fn popup_keys(app: &tauri::AppHandle) -> bool {
    crate::clipboard::commands::read_bool_setting(app, "popup_keys", true)
}

fn show_copy_popup(app: &tauri::AppHandle, entry: &ClipboardEntry) {
    if let Some(win) = app.get_webview_window("copy-popup") {
        // Anchor it now, but leave it hidden: the popup resizes to its content
        // and then calls `present_copy_popup` once rendered, so it appears
        // already populated and correctly sized rather than visibly updating.
        crate::runtime::popup_windows::place_popup_for_show(
            &win,
            COPY_POPUP_W as i32,
            COPY_POPUP_H as i32,
        );
        // Groups this entry is already in (empty for a fresh capture; non-empty
        // only when the copy deduped onto an existing, already-shared entry).
        let shares = {
            let state = app.state::<crate::state::app_state::AppState>();
            let guard = state.sync_client.lock();
            guard
                .as_ref()
                .and_then(|s| s.entry_shares().get(&format!("clipboard:{}", entry.id)).cloned())
                .unwrap_or_default()
        };
        let payload = CopyPopupPayload {
            id: entry.id.clone(),
            kind: entry.kind.label().to_string(),
            // A secret's text never goes to a window unasked.
            content: if entry.is_secret() { String::new() } else { entry.content.clone() },
            pinned: entry.pinned,
            labels: entry.labels.clone(),
            shares,
            secret: entry.is_secret().then(|| crate::clipboard::secret::hint_for(entry)),
            name: entry.name.clone(),
            layout: popup_layout(app, "copy_popup_layout", PopupLayout::Tiles),
            keys: popup_keys(app),
        };
        let _ = win.emit("clipboard:copied", &payload);
    }
}

/// Load the popup switches and shortcuts from `settings.json` and register
/// the shortcuts. A saved shortcut that is invalid, or that another app has
/// taken since, falls back to the default for this launch; the saved value is
/// left alone, so it is tried again next launch.
pub(crate) fn register_global_shortcuts(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let handle = app.handle();
    let saved = |popup: Popup| -> Option<Shortcut> {
        crate::clipboard::commands::get_setting(popup.shortcut_key().into(), handle.clone())?
            .as_str()?
            .parse()
            .ok()
    };
    let state = HotkeyState {
        copy_enabled: AtomicBool::new(read_bool_setting(handle, COPY_ENABLED_KEY, true)),
        paste_enabled: AtomicBool::new(read_bool_setting(handle, PASTE_ENABLED_KEY, true)),
        bindings: Mutex::new(Bindings {
            copy: Popup::Copy.default_shortcut(),
            paste: Popup::Paste.default_shortcut(),
            registered: Vec::new(),
            paused: false,
        }),
    };
    {
        let mut bindings = state.bindings.lock();
        for popup in [Popup::Copy, Popup::Paste] {
            if let Some(shortcut) = saved(popup) {
                if validate(popup, &shortcut, &bindings).is_ok() {
                    bindings.set_shortcut(popup, shortcut);
                }
            }
        }
        // At most one retry per popup: after both are back on the defaults, a
        // failure is the one a fresh install would hit, and it is returned.
        let mut attempts = 0;
        while let Err((popup, message)) = sync_registrations(handle, &state, &mut bindings) {
            attempts += 1;
            if attempts > 2 || bindings.shortcut(popup).id() == popup.default_shortcut().id() {
                return Err(message.into());
            }
            crate::health::note("saved shortcut not registered, using the default", &message);
            bindings.set_shortcut(popup, popup.default_shortcut());
        }
    }
    app.manage(state);
    Ok(())
}

fn handle_copy_shortcut(
    app: tauri::AppHandle,
    history: Arc<Mutex<ClipboardHistory>>,
    suppress: Arc<AtomicBool>,
) {
    if toggle_popup_if_visible(&app, "copy-popup") {
        return;
    }

    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(120));

        // Tell the clipboard watcher to skip the next detected change so it
        // doesn't race with us to push the same entry.
        suppress.store(true, Ordering::Relaxed);
        platform::simulate_copy();

        std::thread::sleep(std::time::Duration::from_millis(120));

        let entry = match read_clipboard_capture() {
            Capture::Entry(entry) => entry,
            Capture::TooLarge { what, bytes } => {
                // No entry to confirm, so the copy popup would have nothing to
                // show; the notification carries the news instead.
                crate::clipboard::commands::notify_capture_too_large(&app, what, bytes);
                return;
            }
            Capture::Nothing => return,
        };
        // A selection copied out of a password manager carries its hint here
        // too, and the watcher is suppressed for this write.
        let Some(entry) = crate::clipboard::secret::apply_password_manager_hint(&app, entry) else {
            return;
        };

        let move_repeats = app
            .state::<crate::state::app_state::AppState>()
            .move_repeats
            .load(Ordering::Relaxed);
        let (entry, captured) = history.lock().capture(entry, move_repeats);

        // The active-clipboard pointer tracks what the OS clipboard now holds,
        // which is true whether or not this changed the history, so it is set
        // either way. The popup is confirmation of a *capture*, so it only
        // appears when the history changed: a new entry, or a repeat moved to
        // the top. Pressing the copy shortcut on content that already tops the
        // history changes nothing and must not flash a popup.
        crate::clipboard::commands::set_active_clipboard_id(&app, &entry.id);
        if captured != Captured::Unchanged {
            // Copy-shortcut entries bypass the watcher (suppress flag is set),
            // so run the shared post-capture bookkeeping here directly.
            crate::runtime::clipboard_watcher::after_capture(&app, &history, &entry, captured);
            // With the copy popup off the capture still happens, silently.
            if copy_popup_enabled(&app) {
                show_copy_popup(&app, &entry);
            // One popup for one copy: the copy popup is the one asked for here.
            } else if let Some(url) = crate::reminders::link_to_offer(&app, &entry) {
                crate::reminders::offer(&app, url);
            }
        }
    });
}

/// Fire the copy-popup flow from a source other than the OS global shortcut —
/// used by the `--trigger copy` CLI invocation (the Wayland fallback where the
/// compositor doesn't deliver global hotkeys to the app). Pulls the shared
/// history + suppress flag from app state so it runs the *identical* path to
/// the registered copy-shortcut handler, including the watcher-suppress dance.
pub(crate) fn trigger_copy_popup(app: &tauri::AppHandle) {
    let state = app.state::<crate::state::app_state::AppState>();
    let history = Arc::clone(&state.history);
    let suppress = Arc::clone(&state.suppress_next_capture);
    handle_copy_shortcut(app.clone(), history, suppress);
}

/// Fire the paste-popup flow from the `--trigger paste` CLI invocation — the
/// Wayland counterpart to the paste-shortcut handler. Does nothing while the
/// paste popup is turned off, the same as the unregistered shortcut.
pub(crate) fn trigger_paste_popup(app: &tauri::AppHandle) {
    if !paste_popup_enabled(app) {
        return;
    }
    let state = app.state::<crate::state::app_state::AppState>();
    let history = Arc::clone(&state.history);
    handle_paste_shortcut(app.clone(), history);
}

fn handle_paste_shortcut(app: tauri::AppHandle, history: Arc<Mutex<ClipboardHistory>>) {
    if toggle_popup_if_visible(&app, "paste-popup") {
        return;
    }

    let hist = history.lock();
    let payload = PastePopupPayload {
        recent: hist.top(PASTE_HISTORY_CAP),
        pinned: hist.pinned_entries(),
        layout: popup_layout(&app, "paste_popup_layout", PasteLayout::Cards),
        preview_open: crate::clipboard::commands::read_bool_setting(
            &app,
            "paste_preview_open",
            true,
        ),
        keys: popup_keys(&app),
    };
    drop(hist);

    if let Some(win) = app.get_webview_window("paste-popup") {
        // Shown at its final size, so it does not visibly resize once it has drawn.
        let (width, height) = crate::state::paste_popup_size(
            payload.layout,
            payload.recent.len(),
            payload.preview_open,
        );
        let _ = win.set_size(tauri::LogicalSize::new(width, height));
        crate::runtime::popup_windows::place_popup_for_show(&win, width as i32, height as i32);
        let _ = win.emit("paste-popup:entries", &payload);
        let _ = win.show();
        let _ = win.set_focus();
    }
}
