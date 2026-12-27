//! Windows-specific clipboard monitoring, keystroke simulation,
//! and cursor/monitor helpers.
//!
//! # Safety
//! All functions call Win32 APIs through `unsafe` blocks.
//! They are safe to call from any thread.

use windows_sys::Win32::{
    Foundation::POINT,
    Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_TRANSITIONS_FORCEDISABLED},
    Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST},
    UI::{
        HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
        Input::KeyboardAndMouse::{
            keybd_event, GetAsyncKeyState, KEYEVENTF_KEYUP, VK_CONTROL, VK_LWIN, VK_MENU,
            VK_RWIN, VK_SHIFT,
        },
        WindowsAndMessaging::{
            GetCursorPos, SetWindowPos, ShowWindow, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOSIZE,
            SWP_SHOWWINDOW, SW_HIDE,
        },
    },
};

// Key simulation

/// Fire a single `keybd_event` call.
unsafe fn key_event(vk: u16, flags: u32) {
    keybd_event(vk as u8, 0, flags, 0);
}

/// Release Alt and the Windows keys if the user is still holding them. The
/// copy and paste shortcuts can be set to combos that use them, and a held
/// Alt would turn the Ctrl+C sent below into Ctrl+Alt+C. Only a key that is
/// down is released: a stray Alt key-up can open a window's menu bar.
unsafe fn release_held_alt_and_win() {
    for vk in [VK_MENU, VK_LWIN, VK_RWIN] {
        if GetAsyncKeyState(vk as i32) as u16 & 0x8000 != 0 {
            key_event(vk, KEYEVENTF_KEYUP);
        }
    }
}

/// Simulate **Ctrl + C** in the currently focused application.
///
/// First releases the modifiers the user may still be holding from the copy
/// shortcut, then sends a clean Ctrl+C down/up sequence.
pub fn simulate_copy() {
    unsafe {
        // Release Shift / Ctrl in case the user is still holding them.
        key_event(VK_SHIFT, KEYEVENTF_KEYUP);
        key_event(VK_CONTROL, KEYEVENTF_KEYUP);
        release_held_alt_and_win();
        // Ctrl ↓  C ↓  C ↑  Ctrl ↑
        key_event(VK_CONTROL, 0);
        key_event(0x43, 0); // 'C'
        key_event(0x43, KEYEVENTF_KEYUP);
        key_event(VK_CONTROL, KEYEVENTF_KEYUP);
    }
}

/// Simulate **Ctrl + V** in the currently focused application.
///
/// Releases held modifiers first (same guard as `simulate_copy`) so that
/// lingering modifier state from the global shortcut or a concurrent
/// keystroke does not corrupt the paste.
pub fn simulate_paste() {
    unsafe {
        key_event(VK_SHIFT, KEYEVENTF_KEYUP);
        key_event(VK_CONTROL, KEYEVENTF_KEYUP);
        release_held_alt_and_win();
        key_event(VK_CONTROL, 0);
        key_event(0x56, 0); // 'V'
        key_event(0x56, KEYEVENTF_KEYUP);
        key_event(VK_CONTROL, KEYEVENTF_KEYUP);
    }
}

// Showing a window without taking focus

