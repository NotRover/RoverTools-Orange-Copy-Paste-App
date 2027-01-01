//! Drawing for the setup window, with Direct2D: it is part of Windows, and the window
//! shows before the WebView2 Runtime the app itself draws with is known to be there.
//!
//! Sizes are in the app's pixels (1/96 inch). Direct2D scales them to the screen.

use std::collections::HashMap;

use windows::Win32::Foundation::{D2DERR_RECREATE_TARGET, HWND};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows_core::{w, Result, BOOL, HSTRING};
use windows_numerics::{Matrix3x2, Vector2};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub const fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}

impl Rect {
    pub fn holds(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn grow(&self, by: f32) -> Rect {
        rect(self.x - by, self.y - by, self.w + 2.0 * by, self.h + 2.0 * by)
    }
    fn d2d(&self) -> D2D_RECT_F {
        D2D_RECT_F { left: self.x, top: self.y, right: self.right(), bottom: self.bottom() }
    }
}

/// `0xRRGGBB` and how solid it is.
#[derive(Clone, Copy)]
pub struct Color(pub u32, pub f32);

impl Color {
    pub fn fade(self, by: f32) -> Color {
        Color(self.0, self.1 * by)
    }
}

/// The app's own text font, as `--family-ui` in `tokens.css` names it.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Font {
    /// Tenths of a pixel.
    size: u32,
    weight: i32,
    wrap: bool,
    center: bool,
}

pub const fn font(size: u32, weight: i32) -> Font {
    Font { size, weight, wrap: false, center: false }
}

impl Font {
    pub const fn wrapped(mut self) -> Font {
        self.wrap = true;
        self
    }
    pub const fn centered(mut self) -> Font {
        self.center = true;
        self
    }
}

const LOGO: &[u8] = include_bytes!("../../icons/icon.png");

pub struct Painter {
    factory: ID2D1Factory,
    write: IDWriteFactory,
    hwnd: HWND,
    target: Option<ID2D1HwndRenderTarget>,
    scale: f32,
    /// How solid everything drawn now is, and how far down it is moved.
    pub alpha: f32,
    pub shift: f32,
    formats: HashMap<Font, IDWriteTextFormat>,
    shapes: HashMap<&'static str, ID2D1PathGeometry>,
    logos: HashMap<u32, ID2D1Bitmap>,
    family: HSTRING,
    display_family: HSTRING,
}

impl Painter {
    pub fn new(hwnd: HWND, scale: f32) -> Result<Self> {
        let factory: ID2D1Factory =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
        let write: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
        let mut fonts = None;
        unsafe { write.GetSystemFontCollection(&mut fonts, false)? };
        // Windows 11 has the Variable fonts, Windows 10 the one before them.
        let family = |name: &str| {
            let (name, mut index, mut there) = (HSTRING::from(name), 0, BOOL(0));
            let found = fonts
                .as_ref()
                .is_some_and(|f| unsafe { f.FindFamilyName(&name, &mut index, &mut there) }.is_ok());
            if found && there.as_bool() { name } else { HSTRING::from("Segoe UI") }
        };
        let mut painter = Self {
            family: family("Segoe UI Variable Text"),
            display_family: family("Segoe UI Variable Display"),
            factory,
            write,
            hwnd,
            target: None,
            scale,
            alpha: 1.0,
            shift: 0.0,
            formats: HashMap::new(),
            shapes: HashMap::new(),
            logos: HashMap::new(),
        };
        painter.target()?;
        Ok(painter)
    }

    /// The window moved to a screen with another scale.
    pub fn rescale(&mut self, scale: f32) {
        self.scale = scale;
        self.target = None;
        self.logos.clear();
    }

