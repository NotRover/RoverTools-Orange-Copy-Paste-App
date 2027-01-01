//! What the setup window shows: the steps on the left, the page on the right, and the
//! big button, which stays in place and fills while the app installs.

use std::path::{Path, PathBuf};

use windows_core::Result;

use super::paint::{font, rect, Color, Font, Painter, Rect};
use super::window::Setup;
use super::{icons, Before};
use crate::folders::before_install::free_on_drive;

pub const WIDTH: f32 = 720.0;
pub const HEIGHT: f32 = 470.0;
/// The steps.
const SIDE: f32 = 214.0;
/// The page, without the space around it.
const LEFT: f32 = SIDE + 24.0;
const WIDE: f32 = WIDTH - LEFT - 24.0;
const BUTTON: Rect = rect(LEFT, HEIGHT - 70.0, WIDE, 50.0);
const BACK_WIDE: f32 = 96.0;
const ROW: f32 = 62.0;
/// Between joined rows, as `--gap-joined` in the app.
const SEAM: f32 = 2.0;

const TITLE: Font = font(260, 700);
const BRAND: Font = font(140, 700);
const STRONG: Font = font(140, 600);
const BIG: Font = font(160, 600).centered();
const SMALL_BUTTON: Font = font(130, 600).centered();
const BODY: Font = font(140, 400).wrapped();
const NOTE: Font = font(125, 400);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Welcome,
    Folders,
    Install,
    Ready,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Kind {
    App,
    Data,
    Logs,
}

pub const KINDS: [Kind; 3] = [Kind::App, Kind::Data, Kind::Logs];

/// Something that can be pressed.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Act {
    Minimize,
    Close,
    Welcome,
    Folders,
    Change(Kind),
    Reset(Kind),
    Shortcut,
    Startup,
    Back,
    Main,
}

struct Colors {
    back: Color,
    side: Color,
    row: Color,
    fill: Color,
    text: Color,
    soft: Color,
    accent: Color,
    on_accent: Color,
    danger: Color,
}

const ACCENT: u32 = 0xff3e1c;
const fn solid(rgb: u32) -> Color {
    Color(rgb, 1.0)
}
/// The website's colors, which are the app's.
const DARK: Colors = Colors {
    back: solid(0x0e0e0e),
    side: solid(0x181818),
    row: solid(0x1c1c1c),
    fill: solid(0x2d2d2d),
    text: solid(0xf0f0f0),
    soft: solid(0xa5a5a5),
    accent: solid(ACCENT),
    on_accent: solid(0xffffff),
    danger: solid(0xff5459),
};
const LIGHT: Colors = Colors {
    back: solid(0xf0f0f0),
    side: solid(0xfafafa),
    row: solid(0xffffff),
    fill: solid(0xe2e2e2),
    text: solid(0x111111),
    soft: solid(0x555555),
    accent: solid(ACCENT),
    on_accent: solid(0xffffff),
    danger: solid(0xcc0011),
};

