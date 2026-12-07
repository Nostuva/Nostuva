use sqlx::SqlitePool;
use tauri::{AppHandle, Manager};

use super::{recover, Dirs};
use crate::commands::attachments::OPEN_CACHE_DIR;
use crate::db;
use crate::sync::versions::DeviceId;

const DEVICE_ID_META_KEY: &str = "vault_conversion_device_id";

pub(crate) fn dirs_for(app: &AppHandle) -> Result<Dirs, String> {
    let cache = app.path().app_cache_dir().map_err(|e| e.to_string())?;
    Ok(Dirs {
        attachments: db::get_attachments_dir(app)?,
        opened_copies: Some(cache.join(OPEN_CACHE_DIR)),
    })
}

pub(crate) async fn local_device_id(pool: &SqlitePool) -> Result<DeviceId, String> {
    let from_identity: Option<Vec<u8>> =
        sqlx::query_scalar("SELECT device_pub FROM device_identity WHERE id = 1")
            .fetch_optional(pool)
            .await
            .map_err(|e| e.to_string())?;
    let text = match from_identity {
        Some(public_key) => hex::encode(public_key),
        None => stored_fallback_device_id(pool).await?,
    };
    DeviceId::parse(&text).map_err(|e| e.to_string())
}

async fn stored_fallback_device_id(pool: &SqlitePool) -> Result<String, String> {
    let stored: Option<String> = sqlx::query_scalar("SELECT value FROM app_meta WHERE key = $1")
        .bind(DEVICE_ID_META_KEY)
        .fetch_optional(pool)
        .await
        .map_err(|e| e.to_string())?
        .flatten();
    if let Some(stored) = stored {
        return Ok(stored);
    }
    let mut bytes = [0u8; 16];
    rand::fill(&mut bytes);
    let created = format!("local-{}", hex::encode(bytes));
    sqlx::query("INSERT INTO app_meta (key, value) VALUES ($1, $2)")
        .bind(DEVICE_ID_META_KEY)
        .bind(&created)
        .execute(pool)
        .await
        .map_err(|e| e.to_string())?;
    Ok(created)
}

pub async fn recover_interrupted_protections(app: &AppHandle) {
    let (Ok(pool), Ok(dirs)) = (db::get_pool(app), dirs_for(app)) else {
        return;
    };
    crate::vault_files::clear_uploads(&dirs.attachments);
    if let Err(error) = recover(&pool, &dirs).await {
        log::error!("[recover_interrupted_protections] recovery failed: {error}");
    }
}
