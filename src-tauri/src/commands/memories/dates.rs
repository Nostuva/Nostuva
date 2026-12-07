use sqlx::SqlitePool;
use tauri::AppHandle;

use crate::aggregate::DateSource;
use crate::db;

const EARLIEST_MS: i64 = -62_135_596_800_000;
const LATEST_MS: i64 = 253_402_300_799_999;

#[tauri::command]
pub async fn set_memory_date(
    app: AppHandle,
    memory_id: String,
    ms: Option<i64>,
) -> Result<(), String> {
    let pool = db::get_pool(&app)?;
    set_date(&pool, &memory_id, ms).await.map_err(|e| {
        log::error!("Failed to set the date of memory [{memory_id}]: {e}");
        e
    })
}

async fn set_date(pool: &SqlitePool, memory_id: &str, ms: Option<i64>) -> Result<(), String> {
    if let Some(ms) = ms {
        if !(EARLIEST_MS..=LATEST_MS).contains(&ms) {
            return Err(format!("Date {ms} is outside years 1 to 9999"));
        }
    }
    let now = now_ms()?;
    let updated = match ms {
        Some(ms) => sqlx::query(
            "UPDATE memories SET date_at = $1, date_source = $2, updated_at = $3
             WHERE id = $4 AND deleted_at IS NULL",
        )
        .bind(ms)
        .bind(DateSource::Hand.as_str())
        .bind(now)
        .bind(memory_id),
        None => sqlx::query(
            "UPDATE memories SET date_at = created_at, date_source = $1, updated_at = $2
             WHERE id = $3 AND deleted_at IS NULL",
        )
        .bind(DateSource::Saved.as_str())
        .bind(now)
        .bind(memory_id),
    }
    .execute(pool)
    .await
    .map_err(|e| e.to_string())?;
    if updated.rows_affected() == 0 {
        return Err(format!("Memory {memory_id} not found or deleted"));
    }
    log::debug!("Set memory [{memory_id}] date to {ms:?}");
    Ok(())
}

fn now_ms() -> Result<i64, String> {
    let elapsed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?;
    Ok(elapsed.as_millis() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::Row;

    const SAVED: i64 = 1_700_000_000_000;
    const CAPTURED: i64 = 1_650_000_000_000;
    const HAND: i64 = 1_600_000_000_000;

    async fn pool_with(date_at: i64, date_source: &str) -> SqlitePool {
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        crate::testing::apply_migrations(&pool).await;
        sqlx::query(
            "INSERT INTO memories (id, type, title, created_at, updated_at, date_at, date_source)
             VALUES ('m', 'image', 'Boat', $1, 1, $2, $3)",
        )
        .bind(SAVED)
        .bind(date_at)
        .bind(date_source)
        .execute(&pool)
        .await
        .unwrap();
        pool
    }

    async fn read(pool: &SqlitePool) -> (i64, String, i64, i64) {
        let row = sqlx::query(
            "SELECT date_at, date_source, created_at, updated_at FROM memories WHERE id = 'm'",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        (
            row.get("date_at"),
            row.get("date_source"),
            row.get("created_at"),
            row.get("updated_at"),
        )
    }

    #[tokio::test]
    async fn a_hand_date_replaces_a_captured_date_and_keeps_created_at() {
        let pool = pool_with(CAPTURED, "capture").await;
        set_date(&pool, "m", Some(HAND)).await.unwrap();
        let (date_at, source, created_at, updated_at) = read(&pool).await;
        assert_eq!((date_at, source.as_str()), (HAND, "hand"));
        assert_eq!(created_at, SAVED);
        assert!(updated_at > 1);
    }

    #[tokio::test]
    async fn a_hand_date_replaces_a_saved_date() {
        let pool = pool_with(SAVED, "saved").await;
        set_date(&pool, "m", Some(HAND)).await.unwrap();
        let (date_at, source, created_at, _) = read(&pool).await;
        assert_eq!((date_at, source.as_str()), (HAND, "hand"));
        assert_eq!(created_at, SAVED);
    }

    #[tokio::test]
    async fn clearing_the_hand_date_falls_back_to_the_saved_date() {
        let pool = pool_with(CAPTURED, "capture").await;
        set_date(&pool, "m", Some(HAND)).await.unwrap();
        set_date(&pool, "m", None).await.unwrap();
        let (date_at, source, created_at, _) = read(&pool).await;
        assert_eq!((date_at, source.as_str()), (SAVED, "saved"));
        assert_eq!(created_at, SAVED);
    }

    #[tokio::test]
    async fn the_hand_date_can_be_set_again_after_clearing() {
        let pool = pool_with(SAVED, "saved").await;
        set_date(&pool, "m", Some(HAND)).await.unwrap();
        set_date(&pool, "m", None).await.unwrap();
        set_date(&pool, "m", Some(CAPTURED)).await.unwrap();
        let (date_at, source, _, _) = read(&pool).await;
        assert_eq!((date_at, source.as_str()), (CAPTURED, "hand"));
    }

    #[tokio::test]
    async fn dates_before_year_one_or_after_year_9999_are_refused() {
        let pool = pool_with(SAVED, "saved").await;
        assert!(set_date(&pool, "m", Some(EARLIEST_MS - 1)).await.is_err());
        assert!(set_date(&pool, "m", Some(LATEST_MS + 1)).await.is_err());
        let (date_at, source, _, _) = read(&pool).await;
        assert_eq!((date_at, source.as_str()), (SAVED, "saved"));
    }

    #[tokio::test]
    async fn missing_and_trashed_memories_are_refused() {
        let pool = pool_with(SAVED, "saved").await;
        assert!(set_date(&pool, "missing", Some(HAND)).await.is_err());
        sqlx::query("UPDATE memories SET deleted_at = 2 WHERE id = 'm'")
            .execute(&pool)
            .await
            .unwrap();
        assert!(set_date(&pool, "m", Some(HAND)).await.is_err());
        assert!(set_date(&pool, "m", None).await.is_err());
    }
}
