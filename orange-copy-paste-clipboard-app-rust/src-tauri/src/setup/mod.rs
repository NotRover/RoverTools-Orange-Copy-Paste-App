//! The window the installer shows on Windows, and what it does.
//!
//! The installer is still tauri's NSIS one. `windows/installer-hooks.nsh` unpacks the
//! app before any page is shown and runs it with [`FLAG`], which comes here instead of
//! starting the app. The user picks the folders, and [`install`] runs the same
//! installer again, silent this time. So there is one way files get installed, the one
//! updates use as well, and this window only asks and shows.
//!
//! When the window cannot be used, [`STANDARD_PAGES`] tells the installer to show its
//! own pages: they can be read aloud and follow a high contrast theme, which a window
//! that is drawn by hand cannot.
//!
//! - `window.rs`: the window, mouse and keys
//! - `pages.rs`: what is on each page
//! - `paint.rs`: drawing
//! - `icons.rs`: the icons

mod icons;
mod pages;
mod paint;
mod window;

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
use winreg::RegKey;

use crate::folders::before_install::{self, Places};

/// `--setup-window <the installer>`, from the installer.
const FLAG: &str = "--setup-window";
/// From the uninstaller, when "Delete the application data" is ticked.
const REMOVE_DATA_FLAG: &str = "--remove-data";

/// The exit code for "show your own pages instead". Anything but 0 does.
const STANDARD_PAGES: i32 = 3;
/// Install without pages.
const SILENT: &str = "/S";
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";

/// Do what the launch arguments ask and return the exit code. `None` when they are
/// not for this.
pub fn run(args: &[String], config: &tauri::Config, version: &semver::Version) -> Option<i32> {
    let after = |flag: &str| args.iter().position(|a| a == flag).map(|i| args.get(i + 1));
    let home = dirs::data_dir()?.join(&config.identifier);
    if after(REMOVE_DATA_FLAG).is_some() {
        crate::folders::remove_chosen(&home);
        return Some(0);
    }
    let installer = after(FLAG)?;
    let plan = installer.and_then(|i| Plan::new(PathBuf::from(i), home, config, version));
    Some(match plan {
        Some(plan) if window::usable() => window::show(plan).unwrap_or(STANDARD_PAGES),
        _ => STANDARD_PAGES,
    })
}

/// An app that is installed already, compared with the one in this installer.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Before {
    Nothing,
    Older,
    Same,
    Newer,
}

/// What will be installed, and where.
#[derive(Clone)]
pub struct Plan {
    /// The installer that is open now.
    installer: PathBuf,
    /// `Orange Copy Paste`: the folder, the shortcuts and the registry key.
    product: String,
    version: String,
    before: Before,
    /// The version `before` is about.
    old_version: String,
    /// The app was there when the window opened, and runs.
    standard_app: PathBuf,
    app: PathBuf,
    /// The app's standard data folder.
    home: PathBuf,
    places: Places,
    /// There is data from this app, which stays where it is.
    has_data: bool,
    /// The data folder that was picked holds data already.
    takes_data: bool,
    /// A desktop shortcut was there.
    had_shortcut: bool,
}

impl Plan {
    /// `None` when the folder choice that is saved cannot be read.
    fn new(installer: PathBuf, home: PathBuf, config: &tauri::Config, version: &semver::Version) -> Option<Self> {
        let product = config.product_name.clone()?;
        let (places, has_data) = before_install::now(&home).ok()?;
        let standard_app = dirs::data_local_dir()?.join(&product);
        let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey(format!(r"{UNINSTALL_KEY}\{product}")).ok();
        let value = |name: &str| key.as_ref().and_then(|k| k.get_value::<String, _>(name).ok());
        let old_version = value("DisplayVersion").unwrap_or_default();
        let installed = value("InstallLocation").map(|p| PathBuf::from(p.trim_matches('"')));
        let before = match (&installed, old_version.parse::<semver::Version>()) {
            (None, _) => Before::Nothing,
            (_, Ok(old)) if old == *version => Before::Same,
            (_, Ok(old)) if old > *version => Before::Newer,
            _ => Before::Older,
        };
        let mut plan = Self {
            installer,
            version: version.to_string(),
            before,
            old_version,
            app: installed.unwrap_or_else(|| standard_app.clone()),
            standard_app,
            home,
            places,
            has_data,
            takes_data: false,
            had_shortcut: false,
            product,
        };
        plan.had_shortcut = plan.shortcut().is_some_and(|s| s.exists());
        Some(plan)
    }

    /// The app is not installed, so the folders can be picked and the two switches
    /// are shown.
    fn fresh(&self) -> bool {
        self.before == Before::Nothing
    }

    fn data(&self) -> &Path {
        self.places.data.as_deref().unwrap_or(&self.home)
    }

    fn exe(&self) -> PathBuf {
        self.app.join(exe_name())
    }

    fn standard_folders(&self) -> bool {
        self.app == self.standard_app && self.places == Places::default()
    }

    fn pick_app(&mut self, picked: &Path) -> Result<(), String> {
        let has_app = |dir: &Path| dir.join(exe_name()).is_file();
        self.app = before_install::app(picked, &self.product, &self.home, &self.places, own_size(), has_app)?;
        Ok(())
    }

