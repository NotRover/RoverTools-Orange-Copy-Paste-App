//! Secret entries: an entry tagged with the reserved "Secret" label.
//!
//! A secret's text never reaches a window unless the user asks to see it.
//! [`ClipboardEntry`]'s serialisation is IPC-only, so it is where the text is
//! withheld: a secret goes out with empty `content` and a [`SecretHint`] in
//! its place, and `entry_reveal` is the one command that hands the text over.
//! Copy and paste go by id and read the text here, in Rust, so neither needs
//! a reveal. On disk a secret row is always sealed (see `history.rs`), and on
//! the OS clipboard it is written marked private ([`write_private_text`]).
//!
//! The tag rides in `labels`, which sync carries inside the entry's
//! encrypted metadata, so it reaches the user's other devices with the entry
//! and the server never learns which entries are secrets.

use std::sync::LazyLock;

use parking_lot::RwLock;
use serde::{Deserialize, Serialize};

use super::history::{ClipboardEntry, EntryKind};

/// The reserved label name. Like "Saved", the UI keeps users from creating a
/// label of this name.
pub const SECRET_LABEL: &str = "Secret";

/// Settings key for what to do with a copy a password manager marked
/// private: on (the default) keeps it as a secret, off keeps nothing. Per
/// device.
pub const PASSWORD_MANAGER_SETTING: &str = "keep_password_manager_copies";

pub fn is_secret_labels(labels: &[String]) -> bool {
    labels.iter().any(|g| g == SECRET_LABEL)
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
    pub token: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prefix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tail: Option<String>,
}

/// Built-in token formats. Only formats whose prefix is fixed and documented
/// by the issuer; nothing is guessed from the look of a string. The user can
/// switch any of these off and add their own (see [`FormatSettings`]); order
/// here does not matter, matching takes the longest prefix.
pub const BUILTIN_FORMATS: &[(&str, &str)] = &[
    // Code hosts and package registries
    ("github_pat_", "GitHub token"),
    ("ghp_", "GitHub token"),
    ("gho_", "GitHub OAuth token"),
    ("ghu_", "GitHub app token"),
    ("ghs_", "GitHub app token"),
    ("ghr_", "GitHub refresh token"),
    ("glpat-", "GitLab token"),
    ("gldt-", "GitLab deploy token"),
    ("glrt-", "GitLab runner token"),
    ("glptt-", "GitLab trigger token"),
    ("gloas-", "GitLab app secret"),
    ("ATBB", "Bitbucket app password"),
    ("npm_", "npm token"),
    ("pypi-", "PyPI token"),
    ("dckr_pat_", "Docker Hub token"),
    ("hf_", "Hugging Face token"),
    // AI
    ("sk-ant-", "Anthropic key"),
    ("sk-proj-", "OpenAI key"),
    ("sk-svcacct-", "OpenAI key"),
    ("sk-admin-", "OpenAI admin key"),
    ("sk-or-v1-", "OpenRouter key"),
    ("gsk_", "Groq key"),
    ("xai-", "xAI key"),
    ("pplx-", "Perplexity key"),
    ("r8_", "Replicate token"),
    ("pcsk_", "Pinecone key"),
    ("lsv2_pt_", "LangSmith key"),
    ("lsv2_sk_", "LangSmith key"),
    // Cloud and hosting
    ("AKIA", "AWS key"),
    ("ASIA", "AWS key"),
    ("AIza", "Google API key"),
    ("ya29.", "Google OAuth token"),
    ("GOCSPX-", "Google client secret"),
    ("dop_v1_", "DigitalOcean token"),
    ("doo_v1_", "DigitalOcean token"),
    ("dor_v1_", "DigitalOcean token"),
    ("HRKU-", "Heroku key"),
    ("nfp_", "Netlify token"),
    ("rnd_", "Render key"),
    ("sbp_", "Supabase token"),
    ("sb_secret_", "Supabase secret key"),
    ("pscale_tkn_", "PlanetScale token"),
    ("pscale_pw_", "PlanetScale password"),
    ("tskey-", "Tailscale key"),
    ("dp.pt.", "Doppler token"),
    ("dp.st.", "Doppler token"),
    ("dapi", "Databricks token"),
    ("pul-", "Pulumi token"),
    ("ops_", "1Password token"),
    // Payments and commerce
    ("sk_live_", "Stripe key"),
    ("rk_live_", "Stripe key"),
    ("sk_test_", "Stripe test key"),
    ("rk_test_", "Stripe test key"),
    ("whsec_", "Stripe webhook secret"),
    ("sq0atp-", "Square token"),
    ("sq0csp-", "Square secret"),
    ("shpat_", "Shopify token"),
    ("shpca_", "Shopify token"),
    ("shppa_", "Shopify token"),
    ("shpss_", "Shopify secret"),
    // Messaging and email
    ("xoxb-", "Slack bot token"),
    ("xoxp-", "Slack user token"),
    ("xoxa-", "Slack token"),
    ("xoxe-", "Slack token"),
    ("xapp-", "Slack app token"),
    ("https://hooks.slack.com/", "Slack webhook"),
    ("https://discord.com/api/webhooks/", "Discord webhook"),
    ("SG.", "SendGrid key"),
    // Work tools and monitoring
    ("lin_api_", "Linear key"),
    ("ntn_", "Notion token"),
    ("ATATT", "Atlassian token"),
    ("figd_", "Figma token"),
    ("PMAK-", "Postman key"),
    ("sntrys_", "Sentry token"),
    ("sntryu_", "Sentry token"),
    ("glc_", "Grafana token"),
    ("glsa_", "Grafana token"),
    ("NRAK-", "New Relic key"),
    ("sk.eyJ", "Mapbox token"),
    ("AGE-SECRET-KEY-1", "age key"),
    ("eyJ", "JWT"),
];

