//! The setup window itself: it has no frame of its own, so mouse, keys and dragging
//! are handled here. What is on it is in `pages.rs`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::time::Instant;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmFlush, DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, InvalidateRect, MonitorFromPoint, ScreenToClient, ValidateRect, MONITORINFO,
    MONITOR_DEFAULTTOPRIMARY,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::{MARGINS, WM_MOUSELEAVE};
use windows_sys::Win32::UI::HiDpi::{
    GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::pages::{Act, Kind, Page, HEIGHT, KINDS, WIDTH};
use super::paint::{Painter, Rect};
use super::{Plan, Step};

/// The icon tauri-build gives the app.
const ICON: u16 = 32512;
/// Takes in what the install reports while the window is minimized and not drawn.
const TIMER: usize = 1;
/// Opens the folder picker, with the index in `KINDS`.
const WM_ASK_FOLDER: u32 = WM_APP;
/// The user closed the picker.
const DIALOG_CLOSED: i32 = 0x8007_04C7_u32 as i32;

pub struct Setup {
    hwnd: HWND,
    /// Taken while it draws.
    pub painter: Option<Painter>,
    pub plan: Plan,
    pub light: bool,
    /// Windows' own "Animation effects" switch.
    pub motion: bool,

    pub page: Page,
    pub steps: Option<Receiver<Step>>,
    pub copied: f32,
    pub runtime: bool,
    pub installed: bool,
    pub failed: Option<String>,
    /// Why the folder just picked will not do.
    pub refused: Option<String>,
    pub shortcut: bool,
    pub startup: bool,

    /// What can be pressed, as the last frame drew it.
    pub spots: Vec<(Act, Rect, f32)>,
    pub hover: Option<Act>,
    pub pressed: Option<Act>,
    pub focus: Option<Act>,
    /// The values that move, by what they belong to.
    pub moving: HashMap<&'static str, f32>,
    pub lit: HashMap<Act, f32>,
    pub animating: bool,
    pub seconds: f32,
    last: Instant,
    tracking: bool,
}

/// A screen reader or a high contrast theme needs real controls, which the
/// installer's own pages have.
pub fn usable() -> bool {
    use windows_sys::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
    let mut reader = 0i32;
    let mut contrast: HIGHCONTRASTW = unsafe { std::mem::zeroed() };
    contrast.cbSize = std::mem::size_of::<HIGHCONTRASTW>() as u32;
    unsafe {
        SystemParametersInfoW(SPI_GETSCREENREADER, 0, (&raw mut reader).cast(), 0);
        SystemParametersInfoW(SPI_GETHIGHCONTRAST, contrast.cbSize, (&raw mut contrast).cast(), 0);
    }
    reader == 0 && contrast.dwFlags & HCF_HIGHCONTRASTON == 0
}

/// Show the window until it is closed. `None` when it could not be made.
pub fn show(plan: Plan) -> Option<i32> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
        );
        let instance = GetModuleHandleW(std::ptr::null());
        let class = wide("OrangeCopyPasteSetup");
        let icon = |size| LoadImageW(instance, ICON as *const u16, IMAGE_ICON, size, size, LR_SHARED);
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(on_message),
            hInstance: instance,
            hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
            hIcon: icon(GetSystemMetrics(SM_CXICON)),
            hIconSm: icon(GetSystemMetrics(SM_CXSMICON)),
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        });

        let mut mouse = POINT { x: 0, y: 0 };
        GetCursorPos(&mut mouse);
        let mut screen: MONITORINFO = std::mem::zeroed();
        screen.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(MonitorFromPoint(mouse, MONITOR_DEFAULTTOPRIMARY), &mut screen);
        let area = screen.rcWork;
        let title = wide(&format!("{} Setup", plan.product));
        // Made on the right screen first, which decides its scale.
        let hwnd = CreateWindowExW(
            WS_EX_APPWINDOW,
            class.as_ptr(),
            title.as_ptr(),
            WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
            area.left,
            area.top,
            WIDTH as i32,
            HEIGHT as i32,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            return None;
        }
        let scale = GetDpiForWindow(hwnd) as f32 / 96.0;
        let (w, h) = ((WIDTH * scale).round() as i32, (HEIGHT * scale).round() as i32);
        let (x, y) = (area.left + (area.right - area.left - w) / 2, area.top + (area.bottom - area.top - h) / 2);
        SetWindowPos(hwnd, std::ptr::null_mut(), x, y, w, h, SWP_NOZORDER | SWP_FRAMECHANGED);

        let corners = DWMWCP_ROUND;
        DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE as u32, (&raw const corners).cast(), 4);
        // Keeps the shadow of a window without a frame.
        let edge = MARGINS { cxLeftWidth: 0, cxRightWidth: 0, cyTopHeight: 1, cyBottomHeight: 0 };
        DwmExtendFrameIntoClientArea(hwnd, &edge);

        let painter = Painter::new(windows::Win32::Foundation::HWND(hwnd), scale)
            .inspect_err(|e| log::warn!(target: "setup", "the window could not be drawn: {e}"))
            .ok();
        let Some(painter) = painter else {
            DestroyWindow(hwnd);
            return None;
        };
        let mut motion = 1i32;
        SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut motion).cast(), 0);
        let setup = Box::into_raw(Box::new(Setup {
            hwnd,
            painter: Some(painter),
            plan,
            light: false,
            motion: motion != 0,
            page: Page::Welcome,
            steps: None,
            copied: 0.0,
            runtime: false,
            installed: false,
            failed: None,
            refused: None,
            shortcut: true,
            startup: true,
            spots: Vec::new(),
            hover: None,
            pressed: None,
            focus: None,
            moving: HashMap::new(),
            lit: HashMap::new(),
            animating: false,
            seconds: 0.0,
            last: Instant::now(),
            tracking: false,
        }));
        (*setup).read_theme();
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, setup as isize);
        (*setup).paint();
        ShowWindow(hwnd, SW_SHOWNORMAL);
        SetForegroundWindow(hwnd);

        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        drop(Box::from_raw(setup));
    }
    Some(0)
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

