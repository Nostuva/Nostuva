use sqlx::SqlitePool;

use crate::app_meta::{read_meta, write_meta};

const ENABLED_KEY: &str = "sync_enabled";
const LAST_SYNCED_KEY: &str = "sync_last_synced_at";

pub async fn is_enabled(pool: &SqlitePool) -> bool {
    read_meta(pool, ENABLED_KEY)
        .await
        .inspect_err(|error| log::warn!("{error}"))
        .ok()
        .flatten()
        .is_some_and(|value| value == "1")
}

pub async fn set_enabled(pool: &SqlitePool, enabled: bool) -> Result<(), String> {
    write_meta(pool, ENABLED_KEY, if enabled { "1" } else { "0" }).await
}

pub async fn load_last_synced_at(pool: &SqlitePool) -> Option<i64> {
    read_meta(pool, LAST_SYNCED_KEY)
        .await
        .inspect_err(|error| log::warn!("{error}"))
        .ok()
        .flatten()
        .and_then(|value| value.parse().ok())
}

pub async fn save_last_synced_at(pool: &SqlitePool, at: i64) {
    if let Err(error) = write_meta(pool, LAST_SYNCED_KEY, &at.to_string()).await {
        log::warn!("{error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::apply_migrations;
    use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};

    async fn pool(dir: &tempfile::TempDir) -> SqlitePool {
        let options = SqliteConnectOptions::new()
            .filename(dir.path().join("test.db"))
            .create_if_missing(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await
            .unwrap();
        apply_migrations(&pool).await;
        pool
    }

    #[test]
    fn sync_is_off_until_it_is_turned_on_and_the_choice_is_remembered() {
        tauri::async_runtime::block_on(async {
            let dir = tempfile::tempdir().unwrap();
            let pool = pool(&dir).await;
            assert!(!is_enabled(&pool).await);
            set_enabled(&pool, true).await.unwrap();
            assert!(is_enabled(&pool).await);
            set_enabled(&pool, false).await.unwrap();
            assert!(!is_enabled(&pool).await);
        });
    }

    #[test]
    fn the_last_successful_sync_survives_a_restart() {
        tauri::async_runtime::block_on(async {
            let dir = tempfile::tempdir().unwrap();
            let pool = pool(&dir).await;
            assert_eq!(load_last_synced_at(&pool).await, None);
            save_last_synced_at(&pool, 1_700_000_000_123).await;
            assert_eq!(load_last_synced_at(&pool).await, Some(1_700_000_000_123));
        });
    }
}
