use std::path::Path;

use tauri::AppHandle;
use tauri_plugin_store::StoreExt;

use serde::Serialize;

use crate::media::location::{self, MediaMetadata};
use crate::sync::snapshots::holds;

use super::ingest::{get_attachment_info, mime_type_from_extension};
use super::save_copy::MAX_STORED_COPY_BYTES;

pub(super) fn clean_copies(app: &AppHandle) -> Result<bool, String> {
    let store = app
        .store("preferences.json")
        .map_err(|error| error.to_string())?;
    Ok(store
        .get("cleanCopies")
        .and_then(|value| value.as_bool())
        .unwrap_or(true))
}

pub(super) fn file_mime(path: &Path, mime: &str) -> String {
    if mime.eq_ignore_ascii_case("application/octet-stream") || mime.is_empty() {
        mime_type_from_extension(path).into()
    } else {
        mime.into()
    }
}

pub(super) fn read_original(path: &Path) -> Result<Vec<u8>, String> {
    let file = std::fs::File::open(path)
        .map_err(|error| format!("Couldn't open the stored file: {error}"))?;
    let mut bytes = Vec::new();
    use std::io::Read;
    file.take(MAX_STORED_COPY_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("Couldn't read the stored file: {error}"))?;
    if bytes.len() as u64 > MAX_STORED_COPY_BYTES {
        return Err("This file is too large for this action.".into());
    }
    Ok(bytes)
}

pub(super) fn clean_copy(bytes: Vec<u8>, mime: &str, enabled: bool) -> Result<Vec<u8>, String> {
    if enabled {
        location::clean(bytes, mime)
    } else {
        Ok(bytes)
    }
}

#[derive(Serialize)]
pub struct AttachmentDetails {
    #[serde(flatten)]
    details: MediaMetadata,
    /// The original is still kept for a safety copy: when it was taken and when it expires.
    held_by_copy: Option<HeldOriginal>,
}

#[derive(Serialize)]
pub struct HeldOriginal {
    from: i64,
    until: i64,
}

#[tauri::command]
pub async fn attachment_media_details(
    app: AppHandle,
    attachment_id: String,
) -> Result<AttachmentDetails, String> {
    let (path, mime) = get_attachment_info(&app, &attachment_id).await?;
    let (hash, details) = tauri::async_runtime::spawn_blocking(move || {
        let bytes = read_original(&path)?;
        let hash = crate::commands::ingest::compute_hash(&bytes);
        Ok::<_, String>((hash, location::inspect(&bytes, &mime)))
    })
    .await
    .map_err(|error| error.to_string())??;
    let pool = crate::db::get_pool(&app)?;
    let held_by_copy = holds::held_between(&pool, &hash)
        .await?
        .map(|(from, until)| HeldOriginal { from, until });
    Ok(AttachmentDetails {
        details,
        held_by_copy,
    })
}

#[tauri::command]
pub async fn remove_attachment_metadata(
    app: AppHandle,
    memory_id: String,
    attachment_id: String,
    also_from_safety_copies: Option<bool>,
) -> Result<bool, String> {
    let (path, mime) = get_attachment_info(&app, &attachment_id).await?;
    if !mime.starts_with("image/") && !mime.starts_with("video/") {
        return Err("Metadata can be removed from photos and videos.".into());
    }
    let (hash, bytes, mime) = tauri::async_runtime::spawn_blocking(move || {
        let bytes = read_original(&path)?;
        let hash = crate::commands::ingest::compute_hash(&bytes);
        Ok::<_, String>((hash, location::clean(bytes, &mime)?, mime))
    })
    .await
    .map_err(|error| error.to_string())??;
    let pool = crate::db::get_pool(&app)?;
    let attachments = crate::db::get_attachments_dir(&app)?;
    super::ingest::replace_memory_media(
        &pool,
        &attachments,
        &memory_id,
        &attachment_id,
        &hash,
        &bytes,
        &mime,
        also_from_safety_copies == Some(true),
    )
    .await
}
