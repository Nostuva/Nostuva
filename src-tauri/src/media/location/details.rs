use std::io::Cursor;

use exif::{Field, In, Reader, Tag, Value};
use image::metadata::Orientation;
use image::{ImageDecoder, ImageEncoder, ImageReader};
use serde::Serialize;

use super::{gif, isobmff, jpeg, matroska, movie, png, sniff, tiff, webp, Format};

#[derive(Default, Serialize)]
pub struct MediaMetadata {
    camera: Option<String>,
    lens: Option<String>,
    exposure: Option<String>,
    place: Option<String>,
    profile: Option<String>,
    video: Option<String>,
    sound: Option<String>,
    embedded: bool,
    removal_reason: Option<String>,
}

fn text(field: &Field) -> Option<String> {
    let Value::Ascii(values) = &field.value else {
        return None;
    };
    let value = std::str::from_utf8(values.first()?).ok()?.trim();
    (!value.is_empty()).then(|| {
        value
            .chars()
            .filter(|ch| !ch.is_control())
            .take(160)
            .collect()
    })
}

fn coordinate(exif: &exif::Exif, angle: Tag, direction: Tag) -> Option<f64> {
    let Value::Rational(values) = &exif.get_field(angle, In::PRIMARY)?.value else {
        return None;
    };
    let [degrees, minutes, seconds] = values.as_slice() else {
        return None;
    };
    let direction = text(exif.get_field(direction, In::PRIMARY)?)?;
    let magnitude = degrees.to_f64() + minutes.to_f64() / 60.0 + seconds.to_f64() / 3600.0;
    magnitude
        .is_finite()
        .then_some(if matches!(direction.as_str(), "S" | "W") {
            -magnitude
        } else {
            magnitude
        })
}

fn joined(parts: impl IntoIterator<Item = Option<String>>) -> Option<String> {
    let text = parts.into_iter().flatten().collect::<Vec<_>>().join(" · ");
    (!text.is_empty()).then_some(text)
}

fn read_photo(bytes: &[u8]) -> MediaMetadata {
    let exif = Reader::new()
        .read_from_container(&mut Cursor::new(bytes))
        .ok();
    let field = |tag| exif.as_ref()?.get_field(tag, In::PRIMARY);
    let name = |tag| text(field(tag)?);
    let value = |tag| field(tag).map(|field| field.display_value().to_string());
    let place = exif
        .as_ref()
        .and_then(|exif| {
            let latitude = coordinate(exif, Tag::GPSLatitude, Tag::GPSLatitudeRef)?;
            let longitude = coordinate(exif, Tag::GPSLongitude, Tag::GPSLongitudeRef)?;
            Some(format!("{latitude:.4}, {longitude:.4}"))
        })
        .or_else(|| super::carries_location(bytes).then(|| "Location embedded in the file".into()));
    let profile = match field(Tag::ColorSpace).and_then(|field| field.value.get_uint(0)) {
        Some(1) => Some("sRGB".into()),
        _ => ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .ok()
            .and_then(|reader| reader.into_decoder().ok())
            .and_then(|mut decoder| decoder.icc_profile().ok().flatten())
            .map(|_| "Embedded ICC profile".into()),
    };
    let metadata = match sniff(bytes) {
        Some(Format::Jpeg) => jpeg::strip(bytes, false),
        Some(Format::Png) => png::strip(bytes, false),
        Some(Format::WebP) => webp::strip(bytes, false),
        Some(Format::Tiff) => {
            let mut clean = bytes.to_vec();
            tiff::keep_structure_only(&mut clean);
            Some(clean)
        }
        Some(Format::Heif) => {
            let mut clean = bytes.to_vec();
            isobmff::strip(&mut clean, false);
            Some(clean)
        }
        None if gif::recognizes(bytes) => gif::clean(bytes),
        None => None,
    };
    MediaMetadata {
        camera: name(Tag::Model).or_else(|| name(Tag::Make)),
        lens: name(Tag::LensModel).or_else(|| {
            joined([
                value(Tag::FocalLength).map(|value| format!("{value} mm")),
                value(Tag::FNumber).map(|value| format!("f/{value}")),
            ])
        }),
        exposure: joined([
            value(Tag::ExposureTime).map(|value| format!("{value} s")),
            value(Tag::PhotographicSensitivity).map(|value| format!("ISO {value}")),
        ]),
        place,
        profile,
        embedded: metadata.as_ref().is_some_and(|clean| clean != bytes),
        removal_reason: metadata
            .is_none()
            .then(|| "This image format cannot be cleaned safely.".into()),
        ..MediaMetadata::default()
    }
}

