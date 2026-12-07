use super::{edges_below, Derived, Manifest, Source, EDGES};
use crate::media::display;
use crate::storage_paths::{derived_marker_relpath, derived_relpath, display_relpath};
use fast_image_resize as fir;
use image::{DynamicImage, ImageDecoder, ImageReader};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Quality 90 with no chroma subsampling, so colour edges stay as sharp as the original's.
const JPEG_QUALITY: u8 = 90;
/// Only pictures with transparency become WebP (lossless alpha).
const WEBP_QUALITY: f32 = 90.0;
const WEBP_METHOD: i32 = 4;
/// A large original may build beside an ordinary picture but never beside another large one:
/// two of those decoding at once can need more memory than an 8 GB Mac has.
const LARGE_ORIGINAL_BYTES: u64 = 24 * 1024 * 1024;
const LARGE_ORIGINAL_PIXELS: u64 = 100_000_000;
pub(super) const CAPACITY: u32 = 3;
pub(super) const LARGE_WEIGHT: u32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Priority {
    Foreground,
    Background,
}

static FOREGROUND: AtomicUsize = AtomicUsize::new(0);

pub fn foreground_waiting() -> bool {
    FOREGROUND.load(Ordering::Acquire) > 0
}

struct ForegroundMark;

impl ForegroundMark {
    fn new() -> Self {
        FOREGROUND.fetch_add(1, Ordering::AcqRel);
        Self
    }
}

impl Drop for ForegroundMark {
    fn drop(&mut self) {
        FOREGROUND.fetch_sub(1, Ordering::AcqRel);
    }
}

struct Slots {
    used: Mutex<u32>,
    freed: Condvar,
}

pub(super) struct SlotGuard {
    weight: u32,
}

fn slots() -> &'static Slots {
    static SLOTS_STATE: OnceLock<Slots> = OnceLock::new();
    SLOTS_STATE.get_or_init(|| Slots {
        used: Mutex::new(0),
        freed: Condvar::new(),
    })
}

/// The background takes no slot except for a large original, so an ordinary window build never
/// waits for it.
pub(super) fn takes_slots(priority: Priority, weight: u32) -> bool {
    priority == Priority::Foreground || weight == LARGE_WEIGHT
}

pub(super) fn fits(used: u32, weight: u32) -> bool {
    used + weight <= CAPACITY
}

fn weight_of(path: &Path) -> Result<u32, String> {
    let bytes = fs::metadata(path)
        .map_err(|e| format!("Cannot read the picture: {e}"))?
        .len();
    let pixels = ImageReader::open(path)
        .ok()
        .and_then(|reader| reader.with_guessed_format().ok())
        .and_then(|reader| reader.into_dimensions().ok())
        .map_or(0, |(width, height)| u64::from(width) * u64::from(height));
    let large = bytes > LARGE_ORIGINAL_BYTES || pixels > LARGE_ORIGINAL_PIXELS;
    Ok(if large { LARGE_WEIGHT } else { 1 })
}

pub(super) fn acquire(weight: u32) -> SlotGuard {
    let state = slots();
    let mut used = state.used.lock().unwrap_or_else(|e| e.into_inner());
    while !fits(*used, weight) {
        used = state.freed.wait(used).unwrap_or_else(|e| e.into_inner());
    }
    *used += weight;
    SlotGuard { weight }
}

impl Drop for SlotGuard {
    fn drop(&mut self) {
        let state = slots();
        let mut used = state.used.lock().unwrap_or_else(|e| e.into_inner());
        *used -= self.weight;
        state.freed.notify_all();
    }
}

fn hash_lock(hash: &str) -> Arc<Mutex<()>> {
    static LOCKS: OnceLock<Mutex<HashMap<String, Arc<Mutex<()>>>>> = OnceLock::new();
    let mut locks = LOCKS
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    locks.retain(|_, lock| Arc::strong_count(lock) > 1);
    Arc::clone(locks.entry(hash.to_string()).or_default())
}