/// Settings key for the user's own formats and the built-ins they switched
/// off. Roams with the account (in the encrypted settings blob), so a secret is
/// labelled the same on every device.
pub const FORMATS_SETTING: &str = "secret_formats";

/// Most formats a user may add, and the bounds on each field.
const MAX_CUSTOM: usize = 50;
const PREFIX_LEN: std::ops::RangeInclusive<usize> = 2..=32;
const NAME_LEN: std::ops::RangeInclusive<usize> = 1..=40;

/// A format the user added: a prefix and what to call a token that has it.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct CustomFormat {
    pub prefix: String,
    pub name: String,
}

/// The stored setting: the user's formats, and the prefixes of built-ins they
/// switched off. A custom format with a built-in's prefix renames it.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct FormatSettings {
    /// Detection is switched off: no copy becomes a secret by its text, and a
    /// secret shows no kind and no characters.
    #[serde(default)]
    pub off: bool,
    #[serde(default)]
    pub custom: Vec<CustomFormat>,
    #[serde(default)]
    pub disabled: Vec<String>,
}

impl FormatSettings {
    /// Check and tidy what the user asked for: trimmed fields, bounded
    /// lengths, no duplicate prefixes, and only real built-ins switched off.
    /// The error is shown to the user as it is.
    pub fn validated(self) -> Result<Self, String> {
        if self.custom.len() > MAX_CUSTOM {
            return Err(format!("You can add up to {MAX_CUSTOM} of your own."));
        }
        let mut custom: Vec<CustomFormat> = Vec::with_capacity(self.custom.len());
        for f in self.custom {
            let prefix = f.prefix.trim().to_string();
            let name = f.name.trim().to_string();
            if !PREFIX_LEN.contains(&prefix.chars().count())
                || !prefix.chars().all(|c| c.is_ascii_graphic())
            {
                return Err(format!(
                    "\"{prefix}\" can't be a prefix. Use 2 to 32 letters, digits or symbols, with no spaces."
                ));
            }
            if !NAME_LEN.contains(&name.chars().count()) || name.chars().any(char::is_control) {
                return Err(format!("Give \"{prefix}\" a name of 1 to 40 characters."));
            }
            if custom.iter().any(|c| c.prefix == prefix) {
                return Err(format!("\"{prefix}\" is in your list twice."));
            }
            custom.push(CustomFormat { prefix, name });
        }
        let mut disabled: Vec<String> = self
            .disabled
            .into_iter()
            .filter(|d| BUILTIN_FORMATS.iter().any(|(p, _)| p == d))
            .collect();
        disabled.sort();
        disabled.dedup();
        Ok(Self { off: self.off, custom, disabled })
    }

    /// Read the stored setting. Anything unreadable counts as the defaults:
    /// a bad value must not stop secrets from being shown at all.
    pub fn from_value(v: Option<&serde_json::Value>) -> Self {
        v.and_then(|v| serde_json::from_value::<Self>(v.clone()).ok())
            .and_then(|s| s.validated().ok())
            .unwrap_or_default()
    }

    /// The formats in force, longest prefix first, so the most specific one
    /// wins: a user's "sk-" for older OpenAI keys still leaves "sk-ant-" to
    /// Anthropic.
    fn active(&self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = self
            .custom
            .iter()
            .map(|c| (c.prefix.clone(), c.name.clone()))
            .collect();
        for (p, n) in BUILTIN_FORMATS {
            let off = self.disabled.iter().any(|d| d == p);
            let renamed = out.iter().any(|(q, _)| q == p);
            if !off && !renamed {
                out.push(((*p).to_string(), (*n).to_string()));
            }
        }
        out.sort_by_key(|(p, _)| std::cmp::Reverse(p.len()));
        out
    }
}

