//! Secret entries: an entry tagged with the reserved "Secret" group.
//!
//! A secret's text never reaches a window unless the user asks to see it.
//! [`ClipboardEntry`]'s serialisation is IPC-only, so it is where the text is
//! withheld: a secret goes out with empty `content` and a [`SecretHint`] in
//! its place, and `entry_reveal` is the one command that hands the text over.
//! Copy and paste go by id and read the text here, in Rust, so neither needs
//! a reveal. On disk a secret row is always sealed (see `history.rs`), and on
//! the OS clipboard it is written marked private ([`write_private_text`]).
//!
//! The tag rides in `groups`, which sync carries inside the entry's
//! encrypted metadata, so it reaches the user's other devices with the entry
//! and the server never learns which entries are secrets.

use serde::Serialize;

use super::history::{ClipboardEntry, EntryKind};

/// The reserved group name. Like "Saved", the UI keeps users from creating a
/// group of this name.
pub const SECRET_GROUP: &str = "Secret";

/// Settings key for what to do with a copy a password manager marked
/// private: on (the default) keeps it as a secret, off keeps nothing. Per
/// device.
pub const PASSWORD_MANAGER_SETTING: &str = "keep_password_manager_copies";

pub fn is_secret_groups(groups: &[String]) -> bool {
    groups.iter().any(|g| g == SECRET_GROUP)
}

/// What a window may know about a secret in place of its text.
///
/// `prefix` and `tail` are set only for a long, single-line token of a known
/// format, where the prefix is public (it names the format) and four
/// characters of a 20+ character random string tell two tokens apart without
/// weakening either. Anything else - a password, an unknown string - gets
/// nothing, not even its length.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SecretHint {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prefix: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tail: Option<String>,
}

/// Known token formats, most specific prefix first. Only formats whose
/// prefix is fixed and documented by the issuer; nothing is guessed from
/// the look of a string.
const FORMATS: &[(&str, &str)] = &[
    ("github_pat_", "GitHub token"),
    ("ghp_", "GitHub token"),
    ("gho_", "GitHub token"),
    ("ghu_", "GitHub token"),
    ("ghs_", "GitHub token"),
    ("ghr_", "GitHub token"),
    ("glpat-", "GitLab token"),
    ("sk-ant-", "Anthropic key"),
    ("sk-proj-", "OpenAI key"),
    ("sk_live_", "Stripe key"),
    ("sk_test_", "Stripe test key"),
    ("rk_live_", "Stripe key"),
    ("AKIA", "AWS key"),
    ("ASIA", "AWS key"),
    ("xoxb-", "Slack token"),
    ("xoxp-", "Slack token"),
    ("AIza", "Google API key"),
    ("npm_", "npm token"),
    ("eyJ", "JWT"),
];

/// Shortest string that may show a prefix and tail.
const MIN_PREVIEW_LEN: usize = 20;
const TAIL_LEN: usize = 4;

/// The text a secret is judged by: the whole content for text, the plain
/// part for HTML.
fn plain_text(entry: &ClipboardEntry) -> &str {
    match entry.kind {
        EntryKind::Html => entry.html_parts().1,
        _ => &entry.content,
    }
}

pub fn hint_for(entry: &ClipboardEntry) -> SecretHint {
    if !matches!(entry.kind, EntryKind::Text | EntryKind::Html) {
        return SecretHint::default();
    }
    let text = plain_text(entry).trim();
    if text.starts_with("-----BEGIN ") && text.contains("PRIVATE KEY-----") {
        return SecretHint { token: Some("Private key"), ..Default::default() };
    }
    let Some(&(prefix, name)) = FORMATS.iter().find(|(p, _)| text.starts_with(p)) else {
        return SecretHint::default();
    };
    let single_token = !text.chars().any(char::is_whitespace);
    let long = text.len() >= MIN_PREVIEW_LEN && text.is_ascii();
    if !(single_token && long) {
        // A prefix on something short or multi-line is not that token.
        return SecretHint::default();
    }
    SecretHint {
        token: Some(name),
        prefix: Some(prefix),
        tail: Some(text[text.len() - TAIL_LEN..].to_string()),
    }
}

