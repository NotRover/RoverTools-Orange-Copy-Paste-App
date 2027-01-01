//! Where the app keeps its data and its log, and moving them.
//!
//! Both stay in the standard folder, `{app_data}` as tauri resolves it from the
//! bundle identifier, until the user picks another one in Settings. The choice is
//! in `folders.json`, which never leaves the standard folder: it has to be found
//! before anything else is. Everything that wants the data folder asks
//! [`data_dir`], never tauri.
//!
//! Moving the data takes two steps, because the database is open while the app
//! runs. [`folders_move_data`] copies the large folders, writes down where to go
//! and restarts. [`settle`] runs at the next start before anything is opened: it
//! copies what is missing or has changed, checks the copy, and only then switches.
//! Until the switch the old folder is in use and untouched, so a move that fails
//! or is cut short costs nothing. The old copy goes once the new one has opened
//! ([`clear_leftovers`]).
//!
//! The log can move while the app runs, so it does ([`folders_set_logs`]).
//!
//! On Windows the setup window (`setup/`) asks for the same two folders before the
//! app is installed, with the same checks ([`before_install`]).

use parking_lot::{Mutex, RwLock};
use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tauri::{Emitter, Manager};

pub const FILE: &str = "folders.json";
/// Made inside a picked folder that already holds other things.
const DATA_NAME: &str = "Orange Copy Paste";
const LOGS_NAME: &str = "Orange Copy Paste Logs";
/// Free space a move leaves on the drive.
const HEADROOM: u64 = 200 * 1024 * 1024;
/// A drive can take a moment to appear when the app starts with the computer.
const DRIVE_WAIT: Duration = Duration::from_secs(10);

/// What a move copies while the app still runs: files that are written once.
const MEDIA: &[&str] = &["images", "thumbs", "received-files", "note-attachments"];
/// The folders in there that the webview may load files from.
const SERVED: &[&str] = &["images", "received-files", "note-attachments"];
/// SQLite makes this one again.
const SHARED_MEMORY: &str = "app.db-shm";