    fn pick_data(&mut self, picked: &Path) -> Result<(), String> {
        (self.places.data, self.takes_data) =
            before_install::data(picked, &self.home, &self.places, &self.app)?;
        Ok(())
    }

    fn pick_logs(&mut self, picked: &Path) -> Result<(), String> {
        self.places.logs = before_install::logs(picked, &self.home, &self.places, &self.app)?;
        Ok(())
    }

    // ── The two switches ────────────────────────────────────────────

    fn shortcut(&self) -> Option<PathBuf> {
        Some(dirs::desktop_dir()?.join(format!("{}.lnk", self.product)))
    }

    /// The installer makes both shortcuts alike, so the desktop one is a copy of the
    /// one in the Start menu.
    fn set_shortcut(&self, on: bool) -> bool {
        let Some(shortcut) = self.shortcut() else { return false };
        if !on {
            return std::fs::remove_file(&shortcut).is_ok() || !shortcut.exists();
        }
        let start_menu = dirs::data_dir().map(|d| d.join(r"Microsoft\Windows\Start Menu\Programs"));
        shortcut.exists()
            || start_menu.is_some_and(|m| std::fs::copy(m.join(format!("{}.lnk", self.product)), &shortcut).is_ok())
    }

    /// The same entry the app's own switch in Settings writes. The app turns it on at
    /// its first launch, so "off" is also left for that launch to find.
    fn set_startup(&self, on: bool) -> bool {
        let Ok(run) = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(RUN_KEY, KEY_READ | KEY_WRITE)
        else {
            return false;
        };
        let mark = self.data().join(crate::first_launch::NO_STARTUP);
        if on {
            let _ = std::fs::remove_file(mark);
            return run.set_value(&self.product, &format!("{} ", self.exe().display())).is_ok();
        }
        let _ = run.delete_value(&self.product);
        if !crate::first_launch::is_first(self.data()) {
            return true;
        }
        std::fs::create_dir_all(self.data()).is_ok() && std::fs::write(mark, b"").is_ok()
    }

    /// Open the app the way a click in Explorer does, so it does not run as an
    /// administrator when the installer does.
    fn open_app(&self) {
        let explorer = std::env::var_os("WINDIR").map(|w| Path::new(&w).join("explorer.exe"));
        let _ = Command::new(explorer.unwrap_or_else(|| "explorer.exe".into())).arg(self.exe()).spawn();
    }
}

/// The installed program has this copy's name, which the installer passes on.
fn exe_name() -> &'static str {
    concat!(env!("CARGO_PKG_NAME"), ".exe")
}

/// This program is the one being installed, so it says how big that is.
fn own_size() -> u64 {
    std::env::current_exe().and_then(std::fs::metadata).map_or(0, |m| m.len())
}

// ── Installing ──────────────────────────────────────────────────────

pub enum Step {
    /// How much of the app is in place, 0 to 1.
    Copied(f32),
    /// Looking for the Microsoft Edge WebView2 Runtime.
    Runtime,
    Done,
    /// For the user.
    Failed(String),
}

/// Install, and report each step. On a thread of its own.
fn install(plan: &Plan, steps: &Sender<Step>) {
    let result = copy(plan, steps).and_then(|()| {
        before_install::save(&plan.home, &plan.places)
            .map_err(|e| format!("The app is installed, but your folders were not saved. {e}"))
    });
    if let Err(e) = result {
        let _ = steps.send(Step::Failed(e));
        return;
    }
    // A silent install always makes the shortcut. Someone who deleted theirs does not
    // want it back.
    if plan.fresh() {
        plan.set_startup(true);
    } else if !plan.had_shortcut {
        plan.set_shortcut(false);
    }
    let _ = steps.send(Step::Runtime);
    crate::runtime::webview_runtime::ensure();
    let _ = steps.send(Step::Done);
}

/// Run the installer without its pages. It closes the app if that is open.
fn copy(plan: &Plan, steps: &Sender<Step>) -> Result<(), String> {
    let exe = plan.exe();
    let started = Instant::now();
    let mut child = Command::new(&plan.installer)
        .arg(SILENT)
        // Last and without quotes, whatever is in it: that is how NSIS reads it.
        .raw_arg(format!("/D={}", plan.app.display()))
        .spawn()
        .map_err(|e| format!("The installer could not be started: {e}."))?;
    let size = own_size();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(e) => return Err(format!("The installer could not be followed: {e}.")),
        }
        // An old copy keeps its size until the new one starts to replace it.
        let here = std::fs::metadata(&exe).map_or(0, |m| m.len());
        if here < size || started.elapsed() > Duration::from_millis(400) {
            let _ = steps.send(Step::Copied(here as f32 / size.max(1) as f32));
        }
        std::thread::sleep(Duration::from_millis(30));
    };
    // A silent install can leave a file it was not allowed to replace.
    let same = || Some(std::fs::read(&exe).ok()? == std::fs::read(std::env::current_exe().ok()?).ok()?);
    if status.success() && same() == Some(true) {
        return Ok(());
    }
    Err(if plan.fresh() {
        format!("The app could not be copied to {}. Try another folder.", plan.app.display())
    } else {
        "The app could not be replaced. Close Orange Copy Paste, then try again.".into()
    })
}
