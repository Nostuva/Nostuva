use sqlx::SqlitePool;
use tauri::AppHandle;

use crate::db;

pub mod dates;
pub mod drafts;

#[tauri::command]
pub async fn set_memory_pinned(app: AppHandle, id: String, pinned: bool) -> Result<(), String> {
    let pool = db::get_pool(&app)?;
    set_pinned(&pool, &id, pinned).await.map_err(|e| {
        log::error!("Failed to set pin for memory [{id}]: {e}");
        e
    })
}

async fn set_pinned(pool: &SqlitePool, id: &str, pinned: bool) -> Result<(), String> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_millis() as i64;
    let updated = sqlx::query(
        "UPDATE memories SET is_pinned = $1, updated_at = $2 WHERE id = $3 AND deleted_at IS NULL",
    )
    .bind(pinned)
    .bind(now)
    .bind(id)
    .execute(pool)
    .await
    .map_err(|e| e.to_string())?;
    if updated.rows_affected() == 0 {
        return Err(format!("Memory {id} not found or deleted"));
    }
    log::debug!("Set memory [{id}] pinned={pinned}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::Row;

    async fn pool() -> SqlitePool {
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        crate::testing::apply_migrations(&pool).await;
        sqlx::raw_sql("INSERT INTO memories (id, type, title, updated_at) VALUES ('test', 'note', 'Keep me', 1);")
        .execute(&pool)
        .await
        .unwrap();
        pool
    }

    #[tokio::test]
    async fn pin_and_unpin_update_timestamp_without_touching_the_body() {
        let pool = pool().await;
        for pinned in [true, false] {
            set_pinned(&pool, "test", pinned).await.unwrap();
            let row =
                sqlx::query("SELECT is_pinned, updated_at, body FROM memories WHERE id = 'test'")
                    .fetch_one(&pool)
                    .await
                    .unwrap();
            assert_eq!(row.get::<bool, _>("is_pinned"), pinned);
            assert!(row.get::<i64, _>("updated_at") > 1);
            assert!(row.get::<Option<String>, _>("body").is_none());
        }
    }

    #[tokio::test]
    async fn rejects_missing_and_deleted_memories() {
        let pool = pool().await;
        assert!(set_pinned(&pool, "missing", true).await.is_err());
        sqlx::query("UPDATE memories SET deleted_at = 2 WHERE id = 'test'")
            .execute(&pool)
            .await
            .unwrap();
        assert!(set_pinned(&pool, "test", true).await.is_err());
        let row: (bool, i64) =
            sqlx::query_as("SELECT is_pinned, updated_at FROM memories WHERE id = 'test'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(row, (false, 1));
    }
}
