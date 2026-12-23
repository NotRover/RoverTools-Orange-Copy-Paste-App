//! Card-sized copies of clipboard images.
//!
//! A card draws an image a few hundred pixels wide, and a webview decodes the
//! whole file it is given, so a history of screenshots costs gigabytes when the
//! cards load the originals. Cards load `thumb://localhost/{entry id}` instead.
//!
//! The request names an entry, never a path: the file comes from history, so
//! the webview cannot use this protocol to read anything else. Thumbnails are
//! kept in `thumbs/`, next to `images/`, under the image's own file name. `warm`
//! makes the missing ones after startup, and a card that asks sooner gets its
//! own made at once. History deletes one with its image.
//!
//! Each comes with a blur: the image at a few pixels, small enough to send with
//! the list. A card shows it until the thumbnail is there.

use std::collections::HashMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Duration;

use image::codecs::{jpeg::JpegEncoder, png::PngDecoder, webp::WebPDecoder};
use image::imageops::FilterType;
use base64::Engine as _;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use parking_lot::Mutex;
use tauri::http::{header, Response, StatusCode};
use tauri::{Emitter, Manager, State};
use tokio::sync::Semaphore;

use crate::clipboard::history::EntryKind;
use crate::state::AppState;

/// The custom protocol cards load thumbnails from. Named in the CSP in
/// `tauri.conf.json` and in `thumbSrc` in `src/types.ts`.
pub const SCHEME: &str = "thumb";

/// Wide enough for a card in a maximized window or on a scaled display.
const MAX_WIDTH: u32 = 960;
const JPEG_QUALITY: u8 = 82;
/// Longest side of a blur.
const BLUR_SIZE: u32 = 16;
/// Lets startup finish before `warm` takes a core.
const WARM_DELAY: Duration = Duration::from_secs(8);
/// Tells the lists there are new blurs to ask for.
const BLURS_READY: &str = "clipboard:image-blurs-ready";

/// Decoding needs the full-size pixels for a moment, so only a few at once.
static DECODES: Semaphore = Semaphore::const_new(3);

/// Which part of a very tall image to keep.
#[derive(Clone, Copy, PartialEq)]
pub enum Fit {
    /// The middle, as the card's own `object-fit: cover` would show.
    Cover,
    /// All of it, scaled down.
    Whole,
}

fn is_animated(bytes: &[u8], format: ImageFormat) -> bool {
    match format {
        ImageFormat::Gif => true,
        ImageFormat::WebP => {
            WebPDecoder::new(Cursor::new(bytes)).is_ok_and(|d| d.has_animation())
        }
        ImageFormat::Png => {
            PngDecoder::new(Cursor::new(bytes)).is_ok_and(|d| d.is_apng().unwrap_or(false))
        }
        _ => false,
    }
}

/// A smaller copy of `bytes` and its MIME type. `None` when the original should
/// be shown as it is: already small, animated, or not a format read here.
pub fn shrink(bytes: &[u8], fit: Fit) -> Option<(Vec<u8>, &'static str)> {
    let reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
    if is_animated(bytes, reader.format()?) {
        return None;
    }
    let mut decoder = reader.into_decoder().ok()?;
    let orientation = decoder.orientation().ok()?;
    let (w, h) = decoder.dimensions();
    if w <= MAX_WIDTH && h <= MAX_WIDTH * 2 {
        return None;
    }
    let mut img = DynamicImage::from_decoder(decoder).ok()?;
    img.apply_orientation(orientation);

    let (w, h) = (img.width(), img.height());
    if fit == Fit::Cover && h > w.saturating_mul(2) {
        img = img.crop_imm(0, (h - w * 2) / 2, w, w * 2);
    }
    if img.width() > MAX_WIDTH || img.height() > MAX_WIDTH * 2 {
        img = img.resize(MAX_WIDTH, MAX_WIDTH * 2, FilterType::Triangle);
    }

    let mut out = Vec::new();
    let see_through = img.color().has_alpha() && img.to_rgba8().pixels().any(|p| p[3] < 255);
    if see_through {
        img.write_to(&mut Cursor::new(&mut out), ImageFormat::Png).ok()?;
        return Some((out, "image/png"));
    }
    JpegEncoder::new_with_quality(&mut out, JPEG_QUALITY)
        .encode_image(&img.to_rgb8())
        .ok()?;
    Some((out, "image/jpeg"))
}

fn mime_of(bytes: &[u8]) -> &'static str {
    image::guess_format(bytes).map_or("application/octet-stream", |f| f.to_mime_type())
}

/// Where a file made from `image` is kept: `thumbs/`, beside the images directory.
fn kept_path(image: &Path, extension: &str) -> Option<PathBuf> {
    let mut name = image.file_name()?.to_os_string();
    name.push(extension);
    Some(image.parent()?.parent()?.join("thumbs").join(name))
}