fn failed() -> std::sync::MutexGuard<'static, HashSet<String>> {
    static FAILED: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    FAILED
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

struct Loaded {
    image: DynamicImage,
    icc: Option<Vec<u8>>,
}

enum Load {
    Ready(Loaded),
    /// The picture cannot be copied faithfully: animated, or a colour space WebP cannot carry.
    Unsuitable(&'static str),
}

fn is_animated_png(bytes: &[u8]) -> bool {
    let mut at = 8;
    while at + 8 <= bytes.len() {
        let length = u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
        let kind = &bytes[at + 4..at + 8];
        if kind == b"acTL" {
            return true;
        }
        if kind == b"IDAT" {
            return false;
        }
        at = at.saturating_add(12).saturating_add(length as usize);
    }
    false
}

fn is_animated_webp(bytes: &[u8]) -> bool {
    bytes.len() > 21
        && &bytes[0..4] == b"RIFF"
        && &bytes[8..16] == b"WEBPVP8X"
        && bytes[20] & 0x02 != 0
}

pub(super) fn is_animated(bytes: &[u8]) -> bool {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return is_animated_png(bytes);
    }
    is_animated_webp(bytes)
}

fn load(bytes: &[u8]) -> Result<Load, String> {
    if is_animated(bytes) {
        return Ok(Load::Unsuitable("animated"));
    }
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| format!("Failed to read image format: {e}"))?;
    reader.limits(display::large_image_limits());
    let mut decoder = reader
        .into_decoder()
        .map_err(|e| format!("Failed to decode image: {e}"))?;
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let icc = match decoder.icc_profile().ok().flatten() {
        Some(profile) if profile.get(16..20) == Some(&b"RGB "[..]) => Some(profile),
        Some(profile) if profile.get(16..20) == Some(&b"GRAY"[..]) => None,
        Some(_) => return Ok(Load::Unsuitable("colour space")),
        None => None,
    };
    let mut image =
        DynamicImage::from_decoder(decoder).map_err(|e| format!("Failed to decode image: {e}"))?;
    image.apply_orientation(orientation);
    Ok(Load::Ready(Loaded { image, icc }))
}

fn has_transparency(image: &DynamicImage) -> bool {
    match image {
        DynamicImage::ImageRgba8(buffer) => buffer.pixels().any(|pixel| pixel.0[3] < u8::MAX),
        DynamicImage::ImageLumaA8(buffer) => buffer.pixels().any(|pixel| pixel.0[1] < u8::MAX),
        DynamicImage::ImageRgba16(buffer) => buffer.pixels().any(|pixel| pixel.0[3] < u16::MAX),
        DynamicImage::ImageLumaA16(buffer) => buffer.pixels().any(|pixel| pixel.0[1] < u16::MAX),
        DynamicImage::ImageRgba32F(buffer) => buffer.pixels().any(|pixel| pixel.0[3] < 1.0),
        _ => false,
    }
}

fn scaled(width: u32, height: u32, edge: u32) -> (u32, u32) {
    let long = width.max(height) as f64;
    let scale = f64::from(edge) / long;
    let side = |value: u32| ((f64::from(value) * scale).round() as u32).max(1);
    (side(width), side(height))
}

fn resized(source: &DynamicImage, width: u32, height: u32) -> Result<DynamicImage, String> {
    let mut target = match source {
        DynamicImage::ImageRgba8(_) => DynamicImage::new_rgba8(width, height),
        _ => DynamicImage::new_rgb8(width, height),
    };
    fir::Resizer::new()
        .resize(
            source,
            &mut target,
            &fir::ResizeOptions::new()
                .resize_alg(fir::ResizeAlg::Convolution(fir::FilterType::Lanczos3)),
        )
        .map_err(|e| format!("Failed to resize: {e}"))?;
    Ok(target)
}

pub(super) struct Encoded {
    pub edge: u32,
    pub width: u32,
    pub height: u32,
    pub extension: &'static str,
    pub bytes: Vec<u8>,
}