impl Setup {
    fn read_theme(&mut self) {
        let light = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
            .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
            .and_then(|k| k.get_value::<u32, _>("AppsUseLightTheme"));
        self.light = light.is_ok_and(|v| v != 0);
        let dark = i32::from(!self.light);
        unsafe {
            DwmSetWindowAttribute(self.hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE as u32, (&raw const dark).cast(), 4)
        };
    }

    pub fn redraw(&self) {
        unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
    }

    fn paint(&mut self) {
        let now = Instant::now();
        // The first frame after a rest starts where things are.
        self.seconds = if self.animating { now.duration_since(self.last).as_secs_f32().min(0.05) } else { 0.0 };
        self.last = now;
        self.animating = false;
        if let Err(e) = self.draw() {
            log::warn!(target: "setup", "a frame was not drawn: {e}");
        }
        if self.animating {
            unsafe { DwmFlush() };
            self.redraw();
        }
    }

    /// Move a value towards `to`, and say where it is.
    pub fn ease(&mut self, name: &'static str, to: f32, speed: f32) -> f32 {
        let mut value = *self.moving.get(name).unwrap_or(&to);
        self.step(&mut value, to, speed);
        self.moving.insert(name, value);
        value
    }

    pub fn light_up(&mut self, act: Act, to: f32) -> f32 {
        let mut value = *self.lit.get(&act).unwrap_or(&0.0);
        self.step(&mut value, to, 22.0);
        self.lit.insert(act, value);
        value
    }

    fn step(&mut self, value: &mut f32, to: f32, speed: f32) {
        let left = to - *value;
        if !self.motion || left.abs() < 0.002 {
            *value = to;
            return;
        }
        *value += left * (1.0 - (-self.seconds * speed).exp());
        self.animating = true;
    }

    /// Begin installing. The steps come back through `take_steps`.
    pub fn start(&mut self) {
        let (send, steps) = std::sync::mpsc::channel();
        let plan = self.plan.clone();
        std::thread::spawn(move || super::install(&plan, &send));
        self.steps = Some(steps);
        unsafe { SetTimer(self.hwnd, TIMER, 50, None) };
    }