fn thumb_path(image: &Path) -> Option<PathBuf> {
    kept_path(image, ".thumb")
}

fn blur_path(image: &Path) -> Option<PathBuf> {
    kept_path(image, ".blur")
}

/// Delete what was made from an image that is being deleted.
pub fn remove_for(image: &Path) {
    for path in [thumb_path(image), blur_path(image)].into_iter().flatten() {
        let _ = std::fs::remove_file(path);
    }
}

/// Keep `bytes` made from `image` at `path`.
fn keep(image: &Path, path: &Path, bytes: &[u8]) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    // Atomic, so a kill never leaves half a file to be served from then on.
    let _ = crate::health::replace_atomic(path, bytes);
    // Deleted while this was being made: the delete found nothing to take.
    if !image.exists() {
        let _ = std::fs::remove_file(path);
    }
}

fn load_kept(image: &Path) -> Option<(Vec<u8>, &'static str)> {
    let bytes = std::fs::read(thumb_path(image)?).ok()?;
    let mime = mime_of(&bytes);
    Some((bytes, mime))
}

/// `bytes` at a few pixels, as a PNG. Empty for a see-through image: the blur
/// would show behind it.
fn blur(bytes: &[u8]) -> Option<Vec<u8>> {
    let img = image::load_from_memory(bytes).ok()?;
    let small = img.thumbnail(BLUR_SIZE, BLUR_SIZE);
    if small.to_rgba8().pixels().any(|p| p[3] < 255) {
        return Some(Vec::new());
    }
    let mut out = Vec::new();
    small.to_rgb8().write_to(&mut Cursor::new(&mut out), ImageFormat::Png).ok()?;
    Some(out)
}

/// Make the thumbnails and blurs that are missing, newest image first and one
/// at a time, so a scroll finds them ready.
pub fn warm(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(WARM_DELAY);
        let images: Vec<PathBuf> = {
            let state = app.state::<AppState>();
            let hist = state.history.lock();
            hist.all()
                .iter()
                .filter(|e| e.kind == EntryKind::Image && !e.content.starts_with("data:"))
                .map(|e| PathBuf::from(&e.content))
                .collect()
        };
        let mut made = false;
        for image in images {
            let Some(path) = blur_path(&image).filter(|p| !p.exists()) else {
                continue;
            };
            if let Some(bytes) = load(&image).and_then(|(b, _)| blur(&b)) {
                keep(&image, &path, &bytes);
                made = true;
            }
        }
        if made {
            let _ = app.emit(BLURS_READY, ());
        }
    });
}

fn load(image: &Path) -> Option<(Vec<u8>, &'static str)> {
    if let Some(kept) = load_kept(image) {
        return Some(kept);
    }
    let original = std::fs::read(image).ok()?;
    let Some((bytes, mime)) = shrink(&original, Fit::Cover) else {
        let mime = mime_of(&original);
        return Some((original, mime));
    };
    keep(image, &thumb_path(image)?, &bytes);
    Some((bytes, mime))
}

fn image_path(state: &AppState, id: &str) -> Option<PathBuf> {
    let hist = state.history.lock();
    let entry = hist.find(id)?;
    (entry.kind == EntryKind::Image && !entry.content.starts_with("data:"))
        .then(|| PathBuf::from(&entry.content))
}