/// The text a reveal hands over, and the text a private clipboard write
/// puts down: the plain part of HTML, since a secret is pasted as text.
pub fn secret_text(entry: &ClipboardEntry) -> String {
    plain_text(entry).to_string()
}

/// Put `text` on the OS clipboard marked private, so the Windows clipboard
/// history, the cloud clipboard, macOS clipboard managers that honour
/// `org.nspasteboard.ConcealedType` and KDE's Klipper all leave it out.
pub fn write_private_text(text: &str) -> Result<(), String> {
    let mut cb = crate::clipboard::commands::open_clipboard_with_retry()?;
    let set = cb.set();
    #[cfg(windows)]
    let set = {
        use arboard::SetExtWindows;
        set.exclude_from_monitoring()
    };
    #[cfg(target_os = "macos")]
    let set = {
        use arboard::SetExtApple;
        set.exclude_from_history()
    };
    #[cfg(target_os = "linux")]
    let set = {
        use arboard::SetExtLinux;
        set.exclude_from_history()
    };
    set.text(text.to_string()).map_err(|e| e.to_string())
}

// Password-manager hints on the OS clipboard

/// Content last refused under the "don't save" setting, by hash. Where the
/// watcher has no change counter (Wayland) it reads every cycle, and without
/// this a refused copy would be re-checked, spawning a helper tool, every
/// 220 ms for as long as it sat on the clipboard.
static LAST_REFUSED: parking_lot::Mutex<Option<u64>> = parking_lot::Mutex::new(None);

fn content_hash(content: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    content.hash(&mut h);
    h.finish()
}

/// Apply the password-manager setting to a fresh capture. `None` means keep
/// nothing; otherwise the entry to keep, tagged Secret when the clipboard was
/// marked private. Call only for content not already at the top of history,
/// so the check runs once per new copy.
pub fn apply_password_manager_hint(app: &tauri::AppHandle, mut entry: ClipboardEntry) -> Option<ClipboardEntry> {
    let hash = content_hash(&entry.content);
    if *LAST_REFUSED.lock() == Some(hash) {
        return None;
    }
    if !clipboard_marked_private() {
        return Some(entry);
    }
    let keep = crate::clipboard::commands::read_bool_setting(app, PASSWORD_MANAGER_SETTING, true);
    // Only text is kept as a secret: a picture or a file list marked private
    // has no masked form worth showing, so it is left out either way.
    if !keep || !matches!(entry.kind, EntryKind::Text | EntryKind::Html) {
        *LAST_REFUSED.lock() = Some(hash);
        log::info!(target: "clipboard", "a copy marked private was not kept");
        return None;
    }
    if !entry.is_secret() {
        entry.groups.push(SECRET_GROUP.to_string());
    }
    Some(entry)
}

/// Whether whatever is on the OS clipboard right now was put there marked
/// private: the conventions password managers use to ask clipboard history
/// tools to leave a copy alone.
#[cfg(windows)]
pub fn clipboard_marked_private() -> bool {
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
        RegisterClipboardFormatW,
    };
    use windows_sys::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};

    fn format(name: &str) -> u32 {
        let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe { RegisterClipboardFormatW(wide.as_ptr()) }
    }
    let present = |name: &str| {
        let f = format(name);
        f != 0 && unsafe { IsClipboardFormatAvailable(f) != 0 }
    };
    if present("ExcludeClipboardContentFromMonitorProcessing") || present("Clipboard Viewer Ignore") {
        return true;
    }
    // CanIncludeInClipboardHistory is a DWORD: 0 asks to be left out, 1 is
    // an explicit yes. Only its value says which.
    let history = format("CanIncludeInClipboardHistory");
    if history == 0 || unsafe { IsClipboardFormatAvailable(history) } == 0 {
        return false;
    }
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return false;
        }
        let handle = GetClipboardData(history);
        let mut excluded = false;
        if !handle.is_null() && GlobalSize(handle) >= 4 {
            let ptr = GlobalLock(handle) as *const u8;
            if !ptr.is_null() {
                let value = u32::from_le_bytes([*ptr, *ptr.add(1), *ptr.add(2), *ptr.add(3)]);
                excluded = value == 0;
                GlobalUnlock(handle);
            }
        }
        CloseClipboard();
        excluded
    }
}

