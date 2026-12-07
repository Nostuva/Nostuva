use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

pub struct DbState {
    pool: Option<sqlx::SqlitePool>,
    startup_error: Option<String>,
}

impl DbState {
    pub fn from_startup_result(result: Result<sqlx::SqlitePool, String>) -> Self {
        match result {
            Ok(pool) => Self {
                pool: Some(pool),
                startup_error: None,
            },
            Err(error) => Self {
                pool: None,
                startup_error: Some(error),
            },
        }
    }
}

pub async fn create_pool(app: &AppHandle) -> Result<sqlx::SqlitePool, String> {
    let db_path = get_db_path(app)?;
    if let Some(parent) = db_path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|e| format!("Failed to create database directory: {}", e))?;
    }

    log::debug!("Opening SQLite database");

    let connect_options = SqliteConnectOptions::new()
        .filename(&db_path)
        .create_if_missing(true);

    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(connect_options)
        .await
        .map_err(|e| format!("Failed to connect to database: {}", e))?;

    match sqlx::query_scalar::<_, String>("PRAGMA journal_mode=WAL")
        .fetch_one(&pool)
        .await
    {
        Ok(mode) => log::debug!("SQLite journal mode set to {}", mode),
        Err(e) => {
            log::warn!(
                "Failed to enable SQLite WAL mode, falling back to DELETE journal mode: {}",
                e
            );
            sqlx::query("PRAGMA journal_mode=DELETE")
                .execute(&pool)
                .await
                .map_err(|fallback_error| {
                    format!(
                        "Failed to configure SQLite journal mode after WAL error [{}]: {}",
                        e, fallback_error
                    )
                })?;
        }
    }

    sqlx::query("PRAGMA synchronous=NORMAL")
        .execute(&pool)
        .await
        .map_err(|e| format!("Failed to set synchronous mode: {}", e))?;
    sqlx::query("PRAGMA busy_timeout=5000")
        .execute(&pool)
        .await
        .map_err(|e| format!("Failed to set busy timeout: {}", e))?;

    Ok(pool)
}

pub fn get_pool(app: &AppHandle) -> Result<sqlx::SqlitePool, String> {
    let state = app.state::<DbState>();
    state.inner().pool.clone().ok_or_else(|| {
        format!(
            "Database unavailable: {}",
            state
                .inner()
                .startup_error
                .as_deref()
                .unwrap_or("database pool was not initialized")
        )
    })
}

pub fn get_db_path(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_config_dir()
        .map_err(|e| format!("Failed to get config dir: {}", e))
        .map(|p| p.join("memories.db"))
}

pub fn get_local_data_dir(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_local_data_dir()
        .map_err(|e| format!("Failed to get local data dir: {}", e))
}

pub fn get_attachments_dir(app: &AppHandle) -> Result<PathBuf, String> {
    get_local_data_dir(app).map(|p| p.join("attachments"))
}