/// The formats in force on this device, read by every serialisation of a
/// secret; none while detection is off. Replaced whole when the setting changes here or arrives by sync.
static ACTIVE: LazyLock<RwLock<Option<Vec<(String, String)>>>> =
    LazyLock::new(|| RwLock::new(Some(FormatSettings::default().active())));

fn in_force(settings: &FormatSettings) -> Option<Vec<(String, String)>> {
    (!settings.off).then(|| settings.active())
}

/// Put `settings` in force.
pub fn apply_formats(settings: &FormatSettings) {
    *ACTIVE.write() = in_force(settings);
}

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

/// True when a secret's hidden text contains `query`, ignoring case. What
/// search asks of a secret it cannot see: the answer is yes or no, never the
/// text. An empty query matches nothing, so it cannot list every secret.
pub fn text_matches(entry: &ClipboardEntry, query: &str) -> bool {
    let q = query.trim().to_lowercase();
    !q.is_empty() && plain_text(entry).to_lowercase().contains(&q)
}

pub fn hint_for(entry: &ClipboardEntry) -> SecretHint {
    ACTIVE.read().as_ref().map_or_else(SecretHint::default, |f| hint_with(entry, f))
}

/// Whether a fresh copy is a key the app knows, and so is kept as a secret.
/// Never while detection is off.
///
/// Stricter than the hint: something after the prefix has to be a digit. Keys
/// are long and random, so nearly all have one, and names in code that start
/// the same, such as `npm_config_registry_url`, do not.
pub fn is_known_key(entry: &ClipboardEntry) -> bool {
    let hint = hint_for(entry);
    hint.token.is_some()
        && hint.prefix.is_none_or(|p| {
            plain_text(entry).trim()[p.len()..].contains(|c: char| c.is_ascii_digit())
        })
}

