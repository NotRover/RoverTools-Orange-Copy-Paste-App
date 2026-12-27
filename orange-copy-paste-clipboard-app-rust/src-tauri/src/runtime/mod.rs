//! Runtime integrations and OS-facing behavior.

pub mod clipboard_watcher;
pub mod commands;
pub mod hotkeys;
pub mod notifications;
pub mod os_notify;
pub mod platform;
pub mod popup_windows;
pub mod tray;
pub mod webview_memory;
#[cfg(windows)]
pub mod webview_runtime;
pub mod window_state;