/// `folders.json`.
#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default)]
struct Saved {
    /// The data folder, when it is not the standard one.
    data: Option<PathBuf>,
    /// The log folder, when it is not `logs` in the data folder.
    logs: Option<PathBuf>,
    /// A move the next start finishes.
    next: Option<Next>,
    /// Old copies still to delete.
    leftovers: Vec<PathBuf>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Next {
    data: PathBuf,
    /// Use the data that is already there, and leave the old folder as it is.
    take: bool,
}

struct Active {
    home: PathBuf,
    data: PathBuf,
    logs: Option<PathBuf>,
}

static ACTIVE: RwLock<Option<Active>> = RwLock::new(None);
/// How the move this start finished went, for the notice.
static OUTCOME: Mutex<Option<Result<PathBuf, String>>> = Mutex::new(None);
static MOVING: AtomicBool = AtomicBool::new(false);
static CANCEL: AtomicBool = AtomicBool::new(false);

// ── Where things are ────────────────────────────────────────────────

/// The data folder. Before [`init`], as in tests, it is the standard one.
pub fn data_dir(app: &tauri::AppHandle) -> tauri::Result<PathBuf> {
    match ACTIVE.read().as_ref() {
        Some(a) => Ok(a.data.clone()),
        None => app.path().app_data_dir(),
    }
}

/// The log folder. `None` before [`init`].
pub fn logs_dir() -> Option<PathBuf> {
    ACTIVE.read().as_ref().map(|a| a.logs.clone().unwrap_or_else(|| default_logs(&a.data)))
}

fn default_logs(data: &Path) -> PathBuf {
    data.join(crate::logging::LOG_DIR)
}

/// Send the log to its folder, or to the one in the data folder when the chosen
/// one is not there.
pub fn attach_log() {
    let Some(dir) = logs_dir() else { return };
    if crate::logging::attach_file(&dir) {
        return;
    }
    let fallback = ACTIVE.read().as_ref().map(|a| default_logs(&a.data));
    if let Some(fallback) = fallback.filter(|f| *f != dir) {
        crate::logging::attach_file(&fallback);
        log::warn!(target: "storage", "the log folder {} is not available", dir.display());
    }
}

/// Let the webview load images and files from a data folder that is not the
/// standard one, which `tauri.conf.json` allows already.
pub fn allow_media(app: &tauri::AppHandle) {
    let Some(data) = ACTIVE.read().as_ref().filter(|a| a.data != a.home).map(|a| a.data.clone()) else {
        return;
    };
    for name in SERVED {
        if let Err(e) = app.asset_protocol_scope().allow_directory(data.join(name), true) {
            log::warn!(target: "storage", "{name} cannot be shown: {e}");
        }
    }
}

/// Whether this start finished a move, or tried to.
pub fn moved_now() -> bool {
    OUTCOME.lock().is_some()
}

/// Tell the user how the move went.
pub fn report_move(app: &tauri::AppHandle) {
    use crate::notifications::{raise_rolling, Notification, NotificationKind};
    let Some(outcome) = OUTCOME.lock().clone() else { return };
    let (title, body) = match outcome {
        Ok(dir) => ("Your data folder has changed", format!("It is now {}", dir.display())),
        Err(e) => ("Your data was not moved", format!("{e} Nothing was lost: the app still uses the old folder.")),
    };
    raise_rolling(app, Notification::new("data-folder-moved", NotificationKind::Reminder, title).with_body(body));
}

// ── Starting ────────────────────────────────────────────────────────

/// Read the choice. First thing in `run`, since the log needs it.
///
/// Panics when `folders.json` is there and cannot be read: going on would open an
/// empty app beside the user's data. The startup report shows the message.
pub fn init(identifier: &str) {
    let Some(home) = dirs::data_dir().map(|d| d.join(identifier)) else { return };
    let saved = read(&home).unwrap_or_else(|e| {
        panic!(
            "The file that says where your data is could not be read: {e}\n{}",
            home.join(FILE).display()
        )
    });
    activate(home, &saved);
}

fn activate(home: PathBuf, saved: &Saved) {
    let data = saved.data.clone().unwrap_or_else(|| home.clone());
    *ACTIVE.write() = Some(Active { home, data, logs: saved.logs.clone() });
}

/// Finish a move, and make sure the data folder is there. Before anything in the
/// folder is opened. `alone` says whether this is the only copy of the app running:
/// one that will hand over to another must leave its folders be. Returns `false`
/// when the folder is missing and the user chose to close the app.
pub fn settle(alone: impl FnOnce() -> bool) -> bool {
    let Some(home) = ACTIVE.read().as_ref().map(|a| a.home.clone()) else { return true };
    let Ok(mut saved) = read(&home) else { return true };
    let missing = saved.data.as_ref().is_some_and(|d| !d.is_dir());
    if (saved.next.is_none() && !missing) || !alone() {
        return true;
    }
    if let Some(next) = saved.next.take() {
        let outcome = finish_move(&home, &mut saved, &next);
        if outcome.is_err() {
            // Not tried again at every start.
            let _ = write(&home, &saved);
        }
        *OUTCOME.lock() = Some(outcome.map(|()| next.data));
    }
    if let Some(dir) = saved.data.clone() {
        if !wait_for(&dir) {
            if !ask_standard(&dir, &home) {
                return false;
            }
            saved.data = None;
            let _ = write(&home, &saved);
        }
    }
    activate(home, &saved);
    true
}

/// Copy what the first pass left, check it, and switch. `saved` changes only when
/// the switch is on disk.
fn finish_move(home: &Path, saved: &mut Saved, next: &Next) -> Result<(), String> {
    let from = saved.data.clone().unwrap_or_else(|| home.to_path_buf());
    let mut after = saved.clone();
    after.data = (next.data != home).then(|| next.data.clone());
    after.leftovers.retain(|l| *l != next.data);
    if next.take {
        if !has_data(&next.data) {
            return Err("The folder you chose has no data from this app any more.".into());
        }
    } else {
        let copied = copy_ours(&from, &next.data, &|_| true, true, &mut |_| true)
            .map_err(|e| format!("Copying failed: {e}."))
            .and_then(|()| check_database(&next.data));
        if let Err(e) = copied {
            remove_ours(&next.data);
            return Err(e);
        }
        after.leftovers.push(from);
    }
    write(home, &after).map_err(|e| {
        if !next.take {
            remove_ours(&next.data);
        }
        format!("The new folder could not be saved: {e}.")
    })?;
    *saved = after;
    Ok(())
}

fn check_database(dir: &Path) -> Result<(), String> {
    let path = dir.join(crate::storage::DB_FILE);
    if !path.exists() {
        return Ok(());
    }
    let verdict = rusqlite::Connection::open(&path)
        .and_then(|c| c.query_row("PRAGMA quick_check(1)", [], |r| r.get::<_, String>(0)));
    match verdict {
        Ok(v) if v == "ok" => Ok(()),
        Ok(v) => Err(format!("The copied database did not pass its check: {v}.")),
        Err(e) => Err(format!("The copied database did not open: {e}.")),
    }
}

/// Delete the old copies, once the database has opened from the new folder. In
/// the background: each new file is flushed to the drive before its old one goes.
pub fn clear_leftovers() {
    let Some((home, data)) = ACTIVE.read().as_ref().map(|a| (a.home.clone(), a.data.clone())) else {
        return;
    };
    std::thread::spawn(move || {
        let Ok(saved) = read(&home) else { return };
        for old in saved.leftovers.iter().filter(|l| !same(l, &data)) {
            flush(old, &data);
            remove_ours(old);
            log::info!(target: "storage", "removed the old data folder {}", old.display());
        }
        if !saved.leftovers.is_empty() {
            let _ = update(&home, |s| s.leftovers.retain(|l| !saved.leftovers.contains(l)));
        }
    });
}

/// Flush the copies of what is in `old`, so a power cut after the delete finds them.
fn flush(old: &Path, new: &Path) {
    for (rel, _) in files(old, &|_| true) {
        if let Ok(f) = std::fs::OpenOptions::new().write(true).open(new.join(rel)) {
            let _ = f.sync_all();
        }
    }
}

fn wait_for(dir: &Path) -> bool {
    let start = Instant::now();
    while !dir.is_dir() {
        if start.elapsed() > DRIVE_WAIT {
            if !ask(
                "Your data folder is not available",
                &format!(
                    "Your history and notes are in this folder:\n{}\n\n\
                     Connect the drive it is on, then press Yes to try again.",
                    dir.display()
                ),
            ) {
                return false;
            }
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    true
}

fn ask_standard(dir: &Path, home: &Path) -> bool {
    ask(
        "Use the standard data folder instead?",
        &format!(
            "The app opens without the history and notes in:\n{}\n\n\
             They are not deleted. To get them back, connect the drive and choose that folder \
             in Settings. The standard folder is:\n{}\n\n\
             Press No to close the app.",
            dir.display(),
            home.display()
        ),
    )
}

/// A yes or no question before any window exists.
fn ask(heading: &str, body: &str) -> bool {
    #[cfg(windows)]
    {
        use crate::runtime::platform::{dialog, DialogIcon};
        dialog(DialogIcon::Warning, heading, body, true)
    }
    #[cfg(not(windows))]
    {
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Warning)
            .set_title(heading)
            .set_description(body)
            .set_buttons(rfd::MessageButtons::YesNo)
            .show()
            == rfd::MessageDialogResult::Yes
    }
}

// ── The file ────────────────────────────────────────────────────────

fn read(home: &Path) -> Result<Saved, String> {
    use crate::settings_file::{read_map, ReadError};
    match read_map(&home.join(FILE)) {
        Ok(map) => serde_json::from_value(serde_json::Value::Object(map)).map_err(|e| e.to_string()),
        Err(ReadError::Absent) => Ok(Saved::default()),
        Err(ReadError::Unreadable(e) | ReadError::Malformed(e)) => Err(e),
    }
}

fn write(home: &Path, saved: &Saved) -> io::Result<()> {
    let path = home.join(FILE);
    if *saved == Saved::default() {
        return match std::fs::remove_file(&path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    let json = serde_json::to_vec_pretty(saved).map_err(io::Error::other)?;
    crate::health::write_atomic(&path, &json)
}

fn update(home: &Path, f: impl FnOnce(&mut Saved)) -> Result<(), String> {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _guard = ONE_AT_A_TIME.lock();
    let mut saved = read(home)?;
    f(&mut saved);
    write(home, &saved).map_err(|e| e.to_string())
}

// ── Copying ─────────────────────────────────────────────────────────

fn has_data(dir: &Path) -> bool {
    !crate::first_launch::is_first(dir)
}

/// Whether the app made this file or folder. Anything else in a data folder is
/// the user's, and a move neither copies nor deletes it.
fn ours(name: &str) -> bool {
    MEDIA.contains(&name)
        || name == crate::logging::LOG_DIR
        || name.starts_with("app.db-")
        || name.starts_with("app-backup.")
        || crate::first_launch::TRACES.iter().any(|t| name.starts_with(t))
}

/// Every file of ours under `dir` that `wanted` by its top name, with its size.
/// Paths are relative. Links are not followed.
fn files(dir: &Path, wanted: &dyn Fn(&str) -> bool) -> Vec<(PathBuf, u64)> {
    fn walk(root: &Path, rel: &Path, out: &mut Vec<(PathBuf, u64)>) {
        for entry in std::fs::read_dir(root.join(rel)).into_iter().flatten().flatten() {
            let rel = rel.join(entry.file_name());
            match entry.file_type() {
                Ok(t) if t.is_dir() => walk(root, &rel, out),
                Ok(t) if t.is_file() => out.push((rel, entry.metadata().map_or(0, |m| m.len()))),
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let Some(text) = name.to_str().filter(|n| ours(n) && wanted(n) && *n != SHARED_MEMORY) else {
            continue;
        };
        match entry.file_type() {
            Ok(t) if t.is_dir() => walk(dir, Path::new(text), &mut out),
            Ok(t) if t.is_file() => out.push((text.into(), entry.metadata().map_or(0, |m| m.len()))),
            _ => {}
        }
    }
    out
}

/// Copy the files of ours that `to` does not have as they are. With `exact`, what
/// is in `to` and no longer in `from` goes too. `progress` gets the bytes that are
/// over there so far, and stops the copy by returning `false`.
fn copy_ours(
    from: &Path,
    to: &Path,
    wanted: &dyn Fn(&str) -> bool,
    exact: bool,
    progress: &mut dyn FnMut(u64) -> bool,
) -> io::Result<()> {
    std::fs::create_dir_all(to)?;
    // A folder that cannot be listed must not pass for an empty one.
    std::fs::read_dir(from)?;
    let list = files(from, wanted);
    if exact {
        let keep: std::collections::HashSet<&Path> = list.iter().map(|(rel, _)| rel.as_path()).collect();
        for (rel, _) in files(to, wanted) {
            if !keep.contains(rel.as_path()) {
                std::fs::remove_file(to.join(rel))?;
            }
        }
        let _ = std::fs::remove_file(to.join(SHARED_MEMORY));
    }
    let mut done = 0;
    for (rel, size) in list {
        let (src, dst) = (from.join(&rel), to.join(&rel));
        if !unchanged(&src, &dst) {
            if let Some(parent) = dst.parent() {
                std::fs::create_dir_all(parent)?;
            }
            match copy_file(&src, &dst) {
                // Deleted in the app since it was listed.
                Err(e) if e.kind() == io::ErrorKind::NotFound && !src.exists() => {}
                other => other.map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", rel.display())))?,
            }
        }
        done += size;
        if !progress(done) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "stopped"));
        }
    }
    Ok(())
}

fn copy_file(src: &Path, dst: &Path) -> io::Result<()> {
    let meta = std::fs::metadata(src)?;
    if std::fs::copy(src, dst)? != meta.len() {
        return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the copy is not complete"));
    }
    // Windows copies the time with the file.
    #[cfg(not(windows))]
    std::fs::File::options().write(true).open(dst)?.set_modified(meta.modified()?)?;
    Ok(())
}

/// Same size and time. Two seconds of slack, which is what a FAT drive keeps.
fn unchanged(src: &Path, dst: &Path) -> bool {
    let (Ok(a), Ok(b)) = (std::fs::metadata(src), std::fs::metadata(dst)) else { return false };
    let (Ok(at), Ok(bt)) = (a.modified(), b.modified()) else { return false };
    let apart = at.duration_since(bt).unwrap_or_else(|e| e.duration());
    a.len() == b.len() && apart <= Duration::from_secs(2)
}

fn has_log(dir: &Path) -> bool {
    dir.join(crate::logging::LOG_FILE).is_file()
}

/// Delete what the app made in `dir`, and `dir` itself if that leaves it empty.
fn remove_ours(dir: &Path) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if !entry.file_name().to_str().is_some_and(ours) {
            continue;
        }
        let gone = match entry.file_type() {
            Ok(t) if t.is_dir() => std::fs::remove_dir_all(entry.path()),
            _ => std::fs::remove_file(entry.path()),
        };
        if let Err(e) = gone {
            log::warn!(target: "storage", "{} not removed: {e}", entry.path().display());
        }
    }
    let _ = std::fs::remove_dir(dir);
}

// ── Checking a folder ───────────────────────────────────────────────

/// `path` with its existing part resolved, so two ways to write it compare equal.
fn real(path: &Path) -> PathBuf {
    for up in path.ancestors() {
        if let Ok(base) = up.canonicalize() {
            return match path.strip_prefix(up) {
                Ok(rest) if !rest.as_os_str().is_empty() => base.join(rest),
                _ => base,
            };
        }
    }
    path.to_path_buf()
}

fn same(a: &Path, b: &Path) -> bool {
    real(a) == real(b)
}

fn inside(path: &Path, folder: &Path) -> bool {
    real(path).starts_with(real(folder))
}

fn is_empty(dir: &Path) -> bool {
    std::fs::read_dir(dir).map_or(true, |mut d| d.next().is_none())
}

/// The folder to use for a picked one: itself when it is empty or `has` ours
/// already, otherwise one of our own inside it. Never the root of a drive.
fn own_folder(picked: &Path, name: &str, has: impl Fn(&Path) -> bool) -> PathBuf {
    if picked.parent().is_some() && (is_empty(picked) || has(picked)) {
        picked.to_path_buf()
    } else {
        picked.join(name)
    }
}

/// Whether a file can be made in `dir`, or in the folder it will be made in.
fn writable(dir: &Path) -> bool {
    let Some(there) = dir.ancestors().find(|a| a.is_dir()) else { return false };
    let probe = there.join(format!(".orange-copy-paste-{}", uuid::Uuid::new_v4()));
    let made = std::fs::write(&probe, b"x").is_ok();
    let _ = std::fs::remove_file(&probe);
    made
}

/// A folder on another computer. SQLite cannot keep a shared database safe there.
fn on_network(path: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
        const DRIVE_REMOTE: u32 = 4;
        match path.components().next() {
            Some(Component::Prefix(p)) => match p.kind() {
                Prefix::UNC(..) | Prefix::VerbatimUNC(..) => true,
                Prefix::Disk(d) | Prefix::VerbatimDisk(d) => {
                    let root = [u16::from(d), u16::from(b':'), u16::from(b'\\'), 0];
                    unsafe { GetDriveTypeW(root.as_ptr()) == DRIVE_REMOTE }
                }
                _ => false,
            },
            _ => false,
        }
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        false
    }
}

