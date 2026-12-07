use base64::{engine::general_purpose, Engine as _};
use tauri::AppHandle;

use super::ingest::{mime_type_from_extension, read_source_file};
use crate::db;
use crate::media::capture_date;
use crate::privacy::{self, LocationChoice, PrivacySettings};

fn decode(bytes_base64: &str) -> Result<Vec<u8>, String> {
    general_purpose::STANDARD
        .decode(bytes_base64)
        .map_err(|e| format!("Failed to decode photo bytes: {e}"))
}

#[tauri::command]
pub async fn get_privacy_settings(app: AppHandle) -> Result<PrivacySettings, String> {
    privacy::load(&db::get_pool(&app)?).await
}

#[tauri::command]
pub async fn save_privacy_settings(
    app: AppHandle,
    settings: PrivacySettings,
) -> Result<(), String> {
    privacy::save(&db::get_pool(&app)?, settings).await
}

#[tauri::command]
pub async fn photo_carries_location(bytes_base64: String) -> Result<bool, String> {
    privacy::carries_location(decode(&bytes_base64)?).await
}

#[tauri::command]
pub async fn photo_capture_date(
    bytes_base64: String,
    mime_type: String,
) -> Result<Option<i64>, String> {
    let bytes = decode(&bytes_base64)?;
    tokio::task::spawn_blocking(move || capture_date::capture_date_ms(&bytes, &mime_type))
        .await
        .map_err(|e| format!("Capture date task failed: {e}"))
}

#[tauri::command]
pub async fn paths_carrying_location(paths: Vec<String>) -> Result<Vec<bool>, String> {
    let mut answers = Vec::with_capacity(paths.len());
    for path in paths {
        let path = std::path::PathBuf::from(path);
        if !mime_type_from_extension(&path).starts_with("image/") {
            answers.push(false);
            continue;
        }
        let source = tokio::task::spawn_blocking(move || read_source_file(&path))
            .await
            .map_err(|e| format!("Failed to read file: {e}"))??;
        answers.push(privacy::carries_location(source.bytes).await?);
    }
    Ok(answers)
}

#[tauri::command]
pub async fn treat_photo_for_import(
    app: AppHandle,
    bytes_base64: String,
    mime_type: String,
    location_choice: Option<LocationChoice>,
) -> Result<String, String> {
    let bytes = decode(&bytes_base64)?;
    let pool = db::get_pool(&app)?;
    let prepared = privacy::prepare_for_storage(&pool, bytes, &mime_type, location_choice).await?;
    Ok(general_purpose::STANDARD.encode(prepared))
}
