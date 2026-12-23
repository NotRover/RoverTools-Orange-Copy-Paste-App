//! Asks the main window's webview to give memory back while it is hidden.
//!
//! Only WebView2 has this control, so it does nothing off Windows. The popups
//! are left alone: they are hidden most of the time too, but they have to
//! appear the moment a shortcut is pressed.

/// `low` while the window is hidden in the tray, off again when it is shown.
pub fn set_low(app: &tauri::AppHandle, low: bool) {
    #[cfg(windows)]
    {
        use tauri::Manager;
        use webview2_com::Microsoft::Web::WebView2::Win32::{
            ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
        };
        use windows_core::Interface;

        let Some(win) = app.get_webview_window("main") else {
            return;
        };
        let level = if low {
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
        } else {
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
        };
        let _ = win.with_webview(move |webview| {
            // An older WebView2 runtime lacks the interface. That costs the
            // saving and nothing else.
            let set = unsafe {
                webview
                    .controller()
                    .CoreWebView2()
                    .and_then(|w| w.cast::<ICoreWebView2_19>())
                    .and_then(|w| w.SetMemoryUsageTargetLevel(level))
            };
            if let Err(e) = set {
                log::debug!(target: "app", "webview memory level not set: {e}");
            }
        });
    }
    #[cfg(not(windows))]
    let _ = (app, low);
}