    fn take_steps(&mut self) {
        let Some(steps) = self.steps.take() else { return };
        loop {
            match steps.try_recv() {
                Ok(Step::Copied(part)) => self.copied = part.min(0.9),
                Ok(Step::Runtime) => (self.copied, self.runtime) = (0.95, true),
                Ok(Step::Done) => {
                    (self.copied, self.installed) = (1.0, true);
                    self.bring_back();
                    break;
                }
                Ok(Step::Failed(e)) => {
                    self.failed = Some(e);
                    self.bring_back();
                    break;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.steps = Some(steps);
                    break;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.failed = Some("The installer stopped. Try again.".into());
                    break;
                }
            }
        }
        self.redraw();
    }

    /// The window has something to say: flash its button if it is not in front.
    fn bring_back(&self) {
        unsafe {
            KillTimer(self.hwnd, TIMER);
            if GetForegroundWindow() != self.hwnd {
                FlashWindow(self.hwnd, 1);
            }
        }
    }

    pub fn close(&self) {
        // A half-copied app is worse than one more second.
        if self.steps.is_none() {
            unsafe { DestroyWindow(self.hwnd) };
        }
    }

    pub fn minimize(&self) {
        unsafe { ShowWindow(self.hwnd, SW_MINIMIZE) };
    }

    /// Open the folder picker once this press is dealt with (`WM_ASK_FOLDER`).
    pub fn ask_later(&self, kind: Kind) {
        let which = KINDS.iter().position(|k| *k == kind).unwrap_or(0);
        unsafe { PostMessageW(self.hwnd, WM_ASK_FOLDER, which, 0) };
    }

    // ── Mouse and keys ──────────────────────────────────────────────

    fn under(&self, l: LPARAM) -> Option<Act> {
        let scale = unsafe { GetDpiForWindow(self.hwnd) } as f32 / 96.0;
        let (x, y) = ((l & 0xffff) as i16 as f32 / scale, ((l >> 16) & 0xffff) as i16 as f32 / scale);
        // The last one drawn is on top.
        self.spots.iter().rev().find(|(_, r, _)| r.holds(x, y)).map(|(act, ..)| *act)
    }

    fn key(&mut self, key: VIRTUAL_KEY) {
        match key {
            VK_TAB => {
                let back = unsafe { GetKeyState(i32::from(VK_SHIFT)) } < 0;
                let all: Vec<Act> = self.spots.iter().map(|(act, ..)| *act).collect();
                let now = self.focus.and_then(|f| all.iter().position(|a| *a == f));
                let next = match (now, back) {
                    (None, false) => 0,
                    (None, true) => all.len().saturating_sub(1),
                    (Some(i), false) => (i + 1) % all.len(),
                    (Some(i), true) => (i + all.len() - 1) % all.len(),
                };
                self.focus = all.get(next).copied();
            }
            VK_RETURN | VK_SPACE => {
                let wanted = self.focus.unwrap_or(Act::Main);
                if self.spots.iter().any(|(act, ..)| *act == wanted) {
                    self.act(wanted);
                }
            }
            VK_ESCAPE if self.page == Page::Folders => self.act(Act::Back),
            VK_ESCAPE => self.close(),
            _ => return,
        }
        self.redraw();
    }
}

/// Ask for a folder. `None` when the user closed the question.
fn ask_folder(hwnd: HWND, title: &str, start: &Path) -> Option<PathBuf> {
    use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER};
    use windows::Win32::UI::Shell::*;
    use windows_core::HSTRING;
    let asked = || -> windows_core::Result<PathBuf> {
        unsafe {
            let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            dialog.SetOptions(FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)?;
            dialog.SetTitle(&HSTRING::from(title))?;
            if let Some(there) = start.ancestors().find(|a| a.is_dir()) {
                let folder: windows_core::Result<IShellItem> =
                    SHCreateItemFromParsingName(&HSTRING::from(there.as_os_str()), None);
                if let Ok(folder) = folder {
                    let _ = dialog.SetFolder(&folder);
                }
            }
            dialog.Show(Some(windows::Win32::Foundation::HWND(hwnd)))?;
            let name = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = PathBuf::from(name.to_string().unwrap_or_default());
            CoTaskMemFree(Some(name.0.cast()));
            Ok(path)
        }
    };
    match asked() {
        Ok(path) => Some(path),
        Err(e) => {
            if e.code().0 != DIALOG_CLOSED {
                log::warn!(target: "setup", "the folder picker failed: {e}");
            }
            None
        }
    }
}