/// Move a window to `(x, y)`, put it on top of every other topmost window and
/// show it, all without activating it, so the app the user is typing in keeps
/// the keyboard.
///
/// This exists for the toast. tao (from 0.37) shows every window with
/// `SW_SHOW` after its first show, whatever `focused(false)` said at build
/// time, and `SW_SHOW` activates. A toast that takes focus swallows the very
/// next keystroke: the Ctrl+V a paste sends 80 ms after the "Pasted" toast
/// went up, or whatever the user types after a "Copied" one. `WS_EX_NOACTIVATE`
/// does not help, `ShowWindow(SW_SHOW)` activates such a window all the same.
///
/// tao does not see this show, so it still believes the window is hidden.
/// Hide it with [`hide_window`], not only `WebviewWindow::hide()`, which tao
/// skips for a window it thinks is already hidden.
pub fn show_without_focus(hwnd: isize, x: i32, y: i32) {
    unsafe {
        SetWindowPos(
            hwnd as _,
            HWND_TOPMOST,
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }
}

/// Turn off the fade Windows plays when a window is shown or hidden. A popup
/// is summoned to act on at once; the fade put a half-drawn frame of it over
/// whatever was behind before it settled.
pub fn disable_show_animation(hwnd: isize) {
    let disabled: i32 = 1;
    unsafe {
        DwmSetWindowAttribute(
            hwnd as _,
            DWMWA_TRANSITIONS_FORCEDISABLED as u32,
            &disabled as *const i32 as *const _,
            std::mem::size_of::<i32>() as u32,
        );
    }
}

/// Hide a window whatever tao believes about it; see [`show_without_focus`].
pub fn hide_window(hwnd: isize) {
    unsafe {
        ShowWindow(hwnd as _, SW_HIDE);
    }
}

// Cursor / monitor helpers

/// Whether the global cursor position can be read on this platform.
///
/// Always `true` on Windows — `GetCursorPos` is universally available — so
/// popups anchor to the cursor.
pub fn cursor_available() -> bool {
    true
}

/// Return the cursor position in physical screen coordinates.
pub fn cursor_pos() -> (i32, i32) {
    let mut pt = POINT { x: 0, y: 0 };
    unsafe {
        GetCursorPos(&mut pt);
    }
    (pt.x, pt.y)
}

/// DPI scale factor (logical → physical) for the monitor under the given point.
///
/// Returns `1.0` on failure (safe fallback — clamping will use logical units,
/// which is the previous behaviour).
pub fn scale_factor_for_point(x: i32, y: i32) -> f64 {
    unsafe {
        let pt = POINT { x, y };
        let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);

        let mut dpi_x: u32 = 0;
        let mut dpi_y: u32 = 0;
        if GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) == 0 {
            return dpi_x as f64 / 96.0;
        }
        1.0
    }
}

pub fn work_area_for_point(x: i32, y: i32) -> (i32, i32, i32, i32) {
    unsafe {
        let pt = POINT { x, y };
        let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);

        // Zero-initialise and then set cbSize, as required by the Win32 API.
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;

        if GetMonitorInfoW(hmon, &mut mi) != 0 {
            let r = mi.rcWork;
            (r.left, r.top, r.right, r.bottom)
        } else {
            // Fallback: 1920×1080 full screen
            (0, 0, 1920, 1080)
        }
    }
}

/// The icon at the top left of a [`dialog`].
pub enum DialogIcon {
    Warning,
    Error,
}

/// A blocking dialog titled with the app's name, for the few messages that have
/// to reach the user before any window exists. `heading` is the bold first line.
/// `body` may hold links, written `<a href="https://...">text</a>`, which open
/// in the browser; keep the address itself in the text too, since the fallback
/// below shows the text without the tags. With `yes_no` the buttons are Yes and
/// No and the result says whether Yes was pressed; otherwise there is one OK
/// button and the result is `false`.
///
/// A task dialog, which is what makes the links clickable. It needs version 6 of
/// the common controls, which the app's manifest asks for (tauri-build embeds
/// it), so it is looked up at run time rather than linked: a binary without that
/// manifest, such as the test runner, would otherwise fail to load at all. If it
/// is not there, a plain message box shows the same words.
pub fn dialog(icon: DialogIcon, heading: &str, body: &str, yes_no: bool) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, IDYES, MB_ICONERROR, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MB_YESNO,
    };
    if let Some(pressed) = unsafe { task_dialog(&icon, heading, body, yes_no) } {
        return pressed == IDYES;
    }
    let text = wide(&format!("{heading}\r\n\r\n{}", strip_links(body).replace('\n', "\r\n")));
    let caption = wide("Orange Copy Paste");
    let style = match icon {
        DialogIcon::Warning => MB_ICONWARNING,
        DialogIcon::Error => MB_ICONERROR,
    } | if yes_no { MB_YESNO } else { MB_OK }
        | MB_SETFOREGROUND;
    unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), caption.as_ptr(), style) == IDYES }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// `body` without its `<a ...>` and `</a>` tags, for the plain message box.