/// Bytes free on the drive `path` is on, when the system says.
fn free_space(path: &Path) -> Option<u64> {
    let there = path.ancestors().find(|a| a.is_dir())?;
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
        let wide: Vec<u16> = there.as_os_str().encode_wide().chain(Some(0)).collect();
        let mut free = 0u64;
        let ok = unsafe {
            GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut())
        };
        (ok != 0).then_some(free)
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let path = std::ffi::CString::new(there.as_os_str().as_bytes()).ok()?;
        let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
        (unsafe { libc::statvfs(path.as_ptr(), &mut stat) } == 0)
            .then(|| (stat.f_bavail as u64).saturating_mul(stat.f_frsize as u64))
    }
}

/// What the user is asked to confirm.
#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Choice {
    path: PathBuf,
    /// It holds data from this app, which would be used instead of copying.
    has_data: bool,
    /// How much would be copied.
    bytes: u64,
}

/// Whether the data can go to `target`. The error is for the user.
fn vet_data(
    target: &Path,
    home: &Path,
    data: &Path,
    logs: Option<&Path>,
    leftovers: &[PathBuf],
    installed: Option<&Path>,
) -> Result<Choice, String> {
    if same(target, data) {
        return Err("Your data is already in this folder.".into());
    }
    if leftovers.iter().any(|l| same(l, target)) {
        return Err("The app is still clearing that folder after the last move. Try again in a minute.".into());
    }
    if inside(target, data) || logs.is_some_and(|l| inside(target, l)) {
        return Err("That folder is inside one the app already uses. Choose another one.".into());
    }
    vet_place(target, installed)?;
    if on_network(target) {
        return Err("A network folder cannot hold your data. Choose one on this computer.".into());
    }
    let has_data = has_data(target);
    // The standard folder is the app's own, whatever is left in it.
    if !has_data && !is_empty(target) && !same(target, home) {
        return Err(format!("There are already other files in {}. Choose another folder.", target.display()));
    }
    let bytes = files(data, &|_| true).iter().map(|(_, size)| size).sum();
    if let Some(free) = free_space(target).filter(|f| !has_data && *f < bytes + HEADROOM) {
        return Err(format!(
            "That drive does not have enough space. Your data takes {}, and {} is free.",
            crate::sync::format_bytes(bytes),
            crate::sync::format_bytes(free)
        ));
    }
    Ok(Choice { path: target.to_path_buf(), has_data, bytes })
}