/// Shrinks to each edge with Lanczos3, largest first, each step from the previous result.
fn render(loaded: Loaded, edges: &[u32]) -> Result<Vec<Encoded>, String> {
    let Loaded { image, icc } = loaded;
    let (width, height) = (image.width(), image.height());
    let transparent = has_transparency(&image);
    let mut current = if transparent {
        DynamicImage::ImageRgba8(image.into_rgba8())
    } else {
        DynamicImage::ImageRgb8(image.into_rgb8())
    };
    let mut descending = edges.to_vec();
    descending.sort_unstable_by(|a, b| b.cmp(a));
    let mut encoded = Vec::with_capacity(descending.len());
    for edge in descending {
        let (target_w, target_h) = scaled(width, height, edge);
        current = resized(&current, target_w, target_h)?;
        let (extension, bytes) = if transparent {
            ("webp", encode_webp(&current, icc.as_deref())?)
        } else {
            ("jpg", encode_jpeg(&current, icc.as_deref())?)
        };
        encoded.push(Encoded {
            edge,
            width: target_w,
            height: target_h,
            extension,
            bytes,
        });
    }
    Ok(encoded)
}

pub(super) fn encode_jpeg(image: &DynamicImage, icc: Option<&[u8]>) -> Result<Vec<u8>, String> {
    let DynamicImage::ImageRgb8(rgb) = image else {
        return Err("Unexpected pixel layout".to_string());
    };
    let (Ok(width), Ok(height)) = (u16::try_from(rgb.width()), u16::try_from(rgb.height())) else {
        return Err("Copy too large for JPEG".to_string());
    };
    let mut bytes = Vec::new();
    let mut encoder = jpeg_encoder::Encoder::new(&mut bytes, JPEG_QUALITY);
    encoder.set_sampling_factor(jpeg_encoder::SamplingFactor::F_1_1);
    if let Some(profile) = icc {
        encoder
            .add_icc_profile(profile)
            .map_err(|e| format!("Failed to add the colour profile: {e}"))?;
    }
    encoder
        .encode(rgb.as_raw(), width, height, jpeg_encoder::ColorType::Rgb)
        .map_err(|e| format!("Failed to encode JPEG: {e}"))?;
    Ok(bytes)
}

pub(super) fn encode_webp(image: &DynamicImage, icc: Option<&[u8]>) -> Result<Vec<u8>, String> {
    let mut config =
        webp::WebPConfig::new().map_err(|_| "Failed to set up the WebP encoder".to_string())?;
    config.quality = WEBP_QUALITY;
    config.method = WEBP_METHOD;
    config.use_sharp_yuv = 1;
    config.thread_level = 1;
    let (width, height) = (image.width(), image.height());
    let encoder = match image {
        DynamicImage::ImageRgb8(buffer) => webp::Encoder::from_rgb(buffer, width, height),
        DynamicImage::ImageRgba8(buffer) => webp::Encoder::from_rgba(buffer, width, height),
        _ => return Err("Unexpected pixel layout".to_string()),
    };
    let bytes = encoder
        .encode_advanced(&config)
        .map_err(|e| format!("Failed to encode WebP: {e:?}"))?
        .to_vec();
    match icc {
        Some(profile) => with_icc_profile(&bytes, profile, width, height),
        None => Ok(bytes),
    }
}