type Loaded = Option<(Vec<u8>, &'static str)>;

async fn run(path: &Path, job: fn(&Path) -> Loaded) -> Loaded {
    let path = path.to_path_buf();
    tauri::async_runtime::spawn_blocking(move || job(&path)).await.ok().flatten()
}

/// Answer one `thumb://` request.
pub async fn respond(app: tauri::AppHandle, id: String) -> Response<Vec<u8>> {
    let path = image_path(&app.state::<AppState>(), &id);
    let found = match path {
        // A kept one is only a read, so it does not queue behind the others.
        Some(path) => match run(&path, load_kept).await {
            Some(kept) => Some(kept),
            None => {
                let _permit = DECODES.acquire().await;
                run(&path, load).await
            }
        },
        None => None,
    };
    let mut response = Response::new(Vec::new());
    match found {
        Some((bytes, mime)) => {
            let headers = response.headers_mut();
            headers.insert(header::CONTENT_TYPE, header::HeaderValue::from_static(mime));
            // An entry's image never changes, so its URL can be kept.
            headers.insert(
                header::CACHE_CONTROL,
                header::HeaderValue::from_static("max-age=31536000, immutable"),
            );
            *response.body_mut() = bytes;
        }
        None => *response.status_mut() = StatusCode::NOT_FOUND,
    }
    response
}

static SIZES: LazyLock<Mutex<HashMap<PathBuf, (u32, u32)>>> = LazyLock::new(Default::default);

fn read_size(path: &Path) -> Option<(u32, u32)> {
    use image::metadata::Orientation::{Rotate270, Rotate270FlipH, Rotate90, Rotate90FlipH};
    let mut decoder = ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .into_decoder()
        .ok()?;
    let (w, h) = decoder.dimensions();
    match decoder.orientation() {
        Ok(Rotate90 | Rotate270 | Rotate90FlipH | Rotate270FlipH) => Some((h, w)),
        _ => Some((w, h)),
    }
}

/// Width, height and blur (a data URL, empty without one) of each image entry in
/// `ids`. The list needs the size to place cards it has not drawn. An unreadable
/// image is left out.
#[tauri::command(async)]
pub fn image_sizes(ids: Vec<String>, state: State<'_, AppState>) -> HashMap<String, (u32, u32, String)> {
    let paths: Vec<(String, PathBuf)> = ids
        .into_iter()
        .filter_map(|id| image_path(&state, &id).map(|p| (id, p)))
        .collect();
    let mut out = HashMap::with_capacity(paths.len());
    for (id, path) in paths {
        let known = SIZES.lock().get(&path).copied();
        if let Some(size) = known.or_else(|| read_size(&path)) {
            let blur = blur_path(&path)
                .and_then(|p| std::fs::read(p).ok())
                .filter(|b| !b.is_empty())
                .map(|b| {
                    let b64 = base64::engine::general_purpose::STANDARD.encode(b);
                    format!("data:image/png;base64,{b64}")
                })
                .unwrap_or_default();
            SIZES.lock().insert(path, size);
            out.insert(id, (size.0, size.1, blur));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    fn png(w: u32, h: u32, alpha: u8) -> Vec<u8> {
        let img = RgbaImage::from_pixel(w, h, Rgba([200, 90, 10, alpha]));
        let mut out = Vec::new();
        img.write_to(&mut Cursor::new(&mut out), ImageFormat::Png).unwrap();
        out
    }

    fn size(bytes: &[u8]) -> (u32, u32) {
        let img = image::load_from_memory(bytes).unwrap();
        (img.width(), img.height())
    }

    #[test]
    fn a_wide_image_is_scaled_and_keeps_its_shape() {
        let (bytes, mime) = shrink(&png(2880, 1440, 255), Fit::Cover).unwrap();
        assert_eq!(mime, "image/jpeg");
        assert_eq!(size(&bytes), (MAX_WIDTH, MAX_WIDTH / 2));
    }

    #[test]
    fn a_tall_image_is_cropped_for_a_card_and_whole_for_a_preview() {
        let tall = png(1000, 8000, 255);
        assert_eq!(size(&shrink(&tall, Fit::Cover).unwrap().0), (MAX_WIDTH, MAX_WIDTH * 2));
        assert_eq!(size(&shrink(&tall, Fit::Whole).unwrap().0), (MAX_WIDTH / 4, MAX_WIDTH * 2));
    }

    #[test]
    fn transparency_survives() {
        assert_eq!(shrink(&png(1000, 1000, 100), Fit::Cover).unwrap().1, "image/png");
    }

    #[test]
    fn a_see_through_image_has_no_blur() {
        assert!(blur(&png(300, 200, 100)).unwrap().is_empty());
    }

    #[test]
    fn a_small_image_and_an_unknown_file_are_left_alone() {
        assert!(shrink(&png(300, 200, 255), Fit::Cover).is_none());
        assert!(shrink(b"not an image", Fit::Cover).is_none());
    }

    #[test]
    fn a_thumbnail_is_made_once_and_goes_with_its_image() {
        let root = std::env::temp_dir().join(format!("ocp-thumbs-{}", uuid::Uuid::new_v4()));
        let image = root.join("images").join("a.png");
        std::fs::create_dir_all(image.parent().unwrap()).unwrap();
        std::fs::write(&image, png(1440, 720, 255)).unwrap();
        assert_eq!(size(&load(&image).unwrap().0), (MAX_WIDTH, MAX_WIDTH / 2));
        let thumb = root.join("thumbs").join("a.png.thumb");
        assert!(thumb.is_file());
        assert_eq!(read_size(&image), Some((1440, 720)));
        let blurred = blur(&std::fs::read(&thumb).unwrap()).unwrap();
        assert_eq!(size(&blurred), (BLUR_SIZE, BLUR_SIZE / 2));
        keep(&image, &blur_path(&image).unwrap(), &blurred);
        remove_for(&image);
        assert_eq!(std::fs::read_dir(root.join("thumbs")).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(root);
    }
}