/// The folder this copy of the app runs from.
fn installed_in() -> Option<PathBuf> {
    std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf))
}

fn vet_place(target: &Path, installed: Option<&Path>) -> Result<(), String> {
    if installed.is_some_and(|i| inside(target, i)) {
        return Err("That is the app's own folder, and an update could clear it. Choose another one.".into());
    }
    if !writable(target) {
        return Err("The app cannot save files in that folder. Choose another one.".into());
    }
    Ok(())
}

// ── Commands ────────────────────────────────────────────────────────

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    data: PathBuf,
    logs: PathBuf,
    data_standard: bool,
    logs_standard: bool,
}

fn active() -> Result<(PathBuf, PathBuf, Option<PathBuf>), String> {
    let guard = ACTIVE.read();
    let a = guard.as_ref().ok_or("The data folder is not known.")?;
    Ok((a.home.clone(), a.data.clone(), a.logs.clone()))
}

#[tauri::command]
pub fn folders_get() -> Result<View, String> {
    let (home, data, logs) = active()?;
    Ok(View {
        data_standard: data == home,
        logs_standard: logs.is_none(),
        logs: logs.unwrap_or_else(|| default_logs(&data)),
        data,
    })
}

/// Show the system's folder picker. `None` when the user closed it.
async fn pick(window: &tauri::WebviewWindow, title: &str, start: &Path) -> Option<PathBuf> {
    let picked = rfd::AsyncFileDialog::new()
        .set_parent(window)
        .set_title(title)
        .set_directory(start)
        .pick_folder()
        .await;
    picked.map(|f| f.path().to_path_buf())
}