unsafe extern "system" fn on_message(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        // The page covers the whole window, frame and title bar too.
        WM_NCCALCSIZE if w != 0 => return 0,
        // Without a frame there is none to draw as active or not.
        WM_NCACTIVATE => return DefWindowProcW(hwnd, message, w, -1),
        WM_NCHITTEST => return HTCLIENT as LRESULT,
        WM_ERASEBKGND => return 1,
        WM_DESTROY => {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            PostQuitMessage(0);
            return 0;
        }
        _ => {}
    }
    let setup = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Setup;
    if setup.is_null() {
        return DefWindowProcW(hwnd, message, w, l);
    }
    match message {
        WM_PAINT => {
            ValidateRect(hwnd, std::ptr::null());
            (*setup).paint();
            0
        }
        WM_TIMER => {
            (*setup).take_steps();
            0
        }
        WM_MOUSEMOVE => {
            let over = (*setup).under(l);
            if !(*setup).tracking {
                let mut track = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                (*setup).tracking = TrackMouseEvent(&mut track) != 0;
            }
            if (*setup).hover != over {
                (*setup).hover = over;
                (*setup).redraw();
            }
            0
        }
        WM_MOUSELEAVE => {
            (*setup).tracking = false;
            (*setup).hover = None;
            (*setup).redraw();
            0
        }
        WM_SETCURSOR if (l & 0xffff) as u32 == HTCLIENT => {
            let mut at = POINT { x: 0, y: 0 };
            GetCursorPos(&mut at);
            ScreenToClient(hwnd, &mut at);
            let over = (*setup).under((at.x as u16 as isize) | ((at.y as u16 as isize) << 16));
            SetCursor(LoadCursorW(std::ptr::null_mut(), if over.is_some() { IDC_HAND } else { IDC_ARROW }));
            1
        }
        WM_LBUTTONDOWN => {
            (*setup).focus = None;
            (*setup).pressed = (*setup).under(l);
            if (*setup).pressed.is_some() {
                SetCapture(hwnd);
            } else {
                // Anywhere else moves the window.
                SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION as WPARAM, 0);
            }
            (*setup).redraw();
            0
        }
        WM_LBUTTONUP => {
            ReleaseCapture();
            let pressed = (*setup).pressed.take();
            (*setup).redraw();
            if let Some(act) = pressed.filter(|p| (*setup).under(l) == Some(*p)) {
                (*setup).act(act);
            }
            0
        }
        WM_KEYDOWN => {
            (*setup).key(w as VIRTUAL_KEY);
            0
        }
        // The picker runs its own loop, which comes back in here to paint. So nothing
        // of the window's state is held while it is open.
        WM_ASK_FOLDER => {
            let kind = KINDS[w.min(KINDS.len() - 1)];
            let (title, start) = (*setup).question(kind);
            if let Some(folder) = ask_folder(hwnd, title, &start) {
                (*setup).picked(kind, &folder);
            }
            0
        }
        WM_CLOSE => {
            (*setup).close();
            0
        }
        WM_SETTINGCHANGE | WM_THEMECHANGED => {
            (*setup).read_theme();
            (*setup).redraw();
            0
        }
        WM_DPICHANGED => {
            let to = *(l as *const RECT);
            let flags = SWP_NOZORDER | SWP_NOACTIVATE;
            SetWindowPos(hwnd, std::ptr::null_mut(), to.left, to.top, to.right - to.left, to.bottom - to.top, flags);
            if let Some(painter) = &mut (*setup).painter {
                painter.rescale((w & 0xffff) as f32 / 96.0);
            }
            (*setup).redraw();
            0
        }
        _ => DefWindowProcW(hwnd, message, w, l),
    }
}
