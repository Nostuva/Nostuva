mod validation;

use crate::structs::ui_preferences::{UiPreferenceKey, UiPreferences};
use serde_json::{Map, Value};
use sqlx::SqlitePool;
use std::collections::HashMap;
use tauri::AppHandle;
use validation::{canonical_preferences, default_value, legacy_value, normalize, MAX_VALUE_BYTES};

const MIGRATED_KEY: &str = "ui_preferences.migrated";

fn now_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|value| value.as_millis().min(u64::MAX as u128) as u64)
        .unwrap_or(0)
}

#[tauri::command]
pub async fn get_ui_preferences(app: AppHandle) -> Result<UiPreferences, String> {
    read(&crate::db::get_pool(&app)?, now_millis()).await
}

async fn read(pool: &SqlitePool, now: u64) -> Result<UiPreferences, String> {
    let mut transaction = pool
        .begin()
        .await
        .map_err(|error| format!("Failed to begin app preference read: {error}"))?;
    let migrated: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM app_meta WHERE key = ?)")
        .bind(MIGRATED_KEY)
        .fetch_one(&mut *transaction)
        .await
        .map_err(|error| format!("Failed to read app preference marker: {error}"))?;
    if !migrated {
        return Err("ui_preferences_not_initialized".to_string());
    }
    let mut values = Map::new();
    for key in UiPreferenceKey::ALL {
        let existing: Option<String> =
            sqlx::query_scalar("SELECT value FROM app_meta WHERE key = ?")
                .bind(key.storage_key())
                .fetch_optional(&mut *transaction)
                .await
                .map_err(|error| format!("Failed to read app preferences: {error}"))?;
        values.insert(key.name().to_string(), stored_value(key, existing, now));
    }
    let preferences = canonical_preferences(values)?;
    transaction
        .commit()
        .await
        .map_err(|error| format!("Failed to finish app preference read: {error}"))?;
    Ok(preferences)
}

fn stored_value(key: UiPreferenceKey, existing: Option<String>, now: u64) -> Value {
    existing
        .filter(|raw| raw.len() <= MAX_VALUE_BYTES)
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .as_ref()
        .and_then(|value| normalize(key, value, now))
        .unwrap_or_else(|| default_value(key))
}

#[tauri::command]
pub async fn initialize_ui_preferences(
    app: AppHandle,
    legacy: HashMap<String, Option<String>>,
) -> Result<UiPreferences, String> {
    initialize(&crate::db::get_pool(&app)?, &legacy, now_millis()).await
}

#[tauri::command]
pub async fn save_ui_preference(
    app: AppHandle,
    key: UiPreferenceKey,
    value: Value,
) -> Result<Value, String> {
    save(&crate::db::get_pool(&app)?, key, value, now_millis()).await
}

pub(crate) async fn initialize(
    pool: &SqlitePool,
    legacy: &HashMap<String, Option<String>>,
    now: u64,
) -> Result<UiPreferences, String> {
    if legacy.keys().any(|name| {
        !UiPreferenceKey::ALL
            .iter()
            .any(|key| key.legacy_key() == name)
    }) {
        return Err("Unexpected legacy app preference".to_string());
    }
    let mut transaction = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|error| format!("Failed to begin app preference initialization: {error}"))?;
    let migrated: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM app_meta WHERE key = ?)")
        .bind(MIGRATED_KEY)
        .fetch_one(&mut *transaction)
        .await
        .map_err(|error| format!("Failed to read app preference marker: {error}"))?;
    let mut values = Map::new();
    for key in UiPreferenceKey::ALL {
        let existing: Option<String> =
            sqlx::query_scalar("SELECT value FROM app_meta WHERE key = ?")
                .bind(key.storage_key())
                .fetch_optional(&mut *transaction)
                .await
                .map_err(|error| format!("Failed to read app preferences: {error}"))?;
        let value = if let Some(existing) = existing {
            stored_value(key, Some(existing), now)
        } else if !migrated {
            legacy_value(
                key,
                legacy.get(key.legacy_key()).and_then(Option::as_deref),
                now,
            )
        } else {
            default_value(key)
        };
        if !migrated {
            sqlx::query(
                "INSERT INTO app_meta (key, value) VALUES (?, ?) ON CONFLICT(key) DO NOTHING",
            )
            .bind(key.storage_key())
            .bind(value.to_string())
            .execute(&mut *transaction)
            .await
            .map_err(|error| format!("Failed to initialize app preferences: {error}"))?;
        }
        values.insert(key.name().to_string(), value);
    }
    let preferences = canonical_preferences(values)?;
    if !migrated {
        sqlx::query("INSERT INTO app_meta (key, value) VALUES (?, '1')")
            .bind(MIGRATED_KEY)
            .execute(&mut *transaction)
            .await
            .map_err(|error| format!("Failed to mark app preferences initialized: {error}"))?;
    }
    transaction
        .commit()
        .await
        .map_err(|error| format!("Failed to commit app preferences: {error}"))?;
    Ok(preferences)
}

async fn save(
    pool: &SqlitePool,
    key: UiPreferenceKey,
    value: Value,
    now: u64,
) -> Result<Value, String> {
    if value.to_string().len() > MAX_VALUE_BYTES {
        return Err("App preference exceeds its size limit".to_string());
    }
    let value =
        normalize(key, &value, now).ok_or_else(|| "Invalid app preference value".to_string())?;
    let mut transaction = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|error| format!("Failed to begin app preference write: {error}"))?;
    let migrated: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM app_meta WHERE key = ?)")
        .bind(MIGRATED_KEY)
        .fetch_one(&mut *transaction)
        .await
        .map_err(|error| format!("Failed to read app preference marker: {error}"))?;
    if !migrated {
        return Err("App preferences have not been initialized".to_string());
    }
    sqlx::query("INSERT INTO app_meta (key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value").bind(key.storage_key()).bind(value.to_string()).execute(&mut *transaction).await.map_err(|error| format!("Failed to save app preference: {error}"))?;
    transaction
        .commit()
        .await
        .map_err(|error| format!("Failed to commit app preference: {error}"))?;
    Ok(value)
}

#[cfg(test)]
mod tests;