/// Ask for a new data folder, or take the standard one, and say what moving there
/// means. `None` when the user closed the picker.
#[tauri::command]
pub async fn folders_choose_data(window: tauri::WebviewWindow, standard: bool) -> Result<Option<Choice>, String> {
    let (home, data, logs) = active()?;
    let target = if standard {
        home.clone()
    } else {
        match pick(&window, "Choose a data folder", &data).await {
            Some(picked) if same(&picked, &data) => picked,
            Some(picked) => own_folder(&picked, DATA_NAME, has_data),
            None => return Ok(None),
        }
    };
    blocking(move || {
        let leftovers = read(&home)?.leftovers;
        vet_data(&target, &home, &data, logs.as_deref(), &leftovers, installed_in().as_deref()).map(Some)
    })
    .await
}

#[derive(Serialize, Clone)]
struct Progress {
    done: u64,
    total: u64,
}

/// Copy the large folders, write down the move and restart. Returns only when it
/// did not get that far: `false` when the user stopped it.
#[tauri::command]
pub async fn folders_move_data(app: tauri::AppHandle, path: PathBuf, take: bool) -> Result<bool, String> {
    if MOVING.swap(true, Ordering::SeqCst) {
        return Err("Your data is already being moved.".into());
    }
    CANCEL.store(false, Ordering::SeqCst);
    let handle = app.clone();
    let ready = blocking(move || prepare_move(&handle, path, take)).await;
    MOVING.store(false, Ordering::SeqCst);
    if ready? {
        crate::health::restart(app).await;
    }
    Ok(false)
}

fn prepare_move(app: &tauri::AppHandle, path: PathBuf, take: bool) -> Result<bool, String> {
    let (home, data, logs) = active()?;
    let leftovers = read(&home)?.leftovers;
    let choice = vet_data(&path, &home, &data, logs.as_deref(), &leftovers, installed_in().as_deref())?;
    if choice.has_data != take {
        return Err("That folder has changed since you chose it. Choose it again.".into());
    }
    if !take {
        let mut last = Instant::now() - Duration::from_secs(1);
        let copied = copy_ours(&data, &path, &|n| MEDIA.contains(&n), false, &mut |done| {
            if last.elapsed() > Duration::from_millis(80) {
                last = Instant::now();
                let _ = app.emit("folders:copied", Progress { done, total: choice.bytes });
            }
            !CANCEL.load(Ordering::SeqCst)
        });
        if let Err(e) = copied {
            remove_ours(&path);
            return if CANCEL.load(Ordering::SeqCst) { Ok(false) } else { Err(format!("Copying failed: {e}.")) };
        }
    }
    update(&home, |s| s.next = Some(Next { data: path, take }))?;
    Ok(true)
}

#[tauri::command]
pub fn folders_stop_move() {
    CANCEL.store(true, Ordering::SeqCst);
}

/// Ask for a new log folder, or take the standard one, and move the log there at
/// once. `false` when the user closed the picker.
#[tauri::command]
pub async fn folders_set_logs(window: tauri::WebviewWindow, standard: bool) -> Result<bool, String> {
    let (home, data, logs) = active()?;
    let now = logs.unwrap_or_else(|| default_logs(&data));
    let target = if standard {
        default_logs(&data)
    } else {
        match pick(&window, "Choose a log folder", &now).await {
            Some(picked) if same(&picked, &data) => default_logs(&data),
            Some(picked) => own_folder(&picked, LOGS_NAME, has_log),
            None => return Ok(false),
        }
    };
    blocking(move || {
        let standard = same(&target, &default_logs(&data));
        if same(&target, &now) {
            return Err("The log is already in this folder.".into());
        }
        if !standard && inside(&target, &data) {
            return Err("That folder is inside your data folder. Choose another one.".into());
        }
        vet_place(&target, installed_in().as_deref())?;
        crate::logging::move_to(&target).map_err(|e| format!("The log could not be moved: {e}."))?;
        let chosen = (!standard).then(|| target.clone());
        update(&home, |s| s.logs = chosen.clone())?;
        if let Some(a) = ACTIVE.write().as_mut() {
            a.logs = chosen;
        }
        Ok(true)
    })
    .await
}