#[cfg(target_os = "macos")]
pub fn clipboard_marked_private() -> bool {
    use objc2_app_kit::NSPasteboard;
    let Some(types) = NSPasteboard::generalPasteboard().types() else {
        return false;
    };
    types.iter().any(|t| {
        let t = t.to_string();
        t == "org.nspasteboard.ConcealedType" || t == "org.nspasteboard.TransientType"
    })
}

/// GTK's clipboard belongs to the main thread and the watcher runs on its
/// own, so the targets are listed by the same helper tools the paste path
/// already relies on. A missing tool reads as "not marked".
#[cfg(target_os = "linux")]
pub fn clipboard_marked_private() -> bool {
    use std::process::Command;
    let wayland = std::env::var("WAYLAND_DISPLAY").map(|v| !v.is_empty()).unwrap_or(false);
    let output = if wayland {
        Command::new("wl-paste").arg("--list-types").output()
    } else {
        Command::new("xclip").args(["-selection", "clipboard", "-t", "TARGETS", "-o"]).output()
    };
    output
        .map(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).contains("x-kde-passwordManagerHint"))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(s: &str) -> ClipboardEntry {
        ClipboardEntry::new_text(s.into())
    }

    #[test]
    fn a_known_long_token_shows_its_prefix_and_last_four() {
        let h = hint_for(&text("ghp_8sK2Lq0VzR7mXw4Tn1Pb6Yc3f9a"));
        assert_eq!(h.token, Some("GitHub token"));
        assert_eq!(h.prefix, Some("ghp_"));
        assert_eq!(h.tail.as_deref(), Some("3f9a"));
    }

    #[test]
    fn the_most_specific_prefix_wins() {
        let h = hint_for(&text("github_pat_11ABCDEFG0123456789abcdef"));
        assert_eq!(h.prefix, Some("github_pat_"));
    }

    #[test]
    fn passwords_short_or_spaced_strings_show_nothing() {
        assert_eq!(hint_for(&text("Corr3ct-Horse-Battery")), SecretHint::default());
        assert_eq!(hint_for(&text("ghp_short")), SecretHint::default());
        assert_eq!(hint_for(&text("ghp_ this has spaces in it okay")), SecretHint::default());
    }

    #[test]
    fn a_private_key_is_named_but_shows_no_characters() {
        let h = hint_for(&text("-----BEGIN OPENSSH PRIVATE KEY-----\nabc\n-----END OPENSSH PRIVATE KEY-----"));
        assert_eq!(h.token, Some("Private key"));
        assert_eq!(h.tail, None);
    }

    #[test]
    fn a_secret_serialises_without_its_text() {
        let mut e = text("hunter2-and-more");
        e.groups.push(SECRET_GROUP.into());
        let json = serde_json::to_value(&e).unwrap();
        assert_eq!(json["content"], "");
        assert!(json.get("secret").is_some());
        assert!(!json.to_string().contains("hunter2"));
    }

    #[test]
    fn a_plain_entry_serialises_as_before() {
        let e = text("hello");
        let json = serde_json::to_value(&e).unwrap();
        assert_eq!(json["content"], "hello");
        assert!(json.get("secret").is_none());
    }
}
