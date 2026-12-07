use crate::media::capture_date::CaptureTime;

mod details;
mod gif;
mod isobmff;
mod matroska;
mod movie;
pub use details::{clean, inspect, MediaMetadata};
pub use isobmff::{AVIF_BRANDS, HEIC_BRANDS, HEIF_BRANDS};
mod jpeg;
mod png;
mod tiff;
mod webp;
mod xmp;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Treatment {
    RemoveLocation,
    RemoveAllMetadata,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Format {
    Jpeg,
    Png,
    WebP,
    Tiff,
    Heif,
}

fn sniff(bytes: &[u8]) -> Option<Format> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(Format::Jpeg)
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(Format::Png)
    } else if bytes.get(..4) == Some(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some(Format::WebP)
    } else if tiff::is_tiff(bytes) {
        Some(Format::Tiff)
    } else if isobmff::is_isobmff_image(bytes) {
        Some(Format::Heif)
    } else {
        None
    }
}

pub fn carries_location(bytes: &[u8]) -> bool {
    match sniff(bytes) {
        Some(Format::Jpeg) => jpeg::carries_location(bytes),
        Some(Format::Png) => png::carries_location(bytes),
        Some(Format::WebP) => webp::carries_location(bytes),
        Some(Format::Tiff) => tiff::carries_location(bytes),
        Some(Format::Heif) => isobmff::carries_location(bytes),
        None => false,
    }
}

pub fn capture_time(bytes: &[u8]) -> Option<CaptureTime> {
    match sniff(bytes)? {
        Format::Jpeg => jpeg::capture_time(bytes),
        Format::Png => png::capture_time(bytes),
        Format::WebP => webp::capture_time(bytes),
        Format::Tiff => tiff::capture_time(bytes),
        Format::Heif => isobmff::capture_time(bytes),
    }
}

pub fn movie_created_at_unix_seconds(bytes: &[u8]) -> Option<u64> {
    isobmff::movie_created_at_unix_seconds(bytes)
}

fn unreadable() -> String {
    "The photo's metadata could not be read".to_string()
}

pub fn treat(mut bytes: Vec<u8>, mime_type: &str, treatment: Treatment) -> Result<Vec<u8>, String> {
    let Some(format) = sniff(&bytes) else {
        return Ok(bytes);
    };
    let remove_everything = treatment == Treatment::RemoveAllMetadata;
    match format {
        Format::Jpeg if remove_everything => jpeg::strip_all(&bytes).ok_or_else(unreadable),
        Format::Jpeg => {
            jpeg::remove_location(&mut bytes);
            Ok(bytes)
        }
        Format::Png if remove_everything => png::strip_all(&bytes).ok_or_else(unreadable),
        Format::Png => png::remove_location(&bytes).ok_or_else(unreadable),
        Format::WebP if remove_everything => webp::strip_all(&bytes).ok_or_else(unreadable),
        Format::WebP => {
            webp::remove_location(&mut bytes);
            Ok(bytes)
        }
        Format::Tiff if remove_everything && mime_type == "image/tiff" => {
            tiff::keep_structure_only(&mut bytes);
            Ok(bytes)
        }
        Format::Tiff => {
            tiff::remove_gps(&mut bytes);
            Ok(bytes)
        }
        Format::Heif if remove_everything => {
            isobmff::strip_all(&mut bytes);
            Ok(bytes)
        }
        Format::Heif => {
            isobmff::remove_location(&mut bytes);
            Ok(bytes)
        }
    }
}