/// [`hint_for`] against a given list of formats, longest prefix first.
fn hint_with(entry: &ClipboardEntry, formats: &[(String, String)]) -> SecretHint {
    if !matches!(entry.kind, EntryKind::Text | EntryKind::Html) {
        return SecretHint::default();
    }
    let text = plain_text(entry).trim();
    // PEM, OpenSSH and PuTTY keys, and PGP's "PRIVATE KEY BLOCK".
    if (text.starts_with("-----BEGIN ") && text.contains("PRIVATE KEY"))
        || text.starts_with("PuTTY-User-Key-File-")
    {
        return SecretHint { token: Some("Private key".into()), ..Default::default() };
    }
    let Some((prefix, name)) = formats.iter().find(|(p, _)| text.starts_with(p.as_str())) else {
        return SecretHint::default();
    };
    let single_token = !text.chars().any(char::is_whitespace);
    let long = text.len() >= MIN_PREVIEW_LEN && text.is_ascii();
    if !(single_token && long) {
        // A prefix on something short or multi-line is not that token.
        return SecretHint::default();
    }
    SecretHint {
        token: Some(name.clone()),
        prefix: Some(prefix.clone()),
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
        entry.labels.push(SECRET_LABEL.to_string());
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
        assert_eq!(h.token.as_deref(), Some("GitHub token"));
        assert_eq!(h.prefix.as_deref(), Some("ghp_"));
        assert_eq!(h.tail.as_deref(), Some("3f9a"));
    }

    #[test]
    fn a_copied_key_is_known_and_a_name_that_starts_like_one_is_not() {
        assert!(is_known_key(&text("ghp_8sK2Lq0VzR7mXw4Tn1Pb6Yc3f9a")));
        assert!(is_known_key(&text("  ghp_8sK2Lq0VzR7mXw4Tn1Pb6Yc3f9a\n")));
        assert!(is_known_key(&text("-----BEGIN PRIVATE KEY-----\nabc\n-----END PRIVATE KEY-----")));
        let page = ClipboardEntry::new_html("<b>k</b>".into(), "ghp_8sK2Lq0VzR7mXw4Tn1Pb6Yc3f9a".into());
        assert!(is_known_key(&page));
        assert!(!is_known_key(&text("npm_config_registry_url")));
        assert!(!is_known_key(&text("my token is ghp_8sK2Lq0VzR7mXw4Tn1Pb6Yc3f9a")));
        assert!(!is_known_key(&text("Corr3ct-Horse-Battery-Staple")));
    }

    #[test]
    fn hidden_text_is_matched_without_case_and_never_by_an_empty_query() {
        let e = text("db password: Corr3ct-Horse-Battery");
        assert!(text_matches(&e, "horse"));
        assert!(text_matches(&e, "  CORR3CT "));
        assert!(!text_matches(&e, "donkey"));
        assert!(!text_matches(&e, "   "));
    }

    #[test]
    fn the_most_specific_prefix_wins() {
        let h = hint_for(&text("github_pat_11ABCDEFG0123456789abcdef"));
        assert_eq!(h.prefix.as_deref(), Some("github_pat_"));
    }

    #[test]
    fn passwords_short_or_spaced_strings_show_nothing() {
        assert_eq!(hint_for(&text("Corr3ct-Horse-Battery")), SecretHint::default());
        assert_eq!(hint_for(&text("ghp_short")), SecretHint::default());
        assert_eq!(hint_for(&text("ghp_ this has groups in it okay")), SecretHint::default());
    }

    fn formats(json: serde_json::Value) -> Vec<(String, String)> {
        FormatSettings::from_value(Some(&json)).active()
    }

    #[test]
    fn a_user_format_is_matched_and_the_longer_prefix_still_wins() {
        let f = formats(serde_json::json!({"custom": [{"prefix": "sk-", "name": "OpenAI key"}]}));
        let old = hint_with(&text("sk-abcdefghijklmnopqrstuvwx1234"), &f);
        assert_eq!(old.token.as_deref(), Some("OpenAI key"));
        let ant = hint_with(&text("sk-ant-abcdefghijklmnopqrstu9876"), &f);
        assert_eq!(ant.token.as_deref(), Some("Anthropic key"));
    }

    #[test]
    fn a_switched_off_builtin_is_not_matched() {
        let f = formats(serde_json::json!({"disabled": ["eyJ"]}));
        let h = hint_with(&text("eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.sig"), &f);
        assert_eq!(h, SecretHint::default());
    }

    #[test]
    fn detection_is_on_unless_it_was_switched_off_and_keeps_the_list() {
        let read = |j| FormatSettings::from_value(Some(&j));
        assert!(in_force(&read(serde_json::json!({"disabled": ["eyJ"]}))).is_some());
        let off = read(serde_json::json!({"off": true, "custom": [{"prefix": "ac_", "name": "Acme"}]}));
        assert!(in_force(&off).is_none());
        assert_eq!(off.custom.len(), 1);
    }

    #[test]
    fn a_user_format_with_a_builtin_prefix_renames_it() {
        let f = formats(serde_json::json!({"custom": [{"prefix": "ghp_", "name": "Work GitHub"}]}));
        let h = hint_with(&text("ghp_8sK2Lq0VzR7mXw4Tn1Pb6Yc3f9a"), &f);
        assert_eq!(h.token.as_deref(), Some("Work GitHub"));
    }

    #[test]
    fn bad_formats_are_refused_with_a_reason() {
        let bad = |custom: serde_json::Value| {
            serde_json::from_value::<FormatSettings>(serde_json::json!({"custom": custom}))
                .unwrap()
                .validated()
        };
        assert!(bad(serde_json::json!([{"prefix": "a", "name": "Short"}])).is_err());
        assert!(bad(serde_json::json!([{"prefix": "has group", "name": "X"}])).is_err());
        assert!(bad(serde_json::json!([{"prefix": "tok_", "name": "  "}])).is_err());
        assert!(bad(serde_json::json!([
            {"prefix": "tok_", "name": "A"}, {"prefix": " tok_ ", "name": "B"}
        ]))
        .is_err());
        let ok = bad(serde_json::json!([{"prefix": " tok_ ", "name": " Mine "}])).unwrap();
        assert_eq!(ok.custom[0], CustomFormat { prefix: "tok_".into(), name: "Mine".into() });
    }

    #[test]
    fn an_unreadable_setting_falls_back_to_the_builtins() {
        let f = formats(serde_json::json!("not an object"));
        assert_eq!(f.len(), BUILTIN_FORMATS.len());
    }

    #[test]
    fn every_builtin_prefix_is_listed_once() {
        let mut seen = std::collections::HashSet::new();
        for (p, _) in BUILTIN_FORMATS {
            assert!(seen.insert(*p), "{p} is listed twice");
        }
    }

    #[test]
    fn a_pgp_private_key_is_named() {
        let h = hint_for(&text("-----BEGIN PGP PRIVATE KEY BLOCK-----\nabc\n-----END PGP PRIVATE KEY BLOCK-----"));
        assert_eq!(h.token.as_deref(), Some("Private key"));
    }

    #[test]
    fn a_private_key_is_named_but_shows_no_characters() {
        let h = hint_for(&text("-----BEGIN OPENSSH PRIVATE KEY-----\nabc\n-----END OPENSSH PRIVATE KEY-----"));
        assert_eq!(h.token.as_deref(), Some("Private key"));
        assert_eq!(h.tail, None);
    }

    #[test]
    fn a_secret_serialises_without_its_text() {
        let mut e = text("hunter2-and-more");
        e.labels.push(SECRET_LABEL.into());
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