    fn target(&mut self) -> Result<ID2D1HwndRenderTarget> {
        if let Some(target) = &self.target {
            return Ok(target.clone());
        }
        let mut client = windows_sys::Win32::Foundation::RECT { left: 0, top: 0, right: 0, bottom: 0 };
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect(self.hwnd.0, &mut client) };
        let dpi = self.scale * 96.0;
        let target = unsafe {
            self.factory.CreateHwndRenderTarget(
                &D2D1_RENDER_TARGET_PROPERTIES { dpiX: dpi, dpiY: dpi, ..Default::default() },
                &D2D1_HWND_RENDER_TARGET_PROPERTIES {
                    hwnd: self.hwnd,
                    pixelSize: D2D_SIZE_U { width: client.right as u32, height: client.bottom as u32 },
                    // The window waits for the screen itself (`window::paint`).
                    presentOptions: D2D1_PRESENT_OPTIONS_IMMEDIATELY,
                },
            )?
        };
        unsafe { target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE) };
        self.logos.clear();
        self.target = Some(target.clone());
        Ok(target)
    }

    /// Draw one picture of the window.
    pub fn frame(&mut self, back: Color, draw: impl FnOnce(&mut Self) -> Result<()>) -> Result<()> {
        let target = self.target()?;
        (self.alpha, self.shift) = (1.0, 0.0);
        unsafe {
            target.BeginDraw();
            target.SetTransform(&Matrix3x2::identity());
            target.Clear(Some(&to_d2d(back)));
        }
        let drawn = draw(self);
        match unsafe { target.EndDraw(None, None) } {
            // The graphics driver restarted. The next frame starts over.
            Err(e) if e.code() == D2DERR_RECREATE_TARGET => {
                self.target = None;
                Ok(())
            }
            other => other.and(drawn),
        }
    }

    fn brush(&self, color: Color) -> Result<(ID2D1HwndRenderTarget, ID2D1SolidColorBrush)> {
        let target = self.target.clone().ok_or_else(windows_core::Error::empty)?;
        let brush = unsafe { target.CreateSolidColorBrush(&to_d2d(color.fade(self.alpha)), None)? };
        Ok((target, brush))
    }

    fn moved(&self, r: Rect) -> Rect {
        rect(r.x, r.y + self.shift, r.w, r.h)
    }

    pub fn fill(&self, r: Rect, radius: f32, color: Color) -> Result<()> {
        let (target, brush) = self.brush(color)?;
        let shape = D2D1_ROUNDED_RECT { rect: self.moved(r).d2d(), radiusX: radius, radiusY: radius };
        unsafe { target.FillRoundedRectangle(&shape, &brush) };
        Ok(())
    }

    /// Fill the left part of a rounded shape, as far as `part` of its width.
    pub fn fill_part(&self, r: Rect, radius: f32, part: f32, color: Color) -> Result<()> {
        let (target, _) = self.brush(color)?;
        let mut shown = self.moved(r);
        shown.w *= part.clamp(0.0, 1.0);
        unsafe { target.PushAxisAlignedClip(&shown.d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
        let filled = self.fill(r, radius, color);
        unsafe { target.PopAxisAlignedClip() };
        filled
    }

    pub fn ring(&self, r: Rect, radius: f32, width: f32, color: Color) -> Result<()> {
        let (target, brush) = self.brush(color)?;
        let shape = D2D1_ROUNDED_RECT { rect: self.moved(r).d2d(), radiusX: radius, radiusY: radius };
        unsafe { target.DrawRoundedRectangle(&shape, &brush, width, None) };
        Ok(())
    }

    /// Joined tiles: the outer corners are round and the inner ones nearly square.
    pub fn tile(&self, r: Rect, top: f32, bottom: f32, color: Color) -> Result<()> {
        let (target, brush) = self.brush(color)?;
        let r = self.moved(r);
        let path = unsafe { self.factory.CreatePathGeometry()? };
        let sink = unsafe { path.Open()? };
        let corner = |x: f32, y: f32, radius: f32| D2D1_ARC_SEGMENT {
            point: Vector2 { X: x, Y: y },
            size: D2D_SIZE_F { width: radius, height: radius },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
            arcSize: D2D1_ARC_SIZE_SMALL,
        };
        let line = |x: f32, y: f32| unsafe { sink.AddLine(Vector2 { X: x, Y: y }) };
        unsafe {
            sink.BeginFigure(Vector2 { X: r.x + top, Y: r.y }, D2D1_FIGURE_BEGIN_FILLED);
            line(r.right() - top, r.y);
            sink.AddArc(&corner(r.right(), r.y + top, top));
            line(r.right(), r.bottom() - bottom);
            sink.AddArc(&corner(r.right() - bottom, r.bottom(), bottom));
            line(r.x + bottom, r.bottom());
            sink.AddArc(&corner(r.x, r.bottom() - bottom, bottom));
            line(r.x, r.y + top);
            sink.AddArc(&corner(r.x + top, r.y, top));
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
            target.FillGeometry(&path, &brush, None);
        }
        Ok(())
    }

    // ── Text ────────────────────────────────────────────────────────

    fn layout(&mut self, text: &str, font: Font, w: f32, h: f32) -> Result<IDWriteTextLayout> {
        let format = match self.formats.get(&font) {
            Some(format) => format.clone(),
            None => {
                let size = font.size as f32 / 10.0;
                let family = if size >= 20.0 { &self.display_family } else { &self.family };
                let format = unsafe {
                    let format = self.write.CreateTextFormat(
                        family,
                        None,
                        DWRITE_FONT_WEIGHT(font.weight),
                        DWRITE_FONT_STYLE_NORMAL,
                        DWRITE_FONT_STRETCH_NORMAL,
                        size,
                        w!("en-us"),
                    )?;
                    if font.center {
                        format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
                    }
                    if !font.wrap {
                        format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                        format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                        let dots = self.write.CreateEllipsisTrimmingSign(&format)?;
                        let cut = DWRITE_TRIMMING {
                            granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                            // A path keeps its last two names.
                            delimiter: u32::from(b'\\'),
                            delimiterCount: 2,
                        };
                        format.SetTrimming(&cut, &dots)?;
                    }
                    format
                };
                self.formats.insert(font, format.clone());
                format
            }
        };
        let text: Vec<u16> = text.encode_utf16().collect();
        unsafe { self.write.CreateTextLayout(&text, &format, w, h) }
    }

    /// One line in the middle of `r`, cut with dots when it is too long, or wrapped
    /// text from the top of it.
    pub fn text(&mut self, text: &str, r: Rect, font: Font, color: Color) -> Result<()> {
        let layout = self.layout(text, font, r.w, r.h)?;
        let (target, brush) = self.brush(color)?;
        let at = Vector2 { X: r.x, Y: r.y + self.shift };
        unsafe { target.DrawTextLayout(at, &layout, &brush, D2D1_DRAW_TEXT_OPTIONS_NONE) };
        Ok(())
    }

    // ── Pictures ────────────────────────────────────────────────────

    /// One of `icons`, in the middle of `r` and `size` wide.
    pub fn icon(&mut self, path: &'static str, r: Rect, size: f32, color: Color) -> Result<()> {
        let shape = match self.shapes.get(path) {
            Some(shape) => shape.clone(),
            None => {
                let shape = self.shape(path)?;
                self.shapes.insert(path, shape.clone());
                shape
            }
        };
        let (target, brush) = self.brush(color)?;
        let r = self.moved(r);
        let (x, y) = (r.x + (r.w - size) / 2.0, r.y + (r.h - size) / 2.0);
        unsafe {
            target.SetTransform(&Matrix3x2 { M11: size / 24.0, M12: 0.0, M21: 0.0, M22: size / 24.0, M31: x, M32: y });
            target.FillGeometry(&shape, &brush, None);
            target.SetTransform(&Matrix3x2::identity());
        }
        Ok(())
    }

    fn shape(&self, path: &str) -> Result<ID2D1PathGeometry> {
        let shape = unsafe { self.factory.CreatePathGeometry()? };
        let sink = unsafe { shape.Open()? };
        let mut open = false;
        unsafe { sink.SetFillMode(D2D1_FILL_MODE_WINDING) };
        for (command, points) in commands(path) {
            let at = |i: usize| Vector2 { X: points[i * 2], Y: points[i * 2 + 1] };
            unsafe {
                match command {
                    'M' => {
                        if open {
                            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                        }
                        sink.BeginFigure(at(0), D2D1_FIGURE_BEGIN_FILLED);
                        open = true;
                    }
                    'L' => sink.AddLine(at(0)),
                    'Q' => sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT { point1: at(0), point2: at(1) }),
                    'C' => sink.AddBezier(&D2D1_BEZIER_SEGMENT { point1: at(0), point2: at(1), point3: at(2) }),
                    _ => {
                        if open {
                            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                        }
                        open = false;
                    }
                }
            }
        }
        unsafe {
            if open {
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            }
            sink.Close()?;
        }
        Ok(shape)
    }

    /// The app's icon. `settled` is the size it is going to have: the picture is made
    /// for that one, and only stretched while it moves.
    pub fn logo(&mut self, r: Rect, settled: f32, alpha: f32) -> Result<()> {
        let Some(target) = self.target.clone() else { return Ok(()) };
        let pixels = (settled * self.scale).round() as u32;
        let bitmap = match self.logos.get(&pixels) {
            Some(bitmap) => bitmap.clone(),
            None => {
                let bitmap = logo_bitmap(&target, pixels, self.scale)?;
                self.logos.insert(pixels, bitmap.clone());
                bitmap
            }
        };
        // On whole pixels, or it blurs.
        let snap = |v: f32| (v * self.scale).round() / self.scale;
        let place = rect(snap(r.x), snap(r.y), r.w, r.h).d2d();
        unsafe {
            target.DrawBitmap(&bitmap, Some(&place), alpha, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
        }
        Ok(())
    }
}

fn logo_bitmap(target: &ID2D1HwndRenderTarget, pixels: u32, scale: f32) -> Result<ID2D1Bitmap> {
    let failed = |_| windows_core::Error::empty();
    let mut picture = image::load_from_memory(LOGO).map_err(failed)?.into_rgba8();
    // Direct2D wants blue first, and the colors multiplied by the alpha.
    for p in picture.pixels_mut() {
        let [r, g, b, a] = p.0;
        let times = |c: u8| (u16::from(c) * u16::from(a) / 255) as u8;
        p.0 = [times(b), times(g), times(r), a];
    }
    let small = image::imageops::resize(&picture, pixels, pixels, image::imageops::FilterType::Lanczos3);
    let about = D2D1_BITMAP_PROPERTIES {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: scale * 96.0,
        dpiY: scale * 96.0,
    };
    let size = D2D_SIZE_U { width: pixels, height: pixels };
    unsafe { target.CreateBitmap(size, Some(small.as_ptr().cast()), pixels * 4, &about) }
}

fn to_d2d(Color(rgb, a): Color) -> D2D1_COLOR_F {
    let part = |shift: u32| ((rgb >> shift) & 0xff) as f32 / 255.0;
    D2D1_COLOR_F { r: part(16), g: part(8), b: part(0), a }
}

/// An icon's path as its commands, each with its numbers.
fn commands(path: &str) -> impl Iterator<Item = (char, Vec<f32>)> + '_ {
    let starts = path.char_indices().filter(|(_, c)| c.is_ascii_uppercase());
    starts.map(move |(at, command)| {
        let rest = &path[at + 1..];
        let end = rest.find(|c: char| c.is_ascii_uppercase()).unwrap_or(rest.len());
        (command, rest[..end].split(' ').filter_map(|n| n.parse().ok()).collect())
    })
}

#[cfg(test)]
mod tests {
    use super::super::icons;
    use super::*;

    #[test]
    fn every_icon_reads_as_whole_commands() {
        for icon in [
            icons::WELCOME, icons::FOLDER, icons::DOWNLOAD, icons::ROCKET, icons::CHECK, icons::APPS,
            icons::LOG, icons::DESKTOP, icons::CLOSE, icons::MINIMIZE, icons::ERROR,
        ] {
            let all: Vec<_> = commands(icon).collect();
            assert!(all.len() > 3 && all[0].0 == 'M');
            for (command, numbers) in all {
                let wanted = match command { 'M' | 'L' => 2, 'Q' => 4, 'C' => 6, 'Z' => 0, c => panic!("{c}") };
                assert_eq!(numbers.len(), wanted, "{command}");
                assert!(numbers.iter().all(|n| (-0.1..=24.1).contains(n)), "{numbers:?}");
            }
        }
    }
}
