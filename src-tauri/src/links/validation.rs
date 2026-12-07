use reqwest::Url;

use super::model::{LinkDetails, ScreenshotRole};

pub const MAX_URL_BYTES: usize = 8192;
pub const MAX_READABLE_TEXT_BYTES: usize = 1024 * 1024;
pub const MAX_NATIVE_IMAGE_BYTES: usize = 32 * 1024 * 1024;

pub fn page_url(value: &str) -> Result<Url, String> {
    let value = value.trim();
    if value.is_empty() || value.len() > MAX_URL_BYTES || value.chars().any(char::is_control) {
        return Err("Link URL is empty, too long, or contains control characters".into());
    }
    let url = Url::parse(value).map_err(|_| "Invalid link URL")?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err("Links require an HTTP or HTTPS URL without credentials".into());
    }
    Ok(url)
}

pub fn html_mime(value: &str) -> bool {
    matches!(
        value
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase()
            .as_str(),
        "text/html" | "application/xhtml+xml"
    )
}

pub fn native_image_mime(value: &str) -> bool {
    matches!(value, "image/png" | "image/webp")
}

pub fn details(value: &LinkDetails) -> Result<(), String> {
    if value.schema_version != 1 || value.readable_text.len() > MAX_READABLE_TEXT_BYTES {
        return Err("Invalid link details version or text size".into());
    }
    if let Some(url) = &value.resolved_url {
        page_url(url)?;
    }
    let hashes = value.main_image.iter().chain(value.icon.iter());
    for image in hashes {
        if !crate::aggregate::is_content_hash(&image.content_hash) {
            return Err("Invalid link image hash".into());
        }
        if let Some(url) = &image.source_url {
            page_url(url)?;
        }
    }
    if !value.screenshots.is_empty()
        && (value.screenshots.len() != 2
            || ScreenshotRole::ALL.iter().any(|role| {
                value
                    .screenshots
                    .iter()
                    .filter(|image| image.role == *role)
                    .count()
                    != 1
            }))
    {
        return Err("Link screenshots require exactly one phone and one desktop image".into());
    }
    for image in &value.screenshots {
        if !crate::aggregate::is_content_hash(&image.content_hash)
            || image.width == 0
            || image.height == 0
        {
            return Err("Invalid link screenshot reference".into());
        }
    }
    Ok(())
}
