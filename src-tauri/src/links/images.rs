use std::io::Cursor;

use image::{imageops::FilterType, DynamicImage, ImageReader};

use super::capture::CapturedScreenshot;
use super::model::ScreenshotRole;

pub(super) struct PreparedImage {
    pub bytes: Vec<u8>,
    pub mime_type: String,
    pub width: u32,
    pub height: u32,
    pub thumbnail: Vec<u8>,
    pub thumb_width: u32,
    pub thumb_height: u32,
    pub display: Option<crate::media::display::DisplayCopy>,
}

pub(super) struct PreparedScreenshot {
    pub role: ScreenshotRole,
    pub image: PreparedImage,
}

pub(super) fn screenshot(screenshot: CapturedScreenshot) -> Result<PreparedScreenshot, String> {
    let (width, height) = screenshot.role.css_size();
    if screenshot.width < width
        || screenshot.height < height
        || u64::from(screenshot.width) * u64::from(height)
            != u64::from(screenshot.height) * u64::from(width)
    {
        return Err("Screenshot does not match its requested viewport".to_string());
    }
    let image = decode(&screenshot.bytes, &screenshot.mime_type)?.resize_exact(
        width,
        height,
        FilterType::Lanczos3,
    );
    let rgb = opaque_rgb(&image);
    let bytes = webp::Encoder::from_rgb(&rgb, width, height)
        .encode_simple(false, 80.0)
        .map_err(|error| format!("Could not encode screenshot: {error:?}"))?
        .to_vec();
    let image = prepared(bytes, "image/webp".to_string(), image, None)?;
    Ok(PreparedScreenshot {
        role: screenshot.role,
        image,
    })
}

pub(super) fn resource(resource: crate::link_details::Resource) -> Result<PreparedImage, String> {
    let image = decode(&resource.bytes, &resource.mime_type)?;
    let display = if crate::media::display::needs_display_copy(&resource.mime_type) {
        Some(crate::media::display::encode_jpeg(&image)?)
    } else {
        None
    };
    prepared(resource.bytes, resource.mime_type, image, display)
}

fn prepared(
    bytes: Vec<u8>,
    mime_type: String,
    image: DynamicImage,
    display: Option<crate::media::display::DisplayCopy>,
) -> Result<PreparedImage, String> {
    let (thumbnail, thumb_width, thumb_height) =
        crate::commands::ingest::thumbnail_from_image(&image)?;
    Ok(PreparedImage {
        bytes,
        mime_type,
        width: image.width(),
        height: image.height(),
        thumbnail,
        thumb_width,
        thumb_height,
        display,
    })
}

fn decode(bytes: &[u8], mime_type: &str) -> Result<DynamicImage, String> {
    let format = image::guess_format(bytes).map_err(|_| "Invalid page image bytes")?;
    let declared =
        image::ImageFormat::from_mime_type(mime_type).ok_or("Invalid page image MIME")?;
    if format != declared {
        return Err("Page image MIME does not match its bytes".to_string());
    }
    let reader = ImageReader::with_format(Cursor::new(bytes), format);
    let (width, height) = reader
        .into_dimensions()
        .map_err(|_| "Invalid page image dimensions")?;
    if width == 0
        || height == 0
        || width > 8192
        || height > 8192
        || u64::from(width) * u64::from(height) > 32_000_000
    {
        return Err("Page image exceeds decoded size limit".to_string());
    }
    crate::media::display::decode(bytes, mime_type)
}

fn opaque_rgb(image: &DynamicImage) -> Vec<u8> {
    image
        .to_rgba8()
        .pixels()
        .flat_map(|pixel| {
            let alpha = u32::from(pixel[3]);
            [0, 1, 2].map(|channel| {
                ((u32::from(pixel[channel]) * alpha + 255 * (255 - alpha) + 127) / 255) as u8
            })
        })
        .collect()
}