/// Rewrites a simple or extended WebP as extended with an `ICCP` chunk, so a Display P3 or
/// Adobe RGB photo keeps its colours.
pub(super) fn with_icc_profile(
    webp: &[u8],
    profile: &[u8],
    width: u32,
    height: u32,
) -> Result<Vec<u8>, String> {
    if webp.len() < 12 || &webp[0..4] != b"RIFF" || &webp[8..12] != b"WEBP" {
        return Err("Not a WebP file".to_string());
    }
    let mut chunks: Vec<(&[u8], &[u8])> = Vec::new();
    let mut at = 12;
    while at + 8 <= webp.len() {
        let kind = &webp[at..at + 4];
        let size =
            u32::from_le_bytes([webp[at + 4], webp[at + 5], webp[at + 6], webp[at + 7]]) as usize;
        let start = at + 8;
        let end = start
            .checked_add(size)
            .filter(|end| *end <= webp.len())
            .ok_or("Truncated WebP chunk")?;
        if kind != b"VP8X" {
            chunks.push((kind, &webp[start..end]));
        }
        at = end + (size & 1);
    }
    let alpha = chunks.iter().any(|(kind, _)| *kind == b"ALPH");
    let mut header = [0u8; 10];
    header[0] = 0x20 | if alpha { 0x10 } else { 0 };
    header[4..7].copy_from_slice(&(width - 1).to_le_bytes()[..3]);
    header[7..10].copy_from_slice(&(height - 1).to_le_bytes()[..3]);
    let mut body = Vec::with_capacity(webp.len() + profile.len() + 32);
    body.extend_from_slice(b"WEBP");
    let mut push = |kind: &[u8], data: &[u8]| {
        body.extend_from_slice(kind);
        body.extend_from_slice(&(data.len() as u32).to_le_bytes());
        body.extend_from_slice(data);
        if data.len() % 2 == 1 {
            body.push(0);
        }
    };
    push(b"VP8X", &header);
    push(b"ICCP", profile);
    for (kind, data) in &chunks {
        push(kind, data);
    }
    let mut out = Vec::with_capacity(body.len() + 8);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&body);
    Ok(out)
}

fn place(destination: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create derived directory: {e}"))?;
    }
    let temporary = destination.with_extension(format!("{}.tmp", uuid::Uuid::new_v4().simple()));
    fs::write(&temporary, bytes).map_err(|e| format!("Failed to write derived copy: {e}"))?;
    fs::rename(&temporary, destination).map_err(|error| {
        let _ = fs::remove_file(&temporary);
        format!("Failed to place derived copy: {error}")
    })
}

/// Records the copies on disk; written last, so a copy is listed only once it is in place.
fn record(source: &Source, manifest: &Manifest) {
    let marker = source.root.join(derived_marker_relpath(&source.hash));
    if let Err(error) = place(&marker, manifest.render().as_bytes()) {
        log::warn!("Could not record the derived copies of an image: {error}");
    }
}

fn mark_settled(source: &Source, long_edge: u32) {
    record(
        source,
        &Manifest {
            long_edge,
            copies: Vec::new(),
        },
    );
}

fn picture_path(source: &Source) -> Result<PathBuf, String> {
    if display::needs_display_copy(&source.mime_type) {
        display::ensure_copy(&source.original, &source.mime_type)
    } else {
        Ok(source.original.clone())
    }
}

fn wanted_missing(source: &Source, edges: &[u32]) -> bool {
    if edges == EDGES {
        return !source.is_settled();
    }
    let built = source.manifest().unwrap_or_default();
    edges
        .iter()
        .any(|edge| !built.copies.iter().any(|copy| copy.edge == *edge))
}

/// Builds the copies of `source` for `edges` (those the picture is long enough for). One build
/// per content hash at a time; a window's builds at most three at a time, at most one of them for
/// a large original. The background is one thread that takes a slot only for a large original.
pub fn ensure(
    source: &Source,
    edges: &[u32],
    priority: Priority,
    still_plain: &dyn Fn() -> bool,
) -> Result<(), String> {
    let _foreground = (priority == Priority::Foreground).then(ForegroundMark::new);
    let lock = hash_lock(&source.hash);
    let _serial = lock.lock().unwrap_or_else(|e| e.into_inner());
    if !still_plain() {
        return Err(NO_LONGER_PLAIN.to_string());
    }
    let built = build_locked(source, edges, priority, still_plain);
    // Last step under the lock: a protection that committed during the build finds nothing
    // written after its scrub, because the scrub waits for this lock (`discard`).
    if !still_plain() {
        remove_caches(&source.root, &source.hash);
        return Err(NO_LONGER_PLAIN.to_string());
    }
    built
}