fn strip_links(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let mut rest = body;
    while let Some(start) = rest.find("<a ") {
        out.push_str(&rest[..start]);
        rest = match rest[start..].find('>') {
            Some(end) => &rest[start + end + 1..],
            None => "",
        };
    }
    out.push_str(rest);
    out.replace("</a>", "")
}

/// The button pressed, or `None` when task dialogs are not available.
unsafe fn task_dialog(icon: &DialogIcon, heading: &str, body: &str, yes_no: bool) -> Option<i32> {
    use windows_sys::core::HRESULT;
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    use windows_sys::Win32::UI::Controls::{
        TASKDIALOGCONFIG, TDCBF_NO_BUTTON, TDCBF_OK_BUTTON, TDCBF_YES_BUTTON,
        TDF_ENABLE_HYPERLINKS, TDN_CREATED, TDN_HYPERLINK_CLICKED, TD_ERROR_ICON,
        TD_WARNING_ICON,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::SetForegroundWindow;

    type TaskDialogIndirect =
        unsafe extern "system" fn(*const TASKDIALOGCONFIG, *mut i32, *mut i32, *mut BOOL) -> HRESULT;

    unsafe extern "system" fn on_event(
        hwnd: HWND,
        msg: i32,
        _w: WPARAM,
        l: LPARAM,
        _data: isize,
    ) -> HRESULT {
        if msg == TDN_CREATED {
            // Started from an installer or at login, so make sure it is not
            // hidden behind another window.
            SetForegroundWindow(hwnd);
        } else if msg == TDN_HYPERLINK_CLICKED {
            let href = l as *const u16;
            let len = (0..).take_while(|&i| *href.add(i) != 0).count();
            let href = String::from_utf16_lossy(std::slice::from_raw_parts(href, len));
            if href.starts_with("https://") {
                let _ = open::that(href);
            }
        }
        0
    }

    let lib = LoadLibraryW(wide("comctl32.dll").as_ptr());
    if lib.is_null() {
        return None;
    }
    let proc = GetProcAddress(lib, c"TaskDialogIndirect".as_ptr().cast())?;
    let task_dialog_indirect: TaskDialogIndirect = std::mem::transmute(proc);

    let caption = wide("Orange Copy Paste");
    let heading = wide(heading);
    let body = wide(body);
    let mut config: TASKDIALOGCONFIG = std::mem::zeroed();
    config.cbSize = std::mem::size_of::<TASKDIALOGCONFIG>() as u32;
    config.dwFlags = TDF_ENABLE_HYPERLINKS;
    config.dwCommonButtons = if yes_no { TDCBF_YES_BUTTON | TDCBF_NO_BUTTON } else { TDCBF_OK_BUTTON };
    config.pszWindowTitle = caption.as_ptr();
    config.Anonymous1.pszMainIcon = match icon {
        DialogIcon::Warning => TD_WARNING_ICON,
        DialogIcon::Error => TD_ERROR_ICON,
    };
    config.pszMainInstruction = heading.as_ptr();
    config.pszContent = body.as_ptr();
    config.pfCallback = Some(on_event);

    let mut pressed = 0;
    let hr = task_dialog_indirect(&config, &mut pressed, std::ptr::null_mut(), std::ptr::null_mut());
    (hr >= 0).then_some(pressed)
}

#[cfg(test)]
mod tests {
    use super::strip_links;

    #[test]
    fn strip_links_keeps_the_words_and_drops_the_tags() {
        assert_eq!(
            strip_links(r#"Get it from <a href="https://example.com/x">https://example.com/x</a>."#),
            "Get it from https://example.com/x."
        );
        assert_eq!(strip_links("no links"), "no links");
    }
}