pub fn inspect(bytes: &[u8], mime: &str) -> MediaMetadata {
    if !mime.starts_with("video/") {
        return read_photo(bytes);
    }
    let details = if matroska::recognizes(bytes) {
        matroska::inspect(bytes)
    } else {
        movie::inspect(bytes)
    };
    let Some(movie) = details else {
        return MediaMetadata {
            removal_reason: Some("This video format cannot be cleaned safely.".into()),
            ..MediaMetadata::default()
        };
    };
    MediaMetadata {
        camera: movie.camera,
        place: movie.place,
        video: movie.video,
        sound: movie.sound,
        embedded: movie.embedded,
        ..MediaMetadata::default()
    }
}

fn orientation(bytes: &[u8]) -> Orientation {
    Reader::new()
        .read_from_container(&mut Cursor::new(bytes))
        .ok()
        .and_then(|exif| {
            exif.get_field(Tag::Orientation, In::PRIMARY)?
                .value
                .get_uint(0)
        })
        .and_then(|value| u8::try_from(value).ok())
        .and_then(Orientation::from_exif)
        .unwrap_or(Orientation::NoTransforms)
}

fn rotate_jpeg(bytes: &[u8], orientation: Orientation) -> Result<Vec<u8>, String> {
    let decoder =
        || ImageReader::with_format(Cursor::new(bytes), image::ImageFormat::Jpeg).into_decoder();
    let encode = || -> image::ImageResult<Vec<u8>> {
        let mut source = decoder()?;
        let profile = source.icc_profile()?;
        let mut pixels = image::DynamicImage::from_decoder(source)?;
        pixels.apply_orientation(orientation);
        let mut cleaned = Vec::new();
        let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut cleaned, 95);
        if let Some(profile) = profile {
            encoder
                .set_icc_profile(profile)
                .map_err(image::ImageError::Unsupported)?;
        }
        encoder.encode_image(&pixels)?;
        Ok(cleaned)
    };
    encode()
        .map_err(|_| "Couldn't preserve the photo's orientation while removing metadata.".into())
}

pub fn clean(mut bytes: Vec<u8>, mime: &str) -> Result<Vec<u8>, String> {
    if matroska::recognizes(&bytes) {
        matroska::strip(&mut bytes).ok_or("This video has data that cannot be cleaned safely.")?;
        return Ok(bytes);
    }
    if gif::recognizes(&bytes) {
        return gif::clean(&bytes).ok_or_else(|| "This image could not be cleaned safely.".into());
    }
    if mime.starts_with("video/") || sniff(&bytes).is_none() && movie::inspect(&bytes).is_some() {
        movie::strip(&mut bytes)?;
        return Ok(bytes);
    }
    let format = sniff(&bytes);
    if format.is_none() && !mime.starts_with("image/") {
        return Ok(bytes);
    }
    let orientation = orientation(&bytes);
    let non_default = orientation != Orientation::NoTransforms;
    if non_default && format == Some(Format::Jpeg) {
        return rotate_jpeg(&bytes, orientation);
    }
    if non_default && matches!(format, Some(Format::Png | Format::WebP | Format::Heif)) {
        return Err("This image needs embedded orientation data to display correctly.".into());
    }
    match format {
        Some(Format::Jpeg) => jpeg::strip(&bytes, false),
        Some(Format::Png) => png::strip(&bytes, false),
        Some(Format::WebP) => webp::strip(&bytes, false),
        Some(Format::Tiff) => {
            tiff::keep_structure_only(&mut bytes);
            Some(bytes)
        }
        Some(Format::Heif) => {
            isobmff::strip(&mut bytes, false);
            Some(bytes)
        }
        None => None,
    }
    .ok_or_else(|| "This image format cannot be cleaned safely.".into())
}