// ── Before the app is installed, and after ──────────────────────────

/// The folders the setup window offers and saves. Nothing is open yet, so the
/// choice is only written down. Data that is there already stays where it is:
/// moving it is for Settings, which can show how far the copy is.
#[cfg(windows)]
pub mod before_install {
    use super::*;

    /// `None` is the standard folder.
    #[derive(Default, Clone, Debug, PartialEq)]
    pub struct Places {
        pub data: Option<PathBuf>,
        pub logs: Option<PathBuf>,
    }

    /// What is saved now, and whether there is data from this app already.
    pub fn now(home: &Path) -> Result<(Places, bool), String> {
        let saved = read(home)?;
        let used = saved.data.is_some() || saved.next.is_some() || has_data(home);
        Ok((Places { data: saved.data, logs: saved.logs }, used))
    }

    /// The data folder for a picked one, and whether it holds data from this app
    /// that would be used.
    pub fn data(picked: &Path, home: &Path, now: &Places, app: &Path) -> Result<(Option<PathBuf>, bool), String> {
        let target = own_folder(picked, DATA_NAME, has_data);
        if same(&target, home) {
            return Ok((None, false));
        }
        let choice = vet_data(&target, home, home, now.logs.as_deref(), &[], Some(app))?;
        Ok((Some(target), choice.has_data))
    }

    /// The log folder for a picked one.
    pub fn logs(picked: &Path, home: &Path, now: &Places, app: &Path) -> Result<Option<PathBuf>, String> {
        let data = now.data.as_deref().unwrap_or(home);
        if same(picked, data) || same(picked, &default_logs(data)) {
            return Ok(None);
        }
        let target = own_folder(picked, LOGS_NAME, has_log);
        if inside(&target, data) {
            return Err("That folder is inside your data folder. Choose another one.".into());
        }
        vet_place(&target, Some(app))?;
        Ok(Some(target))
    }

    /// The folder to install in for a picked one. `bytes` is the size of the app.
    pub fn app(
        picked: &Path,
        name: &str,
        home: &Path,
        now: &Places,
        bytes: u64,
        has_app: impl Fn(&Path) -> bool,
    ) -> Result<PathBuf, String> {
        let target = own_folder(picked, name, has_app);
        // The standard folder too: `folders.json` stays there when the data is elsewhere.
        let kept = [Some(home), now.data.as_deref(), now.logs.as_deref()];
        if kept.into_iter().flatten().any(|k| inside(&target, k) || inside(k, &target)) {
            return Err("The app cannot share a folder with your data or logs. Choose another one.".into());
        }
        if !writable(&target) {
            return Err("You cannot install in that folder without an administrator. Choose another one.".into());
        }
        if on_network(&target) {
            return Err("The app cannot be installed in a network folder. Choose one on this computer.".into());
        }
        if let Some(free) = free_space(&target).filter(|f| *f < bytes + HEADROOM) {
            return Err(format!(
                "That drive does not have enough space: {} is free.",
                crate::sync::format_bytes(free)
            ));
        }
        Ok(target)
    }

    /// How much is free on the drive `dir` is on, in words.
    pub fn free_on_drive(dir: &Path) -> Option<String> {
        use std::path::Component;
        let free = free_space(dir)?;
        let Some(Component::Prefix(drive)) = dir.components().next() else { return None };
        let gigabytes = free as f64 / (1024.0 * 1024.0 * 1024.0);
        Some(format!("{gigabytes:.0} GB free on {}", drive.as_os_str().to_string_lossy()))
    }

    /// Write the choice down and make the folders.
    pub fn save(home: &Path, places: &Places) -> Result<(), String> {
        if now(home)?.0 == *places {
            return Ok(());
        }
        for dir in [&places.data, &places.logs].into_iter().flatten() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{} could not be made: {e}.", dir.display()))?;
        }
        std::fs::create_dir_all(home).map_err(|e| e.to_string())?;
        update(home, |s| {
            s.data = places.data.clone();
            s.logs = places.logs.clone();
        })
    }
}

