mod colour;
mod store;

#[cfg(target_os = "android")]
#[path = "android.rs"]
mod platform;
#[cfg(any(target_os = "macos", target_os = "ios"))]
#[path = "apple.rs"]
mod platform;
#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod platform;
#[cfg(target_os = "windows")]
#[path = "windows.rs"]
mod platform;
#[cfg(not(any(
    target_os = "android",
    target_os = "macos",
    target_os = "ios",
    target_os = "linux",
    target_os = "windows"
)))]
#[path = "unavailable.rs"]
mod platform;

use image::{DynamicImage, ImageBuffer, ImageDecoder, ImageReader, Rgb, RgbImage};
use std::io::Cursor;

pub use colour::SourceColour;
pub use store::{copy_path, ensure_copy, hold_builds, open_for_analysis, write_copy};

pub const DISPLAY_JPEG_QUALITY: u8 = 90;

pub struct DisplayCopy {
    pub jpeg: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

pub enum Pixels {
    Rgb8(RgbImage),
    Rgb16(ImageBuffer<Rgb<u16>, Vec<u16>>),
}

pub struct Decoded {
    pub pixels: Pixels,
    pub colour: SourceColour,
}

pub fn is_container_format(mime_type: &str) -> bool {
    matches!(mime_type, "image/heic" | "image/heif" | "image/avif")
}

pub fn needs_display_copy(mime_type: &str) -> bool {
    match mime_type {
        "image/heic" | "image/heif" => true,
        "image/avif" => platform::WEBVIEW_LACKS_AVIF,
        "image/tiff" => !cfg!(any(target_os = "macos", target_os = "ios")),
        _ => false,
    }
}

pub fn decode(bytes: &[u8], mime_type: &str) -> Result<DynamicImage, String> {
    let decoded = if is_container_format(mime_type) {
        platform::decode_container(bytes)?
    } else {
        decode_with_image_crate(bytes)?
    };
    colour::into_srgb(decoded.pixels, &decoded.colour).map(DynamicImage::ImageRgb8)
}

/// The image crate refuses to allocate more than 512 MiB by default, which a 200 MP original
/// needs decoded (600 MB as RGB), so its thumbnail and copies would never be made.
pub fn large_image_limits() -> image::Limits {
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(2 * 1024 * 1024 * 1024);
    limits
}

fn decode_with_image_crate(bytes: &[u8]) -> Result<Decoded, String> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| format!("Failed to read image format: {e}"))?;
    reader.limits(large_image_limits());
    let mut decoder = reader
        .into_decoder()
        .map_err(|e| format!("Failed to decode image: {e}"))?;
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let icc_profile = decoder.icc_profile().ok().flatten();
    let mut image =
        DynamicImage::from_decoder(decoder).map_err(|e| format!("Failed to decode image: {e}"))?;
    image.apply_orientation(orientation);
    Ok(Decoded {
        pixels: Pixels::Rgb8(image.into_rgb8()),
        colour: icc_profile.map_or(SourceColour::Srgb, SourceColour::Icc),
    })
}

pub fn encode_jpeg(image: &DynamicImage) -> Result<DisplayCopy, String> {
    let rgb = image.to_rgb8();
    let (width, height) = rgb.dimensions();
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, DISPLAY_JPEG_QUALITY)
        .encode_image(&rgb)
        .map_err(|e| format!("Failed to encode display copy: {e}"))?;
    Ok(DisplayCopy {
        jpeg,
        width,
        height,
    })
}

pub fn prepare(bytes: &[u8], mime_type: &str) -> Result<(DynamicImage, DisplayCopy), String> {
    let image = decode(bytes, mime_type)?;
    let copy = encode_jpeg(&image)?;
    Ok((image, copy))
}
