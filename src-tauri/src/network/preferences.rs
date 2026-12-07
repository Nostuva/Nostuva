use sqlx::SqlitePool;

use crate::app_meta::{read_meta, write_meta};

const ONLY_ON_WIFI_KEY: &str = "only_on_wifi";

pub fn default_only_on_wifi() -> bool {
    cfg!(any(target_os = "android", target_os = "ios"))
}

pub async fn only_on_wifi(pool: &SqlitePool) -> bool {
    read_meta(pool, ONLY_ON_WIFI_KEY)
        .await
        .inspect_err(|error| log::warn!("{error}"))
        .ok()
        .flatten()
        .map_or_else(default_only_on_wifi, |value| value == "1")
}

pub async fn set_only_on_wifi(pool: &SqlitePool, only_on_wifi: bool) -> Result<(), String> {
    write_meta(pool, ONLY_ON_WIFI_KEY, if only_on_wifi { "1" } else { "0" }).await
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
    fn only_on_wifi_follows_the_platform_until_the_user_chooses() {
        tauri::async_runtime::block_on(async {
            let dir = tempfile::tempdir().unwrap();
            let pool = pool(&dir).await;
            assert_eq!(only_on_wifi(&pool).await, default_only_on_wifi());
            assert_eq!(
                default_only_on_wifi(),
                cfg!(any(target_os = "android", target_os = "ios"))
            );
            set_only_on_wifi(&pool, !default_only_on_wifi())
                .await
                .unwrap();
            assert_eq!(only_on_wifi(&pool).await, !default_only_on_wifi());
            set_only_on_wifi(&pool, default_only_on_wifi())
                .await
                .unwrap();
            assert_eq!(only_on_wifi(&pool).await, default_only_on_wifi());
        });
    }
}