impl Setup {
    fn colors(&self) -> &'static Colors {
        if self.light { &LIGHT } else { &DARK }
    }

    fn go(&mut self, page: Page) {
        if self.page != page {
            self.page = page;
            self.focus = None;
            self.refused = None;
            self.moving.insert("page", 0.0);
        }
    }

    // ── What the presses do ─────────────────────────────────────────

    pub fn act(&mut self, act: Act) {
        match act {
            Act::Minimize => self.minimize(),
            Act::Close => self.close(),
            Act::Welcome | Act::Back => self.go(Page::Welcome),
            Act::Folders => self.go(Page::Folders),
            Act::Change(kind) => self.ask_later(kind),
            Act::Reset(Kind::App) => {
                self.plan.app = self.plan.standard_app.clone();
                self.refused = None;
            }
            Act::Reset(Kind::Data) => {
                (self.plan.places.data, self.plan.takes_data) = (None, false);
                self.refused = None;
            }
            Act::Reset(Kind::Logs) => {
                self.plan.places.logs = None;
                self.refused = None;
            }
            Act::Shortcut => {
                if self.plan.set_shortcut(!self.shortcut) {
                    self.shortcut = !self.shortcut;
                }
            }
            Act::Startup => {
                if self.plan.set_startup(!self.startup) {
                    self.startup = !self.startup;
                }
            }
            Act::Main => match self.page {
                Page::Welcome | Page::Folders => {
                    (self.failed, self.copied, self.runtime) = (None, 0.0, false);
                    self.moving.insert("copied", 0.0);
                    self.go(Page::Install);
                    self.start();
                }
                Page::Install if self.failed.is_some() => {
                    self.go(if self.plan.fresh() { Page::Folders } else { Page::Welcome });
                    self.failed = None;
                }
                Page::Install => {}
                Page::Ready => {
                    self.plan.open_app();
                    self.close();
                }
            },
        }
        self.redraw();
    }

    /// What the folder picker asks, and where it starts.
    pub fn question(&self, kind: Kind) -> (&'static str, PathBuf) {
        match kind {
            Kind::App => ("Choose where to install the app", self.plan.app.clone()),
            Kind::Data => ("Choose a data folder", self.plan.data().to_path_buf()),
            Kind::Logs => {
                let logs = self.plan.places.logs.clone();
                ("Choose a log folder", logs.unwrap_or_else(|| self.plan.data().to_path_buf()))
            }
        }
    }

    pub fn picked(&mut self, kind: Kind, folder: &Path) {
        let fits = match kind {
            Kind::App => self.plan.pick_app(folder),
            Kind::Data => self.plan.pick_data(folder),
            Kind::Logs => self.plan.pick_logs(folder),
        };
        self.refused = fits.err();
        self.redraw();
    }

    // ── Drawing ─────────────────────────────────────────────────────

    pub fn draw(&mut self) -> Result<()> {
        // The painter draws while the rest of `self` is read and changed.
        let Some(mut painter) = self.painter.take() else { return Ok(()) };
        let drawn = painter.frame(self.colors().back, |p| self.draw_all(p));
        self.painter = Some(painter);
        drawn
    }

    fn draw_all(&mut self, p: &mut Painter) -> Result<()> {
        self.spots.clear();
        // The bar gets to the end before the page says it did.
        let bar = self.ease("copied", self.copied, if self.installed { 9.0 } else { 5.0 });
        if self.page == Page::Install && self.installed && bar >= 1.0 {
            self.go(Page::Ready);
        }
        self.draw_steps(p)?;

        p.alpha = self.ease("page", 1.0, 11.0);
        p.shift = (1.0 - p.alpha) * 12.0;
        match self.page {
            Page::Welcome => self.draw_welcome(p)?,
            Page::Folders => self.draw_folders(p)?,
            Page::Install => self.draw_install(p)?,
            Page::Ready => self.draw_ready(p)?,
        }
        (p.alpha, p.shift) = (1.0, 0.0);
        self.draw_logo(p)?;
        self.draw_button(p, bar)?;
        self.draw_controls(p)?;
        self.draw_focus(p)
    }

    /// Let `r` be pressed, and say how far it lights up: 0, 1 under the mouse, more
    /// while pressed.
    fn spot(&mut self, act: Act, r: Rect, radius: f32) -> f32 {
        self.spots.push((act, r, radius));
        let to = match (self.hover == Some(act), self.pressed == Some(act)) {
            (true, true) => 2.0,
            (true, false) => 1.0,
            _ => 0.0,
        };
        self.light_up(act, to)
    }

    fn draw_steps(&mut self, p: &mut Painter) -> Result<()> {
        let c = self.colors();
        p.fill(rect(0.0, 0.0, SIDE, HEIGHT), 0.0, c.side)?;
        p.logo(rect(18.0, 18.0, 40.0, 40.0), 40.0, 1.0)?;
        // On two lines, as on the website.
        let name = self.plan.product.clone();
        let (first, rest) = name.split_once(' ').unwrap_or((&name, ""));
        p.text(first, rect(68.0, 20.0, 134.0, 18.0), BRAND, c.text)?;
        p.text(rest, rect(68.0, 38.0, 134.0, 18.0), BRAND, c.text)?;

        let mut steps = vec![(Page::Welcome, "Welcome", icons::WELCOME)];
        if self.plan.fresh() {
            steps.push((Page::Folders, "Folders", icons::FOLDER));
        }
        steps.push((Page::Install, "Install", icons::DOWNLOAD));
        steps.push((Page::Ready, "Ready", icons::ROCKET));
        let at = steps.iter().position(|s| s.0 == self.page).unwrap_or(0);
        let place = |i: f32| rect(12.0, 78.0 + i * 48.0, SIDE - 24.0, 44.0);
        let here = self.ease("step", at as f32, 14.0);

        for (i, (page, ..)) in steps.iter().enumerate() {
            let act = match page {
                Page::Welcome => Act::Welcome,
                Page::Folders => Act::Folders,
                _ => continue,
            };
            let open = matches!(self.page, Page::Welcome | Page::Folders) && i != at;
            if open {
                let lit = self.spot(act, place(i as f32), 11.0);
                p.fill(place(i as f32), 11.0, Color(c.text.0, 0.06 * lit))?;
            }
        }
        p.fill(place(here), 11.0, c.accent)?;
        for (i, (_, label, icon)) in steps.iter().enumerate() {
            let r = place(i as f32);
            // The label turns white as the orange gets to it.
            let covered = (1.0 - (here - i as f32).abs() * 1.6).clamp(0.0, 1.0);
            let done = i < at;
            let (icon, icon_color) = if done { (icons::CHECK, c.accent) } else { (*icon, c.soft) };
            let text = if done { c.text } else { c.soft };
            let icon_at = rect(r.x + 14.0, r.y, 20.0, r.h);
            let text_at = rect(r.x + 46.0, r.y, r.w - 50.0, r.h);
            p.icon(icon, icon_at, 20.0, icon_color.fade(1.0 - covered))?;
            p.icon(icon, icon_at, 20.0, c.on_accent.fade(covered))?;
            p.text(label, text_at, STRONG, text.fade(1.0 - covered))?;
            p.text(label, text_at, STRONG, c.on_accent.fade(covered))?;
        }
        let version = format!("Version {}", self.plan.version);
        p.text(&version, rect(20.0, HEIGHT - 38.0, SIDE - 40.0, 20.0), NOTE, c.soft)
    }

    /// The big orange: in the middle of the page, and not on Folders.
    fn draw_logo(&mut self, p: &mut Painter) -> Result<()> {
        let (size, top) = self.logo_place();
        let shown = self.ease("logo", if self.page == Page::Folders { 0.0 } else { 1.0 }, 14.0);
        let now = self.ease("logo size", size, 10.0);
        let y = self.ease("logo top", top, 10.0);
        p.logo(rect(LEFT + (WIDE - now) / 2.0, y, now, now), size, shown)
    }

    /// How big the orange is and where its top is, so that it and the words under it
    /// are in the middle of the space above the rows.
    fn logo_place(&self) -> (f32, f32) {
        let (size, end, lines) = match self.page {
            Page::Welcome | Page::Folders => (112.0, self.rows_top(1), 1.0),
            Page::Install => (112.0, BUTTON.y, 1.0),
            Page::Ready if self.plan.fresh() => (80.0, self.rows_top(2), 2.0),
            Page::Ready => (112.0, BUTTON.y, 2.0),
        };
        let all = size + 12.0 + 34.0 + 4.0 + lines * 20.0;
        (size, 30.0 + (end - 30.0 - all) / 2.0)
    }

    fn rows_top(&self, rows: usize) -> f32 {
        BUTTON.y - 12.0 - rows as f32 * (ROW + SEAM) + SEAM
    }

    /// A title and a line or two under the big orange.
    fn under_logo(&mut self, p: &mut Painter, title: &str, body: &str, color: Color) -> Result<()> {
        let (size, top) = self.logo_place();
        let y = top + size + 12.0;
        p.text(title, rect(LEFT, y, WIDE, 34.0), TITLE.centered(), self.colors().text)?;
        p.text(body, rect(LEFT + 24.0, y + 38.0, WIDE - 48.0, 80.0), BODY.centered(), color)
    }

    fn draw_welcome(&mut self, p: &mut Painter) -> Result<()> {
        let c = self.colors();
        let (new, old) = (&self.plan.version, &self.plan.old_version);
        let body = match self.plan.before {
            Before::Nothing => "Free, and ready in a few seconds.".to_string(),
            Before::Older if old.is_empty() => format!("Updates your app to version {new}."),
            Before::Older => format!("Updates your app from version {old} to {new}."),
            Before::Same => format!("Version {new} is installed already."),
            Before::Newer => format!("You have a newer version, {old}."),
        };
        let title = self.plan.product.clone();
        self.under_logo(p, &title, &body, c.soft)?;

        let r = rect(LEFT, self.rows_top(1), WIDE, ROW);
        if self.plan.fresh() {
            let what = if self.plan.standard_folders() { "Standard folders" } else { "Folders you chose" };
            let (act, r_button) = (Act::Folders, self.row_button(r, 0));
            self.row(p, r, (true, true), icons::FOLDER, "Folders", what, r_button.x)?;
            self.small_button(p, act, r_button, "Change")
        } else {
            let what = "Your data and folders stay as they are. The app closes if it is open.";
            self.row(p, r, (true, true), icons::FOLDER, "Nothing to set up", what, r.right())
        }
    }

    fn draw_folders(&mut self, p: &mut Painter) -> Result<()> {
        let c = self.colors();
        p.text("Folders", rect(LEFT, 40.0, WIDE - 80.0, 34.0), TITLE, c.text)?;
        let about = "Where the app and your data go. You can move your data and logs later in Settings.";
        p.text(about, rect(LEFT, 80.0, WIDE, 44.0), BODY, c.soft)?;

        let data = self.plan.data().display().to_string();
        let data = if self.plan.has_data || self.plan.takes_data {
            format!("Your data is here already: {data}")
        } else {
            data
        };
        let places = &self.plan.places;
        let logs = places.logs.as_ref().map_or("In the data folder".to_string(), |l| l.display().to_string());
        let app = self.plan.app.display().to_string();
        let rows = [
            (Kind::App, icons::APPS, "App", app, self.plan.app != self.plan.standard_app, true),
            (Kind::Data, icons::FOLDER, "Your data", data, places.data.is_some(), !self.plan.has_data),
            (Kind::Logs, icons::LOG, "Logs", logs, places.logs.is_some(), !self.plan.has_data),
        ];
        let top = 134.0;
        for (i, (kind, icon, name, path, changed, open)) in rows.into_iter().enumerate() {
            let r = rect(LEFT, top + i as f32 * (ROW + SEAM), WIDE, ROW);
            let change = self.row_button(r, 0);
            let reset = self.row_button(r, 1);
            let end = if !open { r.right() } else if changed { reset.x } else { change.x };
            self.row(p, r, (i == 0, i == 2), icon, name, &path, end)?;
            if open {
                if changed {
                    self.small_button(p, Act::Reset(kind), reset, "Reset")?;
                }
                self.small_button(p, Act::Change(kind), change, "Change")?;
            }
        }

        let below = top + 3.0 * (ROW + SEAM) + 8.0;
        if let Some(refused) = self.refused.clone() {
            p.icon(icons::ERROR, rect(LEFT + 2.0, below, 20.0, 20.0), 18.0, c.danger)?;
            return p.text(&refused, rect(LEFT + 28.0, below, WIDE - 30.0, 50.0), NOTE.wrapped(), c.danger);
        }
        match free_on_drive(self.plan.data()) {
            Some(free) => p.text(&free, rect(LEFT + 4.0, below, WIDE, 20.0), NOTE, c.soft),
            None => Ok(()),
        }
    }

    fn draw_install(&mut self, p: &mut Painter) -> Result<()> {
        let c = self.colors();
        if let Some(failed) = self.failed.clone() {
            return self.under_logo(p, "Not installed", &failed, c.danger);
        }
        let what = if self.runtime { "Checking for Microsoft Edge WebView2" } else { "Copying files" };
        let title = if self.plan.before == Before::Older { "Updating" } else { "Installing" };
        self.under_logo(p, title, what, c.soft)
    }

    fn draw_ready(&mut self, p: &mut Painter) -> Result<()> {
        let c = self.colors();
        let keys = "Press Ctrl + Shift + C to save what you select,\nand Ctrl + Shift + V to paste something older.";
        if !self.plan.fresh() {
            let now = format!("You have version {} now.", self.plan.version);
            return self.under_logo(p, "Ready to use", &now, c.soft);
        }
        self.under_logo(p, "Ready to use", keys, c.soft)?;
        let top = self.rows_top(2);
        let rows = [
            (Act::Shortcut, "shortcut", icons::DESKTOP, "Desktop shortcut", "An icon on your desktop", self.shortcut),
            (Act::Startup, "startup", icons::ROCKET, "Run on startup", "Opens when you sign in to Windows", self.startup),
        ];
        for (i, (act, name, icon, title, about, on)) in rows.into_iter().enumerate() {
            let r = rect(LEFT, top + i as f32 * (ROW + SEAM), WIDE, ROW);
            let (up, down) = if i == 0 { (14.0, 4.0) } else { (4.0, 14.0) };
            self.row(p, r, (i == 0, i == 1), icon, title, about, r.right() - 72.0)?;
            // The whole row turns it on and off.
            let lit = self.spot(act, r, 14.0);
            p.tile(r, up, down, Color(c.text.0, 0.03 * lit))?;
            let on = self.ease(name, f32::from(u8::from(on)), 18.0);
            let track = rect(r.right() - 58.0, r.y + 18.0, 44.0, 26.0);
            p.fill(track, 9.0, c.fill)?;
            p.fill(track, 9.0, c.accent.fade(on))?;
            p.fill(rect(track.x + 4.0 + 18.0 * on, track.y + 4.0, 18.0, 18.0), 6.0, c.on_accent)?;
        }
        Ok(())
    }

    // ── Parts ───────────────────────────────────────────────────────

    /// A row with an icon, a name and a line under it, which ends before `end`.
    #[allow(clippy::too_many_arguments)]
    fn row(
        &mut self,
        p: &mut Painter,
        r: Rect,
        (first, last): (bool, bool),
        icon: &'static str,
        name: &str,
        about: &str,
        end: f32,
    ) -> Result<()> {
        let c = self.colors();
        let corner = |outer: bool| if outer { 14.0 } else { 4.0 };
        p.tile(r, corner(first), corner(last), c.row)?;
        let tile = rect(r.x + 14.0, r.y + 13.0, 36.0, 36.0);
        p.fill(tile, 10.0, Color(ACCENT, if self.light { 0.14 } else { 0.2 }))?;
        p.icon(icon, tile, 20.0, c.accent)?;
        let x = tile.right() + 13.0;
        p.text(name, rect(x, r.y + 11.0, end - x - 10.0, 20.0), STRONG, c.text)?;
        p.text(about, rect(x, r.y + 31.0, end - x - 10.0, 18.0), NOTE, c.soft)
    }

    /// Where a row's buttons go, counted from the right.
    fn row_button(&self, r: Rect, n: usize) -> Rect {
        rect(r.right() - 90.0 - n as f32 * 74.0, r.y + 13.0, if n == 0 { 76.0 } else { 68.0 }, 36.0)
    }

    fn small_button(&mut self, p: &mut Painter, act: Act, r: Rect, label: &str) -> Result<()> {
        let c = self.colors();
        let lit = self.spot(act, r, 9.0);
        p.fill(r, 9.0, c.fill)?;
        p.fill(r, 9.0, Color(c.text.0, 0.06 * lit))?;
        p.text(label, r, SMALL_BUTTON, c.text)
    }

    fn draw_button(&mut self, p: &mut Painter, bar: f32) -> Result<()> {
        let c = self.colors();
        let back = self.ease("back", if self.page == Page::Folders { 1.0 } else { 0.0 }, 14.0);
        let gone = (BACK_WIDE + 8.0) * back;
        let r = rect(BUTTON.x + gone, BUTTON.y, BUTTON.w - gone, BUTTON.h);
        if back > 0.02 {
            let b = rect(BUTTON.x, BUTTON.y, BACK_WIDE, BUTTON.h);
            let lit = if self.page == Page::Folders { self.spot(Act::Back, b, 13.0) } else { 0.0 };
            p.alpha = back;
            p.fill(b, 13.0, c.fill)?;
            p.fill(b, 13.0, Color(c.text.0, 0.06 * lit))?;
            p.text("Back", b, BIG, c.text)?;
            p.alpha = 1.0;
        }

        let filling = self.page == Page::Install && self.failed.is_none();
        // The orange runs out of the button, and comes back as the app is copied.
        let empty = self.ease("empty", f32::from(u8::from(filling)), 14.0);
        p.fill(r, 13.0, Color(ACCENT, if self.light { 0.28 } else { 0.24 }))?;
        p.fill(r, 13.0, c.accent.fade(1.0 - empty))?;
        if filling {
            p.fill_part(r, 13.0, bar, c.accent)?;
            let percent = format!("{}%", (bar * 100.0).round() as i32);
            // White on the filled part, and readable on the part that is not.
            let ink = if self.light && bar < 0.55 { c.text } else { c.on_accent };
            return p.text(&percent, r, BIG, ink);
        }
        let label = match self.page {
            Page::Install => "Try again",
            Page::Ready => "Open the app",
            _ => match self.plan.before {
                Before::Nothing => "Install",
                Before::Older => "Update",
                Before::Same => "Install again",
                Before::Newer => "Install the older version",
            },
        };
        let lit = self.spot(Act::Main, r, 13.0);
        p.fill(r, 13.0, Color(0xffffff, 0.09 * lit))?;
        p.text(label, r, BIG, c.on_accent)
    }

    fn draw_controls(&mut self, p: &mut Painter) -> Result<()> {
        let c = self.colors();
        let busy = self.steps.is_some();
        for (i, (act, icon)) in [(Act::Close, icons::CLOSE), (Act::Minimize, icons::MINIMIZE)].into_iter().enumerate() {
            let r = rect(WIDTH - 42.0 - i as f32 * 36.0, 8.0, 34.0, 30.0);
            let off = busy && act == Act::Close;
            if !off {
                let lit = self.spot(act, r, 8.0);
                p.fill(r, 8.0, Color(c.text.0, 0.08 * lit))?;
            }
            p.icon(icon, r, 18.0, c.soft.fade(if off { 0.35 } else { 1.0 }))?;
        }
        Ok(())
    }

    /// Around what the keyboard is on.
    fn draw_focus(&mut self, p: &mut Painter) -> Result<()> {
        let Some((_, r, radius)) = self.spots.iter().copied().find(|(act, ..)| Some(*act) == self.focus) else {
            return Ok(());
        };
        // Outside the button, so it shows on the orange ones too.
        p.ring(r.grow(3.0), radius + 3.0, 2.0, self.colors().text)
    }
}
