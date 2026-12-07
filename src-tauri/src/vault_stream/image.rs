use zeroize::Zeroizing;

use crate::commands::ingest::{generate_thumbnail, is_thumbnail_supported, thumbnail_from_image};
use crate::media::display;

pub const THUMBNAIL_SOURCE_LIMIT: u64 = 64 * 1024 * 1024;

pub struct ImageThumbnail {
    pub bytes: Zeroizing<Vec<u8>>,
    pub width: u32,
    pub height: u32,
}

#[derive(Default)]
pub struct ImageDescription {
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub thumbnail: Option<ImageThumbnail>,
}

pub fn describe_image(mime_type: &str, bytes: &[u8]) -> ImageDescription {
    if !is_thumbnail_supported(mime_type) {
        return ImageDescription::default();
    }
    if display::is_container_format(mime_type) {
        return describe_decoded(mime_type, bytes);
    }
    let dimensions = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()
        .and_then(|reader| reader.into_dimensions().ok());
    let (width, height) =
        dimensions.map_or((None, None), |(w, h)| (Some(w as i64), Some(h as i64)));
    let thumbnail = generate_thumbnail(bytes, mime_type)
        .ok()
        .map(|(bytes, width, height)| ImageThumbnail {
            bytes: Zeroizing::new(bytes),
            width,
            height,
        });
    ImageDescription {
        width,
        height,
        thumbnail,
    }
}

fn describe_decoded(mime_type: &str, bytes: &[u8]) -> ImageDescription {
    let Ok(image) = display::decode(bytes, mime_type) else {
        return ImageDescription::default();
    };
    let thumbnail = thumbnail_from_image(&image)
        .ok()
        .map(|(bytes, width, height)| ImageThumbnail {
            bytes: Zeroizing::new(bytes),
            width,
            height,
        });
    ImageDescription {
        width: Some(image.width() as i64),
        height: Some(image.height() as i64),
        thumbnail,
    }
}

pub fn wants_thumbnail(mime_type: &str, byte_size: u64) -> bool {
    is_thumbnail_supported(mime_type) && byte_size <= THUMBNAIL_SOURCE_LIMIT
}
