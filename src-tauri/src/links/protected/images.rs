use std::sync::Arc;

use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use super::{check, failure, page_failure, CaptureFailure, FailureKind};
use crate::aggregate::{FileRecord, FileThumbnailRecord};
use crate::links::capture::CaptureCancellation;
use crate::links::images::PreparedImage;
use crate::links::model::{LinkDetails, LinkImage};
use crate::vault_write::PortableFile;

pub(super) struct ImageInput {
    pub bytes: Arc<Zeroizing<Vec<u8>>>,
    pub mime_type: String,
}

pub(super) struct PreparedCapture {
    pub details: LinkDetails,
    pub files: Vec<PortableFile>,
    pub images: Vec<ImageInput>,
}

pub(super) async fn prepare_details(
    page: crate::link_details::PageDetails,
    fetch: &crate::link_details::PageFetchSession,
    cancellation: &CaptureCancellation,
) -> Result<PreparedCapture, CaptureFailure> {
    let main_url = valid_source(page.main_image_url.as_deref());
    let icon_url = valid_source(page.icon_url.as_deref());
    let main = resource(fetch, &page.url, main_url.as_deref(), false, cancellation).await?;
    let icon = resource(fetch, &page.url, icon_url.as_deref(), true, cancellation).await?;
    let mut prepared = PreparedCapture {
        details: details(&page),
        files: Vec::new(),
        images: Vec::new(),
    };
    if let Some(image) = main {
        let hash = prepared.add(image, true);
        prepared.details.main_image = Some(LinkImage {
            content_hash: hash,
            source_url: main_url,
        });
    }
    if let Some(image) = icon {
        let hash = prepared.add(image, false);
        prepared.details.icon = Some(LinkImage {
            content_hash: hash,
            source_url: icon_url,
        });
    }
    check(cancellation, "images")?;
    Ok(prepared)
}

impl PreparedCapture {
    fn add(&mut self, image: PreparedImage, analyze: bool) -> String {
        let (bytes, mime_type) = match image.display {
            Some(display) => (display.jpeg, "image/jpeg".to_string()),
            None => (image.bytes, image.mime_type),
        };
        let hash = hex::encode(Sha256::digest(&bytes));
        let original = Arc::new(Zeroizing::new(bytes));
        let record = FileRecord {
            content_hash: hash.clone(),
            mime_type: mime_type.clone(),
            byte_size: original.len() as i64,
            width: Some(i64::from(image.width)),
            height: Some(i64::from(image.height)),
            original_name: None,
            created_at: crate::vault_write::now_ms(),
            thumbnail: Some(FileThumbnailRecord {
                mime_type: "image/webp".into(),
                byte_size: image.thumbnail.len() as i64,
                width: Some(i64::from(image.thumb_width)),
                height: Some(i64::from(image.thumb_height)),
            }),
        };
        self.files.push(PortableFile::from_memory(
            record,
            original.clone(),
            Some(Zeroizing::new(image.thumbnail)),
        ));
        if analyze {
            self.images.push(ImageInput {
                bytes: original,
                mime_type,
            });
        }
        hash
    }
}

fn details(page: &crate::link_details::PageDetails) -> LinkDetails {
    let mut details = LinkDetails {
        resolved_url: valid_source(Some(&page.url)),
        title: page.title.clone(),
        description: page.description.clone(),
        readable_text: bounded_text(&page.readable_text),
        fetched_at: Some(crate::vault_write::now_ms()),
        site: page
            .site
            .as_ref()
            .map(|kind| serde_json::json!({"kind":kind,"fields":page.fields})),
        ..LinkDetails::default()
    };
    if let Some(title) = &page.original_title {
        details
            .extra
            .insert("originalTitle".into(), title.clone().into());
    }
    details
}

async fn resource(
    fetch: &crate::link_details::PageFetchSession,
    page_url: &str,
    url: Option<&str>,
    icon: bool,
    cancellation: &CaptureCancellation,
) -> Result<Option<PreparedImage>, CaptureFailure> {
    check(cancellation, "image_resource")?;
    let Some(url) = url else { return Ok(None) };
    let result = tokio::select! {
        biased;
        _ = cancellation.cancelled() => return Err(failure(FailureKind::Cancelled, "image_resource")),
        result = fetch.fetch_image(page_url, url, icon) => result,
    };
    let resource = match result.map_err(|error| page_failure(error, "image_resource")) {
        Ok(resource) => resource,
        Err(error) if error.kind == FailureKind::FetchFailed => return Ok(None),
        Err(error) => return Err(error),
    };
    let image = tokio::task::spawn_blocking(move || super::super::images::resource(resource))
        .await
        .map_err(|_| failure(FailureKind::Unavailable, "image_decode"))?;
    check(cancellation, "image_decode")?;
    Ok(image.ok())
}

pub(super) async fn decode(image: &ImageInput) -> Result<image::DynamicImage, String> {
    let bytes = image.bytes.clone();
    let mime = image.mime_type.clone();
    tokio::task::spawn_blocking(move || crate::media::display::decode(&bytes, &mime))
        .await
        .map_err(|_| "Protected analysis image decoding stopped")?
}

fn valid_source(value: Option<&str>) -> Option<String> {
    value
        .filter(|url| crate::links::validation::page_url(url).is_ok())
        .map(str::to_string)
}

fn bounded_text(text: &str) -> String {
    let mut end = text
        .len()
        .min(crate::links::validation::MAX_READABLE_TEXT_BYTES);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn details_bound_utf8_and_drop_oversized_resource_addresses_without_capture_fields() {
        let page = crate::link_details::PageDetails {
            url: "https://example.com/".into(),
            readable_text: "🌊".repeat(crate::links::validation::MAX_READABLE_TEXT_BYTES),
            ..Default::default()
        };
        let details = details(&page);
        assert!(details.screenshots.is_empty());
        assert!(details.captured_at.is_none());
        assert_eq!(
            details.readable_text.len(),
            crate::links::validation::MAX_READABLE_TEXT_BYTES
        );
        assert!(valid_source(Some(&format!("https://example.com/{}", "x".repeat(8192)))).is_none());
        crate::links::validation::details(&details).unwrap();
    }

    #[test]
    fn a_fetched_page_image_reaches_the_sealer_only_as_ram_bytes() {
        let mut png = Vec::new();
        image::DynamicImage::new_rgb8(4, 3)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let image = crate::links::images::resource(crate::link_details::Resource {
            bytes: png.clone(),
            mime_type: "image/png".into(),
        })
        .unwrap();
        let mut prepared = PreparedCapture {
            details: LinkDetails::default(),
            files: Vec::new(),
            images: Vec::new(),
        };
        let hash = prepared.add(image, true);
        let [file] = prepared.files.as_slice() else {
            panic!("one sealed-ready file");
        };
        assert!(matches!(
            &file.original,
            crate::vault_write::Original::Source(crate::vault_stream::OriginalSource::Memory(bytes))
                if bytes.as_slice() == png.as_slice()
        ));
        assert!(file.thumbnail.is_some());
        assert_eq!(file.record.content_hash, hash);
        assert!(file.record.original_name.is_none());
        assert_eq!(hash, hex::encode(Sha256::digest(&png)));
        assert_eq!(prepared.images.len(), 1);
    }
}
