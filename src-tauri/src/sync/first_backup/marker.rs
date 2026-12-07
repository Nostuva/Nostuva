use serde::Serialize;
use sqlx::{Row, SqlitePool};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FirstSyncBackup {
    pub archive_path: String,
    pub archive_sha256: String,
    pub archive_bytes: u64,
    pub schema_version: i64,
    pub validated_at: i64,
}

pub async fn read(pool: &SqlitePool) -> Result<Option<FirstSyncBackup>, String> {
    let row = sqlx::query(
        "SELECT archive_path, archive_sha256, archive_bytes, schema_version, validated_at
         FROM first_sync_backup WHERE id = 1",
    )
    .fetch_optional(pool)
    .await
    .map_err(|e| format!("Could not read the first-sync backup marker: {e}"))?;
    Ok(row.map(|row| FirstSyncBackup {
        archive_path: row.get("archive_path"),
        archive_sha256: row.get("archive_sha256"),
        archive_bytes: row.get::<i64, _>("archive_bytes") as u64,
        schema_version: row.get("schema_version"),
        validated_at: row.get("validated_at"),
    }))
}

pub async fn write(pool: &SqlitePool, marker: &FirstSyncBackup) -> Result<(), String> {
    sqlx::query(
        "INSERT INTO first_sync_backup
            (id, archive_path, archive_sha256, archive_bytes, schema_version, validated_at)
         VALUES (1, $1, $2, $3, $4, $5)
         ON CONFLICT (id) DO UPDATE SET
            archive_path = excluded.archive_path,
            archive_sha256 = excluded.archive_sha256,
            archive_bytes = excluded.archive_bytes,
            schema_version = excluded.schema_version,
            validated_at = excluded.validated_at",
    )
    .bind(&marker.archive_path)
    .bind(&marker.archive_sha256)
    .bind(marker.archive_bytes as i64)
    .bind(marker.schema_version)
    .bind(marker.validated_at)
    .execute(pool)
    .await
    .map_err(|e| format!("Could not record the first-sync backup: {e}"))?;
    Ok(())
}

pub async fn clear(pool: &SqlitePool) -> Result<(), String> {
    sqlx::query("DELETE FROM first_sync_backup")
        .execute(pool)
        .await
        .map_err(|e| format!("Could not reset the first-sync backup marker: {e}"))?;
    Ok(())
}

pub(crate) async fn clear_in_restored_database(pool: &SqlitePool) -> Result<(), String> {
    let has_marker_table: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'first_sync_backup'",
    )
    .fetch_one(pool)
    .await
    .map_err(|e| e.to_string())?;
    if has_marker_table == 0 {
        return Ok(());
    }
    clear(pool).await
}