const NO_LONGER_PLAIN: &str = "the image is no longer a plain attachment";

/// Removes every local cache file made from `hash` (copies, manifest, display copy and
/// half-written temporaries) after any build of it has finished. Builds that start later see
/// the attachment is no longer plain and write nothing.
pub fn discard(root: &Path, hash: &str) {
    if hash.len() != 64 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
        return;
    }
    let lock = hash_lock(hash);
    let _serial = lock.lock().unwrap_or_else(|e| e.into_inner());
    let _display = display::hold_builds();
    remove_caches(root, hash);
}

fn remove_caches(root: &Path, hash: &str) {
    for relpath in [display_relpath(hash), derived_marker_relpath(hash)] {
        let Some(bucket) = root.join(relpath).parent().map(Path::to_path_buf) else {
            continue;
        };
        let Ok(entries) = fs::read_dir(&bucket) else {
            continue;
        };
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().starts_with(hash) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
}

fn build_locked(
    source: &Source,
    edges: &[u32],
    priority: Priority,
    still_plain: &dyn Fn() -> bool,
) -> Result<(), String> {
    if !wanted_missing(source, edges) {
        return Ok(());
    }
    if failed().contains(&source.hash) {
        return Err("an earlier attempt failed".to_string());
    }
    let path = picture_path(source)?;
    let weight = weight_of(&path)?;
    let _slot = takes_slots(priority, weight).then(|| acquire(weight));
    let started = Instant::now();
    let bytes = fs::read(&path).map_err(|e| format!("Cannot read the picture: {e}"))?;
    let loaded = match load(&bytes) {
        Ok(Load::Ready(loaded)) => loaded,
        Ok(Load::Unsuitable(reason)) => {
            log::info!("derived copies skipped: {reason}");
            if edges == EDGES {
                mark_settled(source, 0);
            }
            return Ok(());
        }
        Err(error) => {
            failed().insert(source.hash.clone());
            if edges == EDGES {
                mark_settled(source, 0);
            }
            return Err(error);
        }
    };
    drop(bytes);
    let decoded_ms = started.elapsed().as_millis();
    let (width, height) = (loaded.image.width(), loaded.image.height());
    let standard = edges == EDGES;
    let edges = edges_below(width.max(height), edges);
    if edges.is_empty() {
        if standard {
            mark_settled(source, width.max(height));
        }
        return Ok(());
    }
    let encoded = render(loaded, &edges)?;
    if !still_plain() {
        return Err(NO_LONGER_PLAIN.to_string());
    }
    let mut manifest = if standard {
        Manifest {
            long_edge: width.max(height),
            copies: Vec::new(),
        }
    } else {
        source.manifest().unwrap_or(Manifest {
            long_edge: width.max(height),
            copies: Vec::new(),
        })
    };
    let mut total = 0;
    for copy in &encoded {
        let destination =
            source
                .root
                .join(derived_relpath(&source.hash, copy.edge, copy.extension));
        place(&destination, &copy.bytes)?;
        total += copy.bytes.len();
        manifest.copies.retain(|known| known.edge != copy.edge);
        manifest.copies.push(Derived {
            edge: copy.edge,
            width: copy.width,
            height: copy.height,
            extension: copy.extension.to_string(),
        });
    }
    manifest.copies.sort_by_key(|copy| copy.edge);
    record(source, &manifest);
    log::info!(
        "derived copies {}x{} edges={:?} {}B decode={}ms total={}ms priority={:?}",
        width,
        height,
        edges,
        total,
        decoded_ms,
        started.elapsed().as_millis(),
        priority
    );
    Ok(())
}

/// Lets the background builder wait while a window is waiting for a picture.
pub fn pause_for_foreground() {
    while foreground_waiting() {
        std::thread::sleep(Duration::from_millis(50));
    }
}