/// Delete the data and the log the user put in folders of their own, for an
/// uninstall that deletes the app's data. The uninstaller deletes the standard
/// folder itself, and does not know about these.
#[cfg(windows)]
pub fn remove_chosen(home: &Path) {
    let Ok(saved) = read(home) else { return };
    for data in saved.data.iter().chain(&saved.leftovers) {
        remove_ours(data);
    }
    if let Some(logs) = &saved.logs {
        crate::logging::remove_from(logs);
        let _ = std::fs::remove_dir(logs);
    }
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    struct Dir(PathBuf);
    impl Dir {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("ocp-folders-{}", uuid::Uuid::new_v4()));
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
        /// A data folder with a database and one of each kind of file.
        fn filled(&self, name: &str) -> PathBuf {
            let dir = self.0.join(name);
            for sub in ["images", "received-files/x/inner", "note-attachments/files", "logs"] {
                fs::create_dir_all(dir.join(sub)).unwrap();
            }
            for (file, body) in [
                ("images/a.png", "picture"),
                ("received-files/x/inner/b.txt", "received"),
                ("note-attachments/files/c.pdf", "attached"),
                ("logs/app.log", "log"),
                ("settings.json", "{}"),
                ("mine.txt", "not ours"),
            ] {
                fs::write(dir.join(file), body).unwrap();
            }
            let db = rusqlite::Connection::open(dir.join("app.db")).unwrap();
            db.execute_batch("PRAGMA journal_mode = WAL; CREATE TABLE t (v TEXT); INSERT INTO t VALUES ('kept');")
                .unwrap();
            dir
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn row(dir: &Path) -> String {
        rusqlite::Connection::open(dir.join("app.db"))
            .unwrap()
            .query_row("SELECT v FROM t", [], |r| r.get(0))
            .unwrap()
    }

    fn moving(to: &Path) -> Next {
        Next { data: to.to_path_buf(), take: false }
    }

    #[test]
    fn a_move_copies_all_of_ours_and_keeps_the_old_folder_until_cleared() {
        let t = Dir::new();
        let (home, to) = (t.filled("home"), t.0.join("new"));
        let mut saved = Saved::default();
        finish_move(&home, &mut saved, &moving(&to)).unwrap();

        assert_eq!(saved.data.as_deref(), Some(to.as_path()));
        assert_eq!(saved.leftovers, [home.clone()]);
        assert_eq!(read(&home).unwrap(), saved);
        for file in ["images/a.png", "received-files/x/inner/b.txt", "note-attachments/files/c.pdf", "logs/app.log", "settings.json"] {
            assert_eq!(fs::read(to.join(file)).unwrap(), fs::read(home.join(file)).unwrap(), "{file}");
        }
        assert_eq!(row(&to), "kept");
        assert!(!to.join("mine.txt").exists(), "not ours to copy");

        remove_ours(&home);
        assert!(!home.join("app.db").exists() && !home.join("images").exists());
        assert!(home.join("mine.txt").exists() && home.join(FILE).exists(), "these stay");
    }

    /// Between the two passes the app still runs: one image is deleted, one comes
    /// in, and the database changes.
    #[test]
    fn the_second_pass_brings_the_copy_up_to_date() {
        let t = Dir::new();
        let (home, to) = (t.filled("home"), t.0.join("new"));
        copy_ours(&home, &to, &|n| MEDIA.contains(&n), false, &mut |_| true).unwrap();
        assert!(!to.join("app.db").exists(), "the open database is not copied");

        fs::remove_file(home.join("images/a.png")).unwrap();
        fs::write(home.join("images/new.png"), "later").unwrap();
        fs::write(home.join("received-files/x/inner/b.txt"), "received, then edited").unwrap();
        finish_move(&home, &mut Saved::default(), &moving(&to)).unwrap();
        assert!(!to.join("images/a.png").exists());
        assert_eq!(fs::read_to_string(to.join("images/new.png")).unwrap(), "later");
        assert_eq!(fs::read_to_string(to.join("received-files/x/inner/b.txt")).unwrap(), "received, then edited");
    }

    #[test]
    fn a_broken_copy_changes_nothing() {
        let t = Dir::new();
        let (home, to) = (t.filled("home"), t.0.join("new"));
        fs::write(home.join("app.db-wal"), b"").unwrap();
        fs::write(home.join("app.db"), vec![7u8; 9000]).unwrap();
        let mut saved = Saved::default();
        let e = finish_move(&home, &mut saved, &moving(&to)).unwrap_err();
        assert!(e.contains("database"), "{e}");
        assert_eq!(saved, Saved::default());
        assert!(home.join("images/a.png").exists());
        assert!(!to.exists(), "the half-made copy is gone");
    }

    #[test]
    fn a_source_that_is_gone_is_not_an_empty_move() {
        let t = Dir::new();
        let home = t.0.join("home");
        let mut saved = Saved { data: Some(t.0.join("unplugged")), ..Saved::default() };
        assert!(finish_move(&home, &mut saved, &moving(&t.0.join("new"))).is_err());
        assert!(saved.leftovers.is_empty());
    }

    #[test]
    fn data_that_is_there_already_is_used_as_it_is() {
        let t = Dir::new();
        let (home, other) = (t.filled("home"), t.filled("other"));
        fs::write(other.join("images/only-here.png"), "x").unwrap();
        let mut saved = Saved::default();
        finish_move(&home, &mut saved, &Next { data: other.clone(), take: true }).unwrap();
        assert_eq!(saved.data, Some(other.clone()));
        assert!(saved.leftovers.is_empty() && home.join("app.db").exists(), "the old data stays");
        assert!(other.join("images/only-here.png").exists());

        // And back again: the standard folder is no entry in the file.
        finish_move(&home, &mut saved, &Next { data: home.clone(), take: true }).unwrap();
        assert_eq!(saved, Saved::default());
        assert!(!home.join(FILE).exists());
    }

    #[test]
    fn a_stopped_copy_ends() {
        let t = Dir::new();
        let (home, to) = (t.filled("home"), t.0.join("new"));
        let e = copy_ours(&home, &to, &|_| true, false, &mut |_| false).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::Interrupted);
    }

    #[test]
    fn a_picked_folder_is_used_itself_only_when_it_is_empty_or_ours() {
        let t = Dir::new();
        let (empty, full, ours) = (t.0.join("empty"), t.0.join("full"), t.filled("ours"));
        fs::create_dir_all(&empty).unwrap();
        fs::create_dir_all(full.join("photos")).unwrap();
        assert_eq!(own_folder(&empty, DATA_NAME, has_data), empty);
        assert_eq!(own_folder(&full, DATA_NAME, has_data), full.join(DATA_NAME));
        assert_eq!(own_folder(&ours, DATA_NAME, has_data), ours);
        let root = t.0.ancestors().last().unwrap();
        assert_eq!(own_folder(root, DATA_NAME, |_| true), root.join(DATA_NAME));
    }

    #[test]
    fn a_folder_that_will_not_do_is_refused_with_a_reason() {
        let t = Dir::new();
        let data = t.filled("data");
        let logs = t.0.join("my logs");
        fs::create_dir_all(&logs).unwrap();
        let full = t.0.join("full");
        fs::create_dir_all(full.join("photos")).unwrap();
        let clearing = t.0.join("old");
        let home = t.0.join("home");
        fs::create_dir_all(home.join("something else")).unwrap();
        let vet = |p: &Path| vet_data(p, &home, &data, Some(&logs), std::slice::from_ref(&clearing), installed_in().as_deref());
        let refused = |p: &Path| vet(p).unwrap_err();

        assert!(refused(&data).contains("already in this folder"));
        assert!(refused(&data.join("images").join("sub")).contains("inside"));
        assert!(refused(&logs.join("sub")).contains("inside"));
        assert!(refused(&full).contains("other files"));
        assert!(refused(&clearing).contains("still clearing"));
        let exe = std::env::current_exe().unwrap();
        assert!(refused(&exe.parent().unwrap().join("data")).contains("app's own folder"));
        #[cfg(windows)]
        assert!(on_network(Path::new(r"\\server\share\data")));

        let ok = vet(&t.0.join("new")).unwrap();
        assert!(!ok.has_data && ok.bytes > 0);
        assert!(!t.0.join("new").exists(), "checking makes nothing");
        assert!(!vet(&home).unwrap().has_data, "the way back is always open");
        assert!(vet(&t.filled("other")).unwrap().has_data);
    }

    #[cfg(windows)]
    #[test]
    fn the_folders_picked_before_an_install_are_the_ones_the_app_opens() {
        use before_install::{app, data, logs, now, save, Places};
        let t = Dir::new();
        let (home, program, full) = (t.0.join("home"), t.0.join("program"), t.0.join("full"));
        fs::create_dir_all(full.join("photos")).unwrap();
        assert_eq!(now(&home).unwrap(), (Places::default(), false));

        // The standard folder is no choice, and a full one gets a folder of ours.
        let mut places = Places::default();
        assert_eq!(data(&home, &home, &places, &program).unwrap(), (None, false));
        assert_eq!(data(&full, &home, &places, &program).unwrap(), (Some(full.join(DATA_NAME)), false));
        assert_eq!(data(&t.filled("before"), &home, &places, &program).unwrap(), (Some(t.0.join("before")), true));
        assert!(data(&program.join("x"), &home, &places, &program).unwrap_err().contains("app's own folder"));

        places.data = Some(full.join(DATA_NAME));
        assert_eq!(logs(&full.join(DATA_NAME), &home, &places, &program).unwrap(), None, "the usual place");
        assert!(logs(&full.join(DATA_NAME).join("x"), &home, &places, &program).unwrap_err().contains("inside"));
        places.logs = logs(&full, &home, &places, &program).unwrap();
        assert_eq!(places.logs, Some(full.join(LOGS_NAME)));

        let place = |p: &Path| app(p, "App", &home, &places, 1, |_| false);
        assert!(place(&full.join(DATA_NAME)).is_err() && place(&home).is_err());
        assert_eq!(place(&full).unwrap(), full.join("App"));

        save(&home, &places).unwrap();
        assert!(full.join(DATA_NAME).is_dir() && full.join(LOGS_NAME).is_dir());
        assert_eq!(now(&home).unwrap(), (places, true));
    }

    #[cfg(windows)]
    #[test]
    fn an_uninstall_removes_only_what_the_app_made() {
        let t = Dir::new();
        let (home, chosen, logs) = (t.0.join("home"), t.filled("chosen"), t.0.join("logs"));
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&logs).unwrap();
        fs::write(logs.join("app.log"), "x").unwrap();
        fs::write(logs.join("app.log.1"), "x").unwrap();
        fs::write(logs.join("other.log"), "x").unwrap();
        write(&home, &Saved { data: Some(chosen.clone()), logs: Some(logs.clone()), ..Saved::default() }).unwrap();
        remove_chosen(&home);
        assert!(!chosen.join("app.db").exists() && !chosen.join("images").exists());
        assert!(chosen.join("mine.txt").exists(), "not ours");
        let left: Vec<_> = fs::read_dir(&logs).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(left, ["other.log"]);
    }

    #[test]
    fn free_space_is_known() {
        assert!(free_space(&std::env::temp_dir().join("not there yet")).is_some_and(|f| f > 0));
    }

    #[test]
    fn a_broken_file_is_an_error_and_a_missing_one_is_the_standard() {
        let t = Dir::new();
        assert_eq!(read(&t.0).unwrap(), Saved::default());
        fs::write(t.0.join(FILE), "{ not json").unwrap();
        assert!(read(&t.0).is_err());
    }
}
