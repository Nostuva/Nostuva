use std::path::Path;

use serde_json::{json, Value};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::SqlitePool;

use super::args::Args;
use crate::migrations::REGISTRY;

pub async fn open(dir: &Path) -> Result<SqlitePool, String> {
    std::fs::create_dir_all(dir.join("attachments")).map_err(|e| e.to_string())?;
    let options = SqliteConnectOptions::new()
        .filename(dir.join("memories.db"))
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(sqlx::sqlite::SqliteSynchronous::Normal)
        .busy_timeout(std::time::Duration::from_secs(5));
    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(options)
        .await
        .map_err(|e| e.to_string())?;
    migrate(&pool).await?;
    Ok(pool)
}

async fn migrate(pool: &SqlitePool) -> Result<(), String> {
    sqlx::query("CREATE TABLE IF NOT EXISTS probe_migrations (version INTEGER PRIMARY KEY)")
        .execute(pool)
        .await
        .map_err(|e| e.to_string())?;
    for spec in REGISTRY {
        let applied: Option<i64> =
            sqlx::query_scalar("SELECT version FROM probe_migrations WHERE version = $1")
                .bind(spec.version)
                .fetch_optional(pool)
                .await
                .map_err(|e| e.to_string())?;
        if applied.is_some() {
            continue;
        }
        sqlx::raw_sql(spec.sql)
            .execute(pool)
            .await
            .map_err(|e| format!("migration {}: {e}", spec.version))?;
        sqlx::query("INSERT INTO probe_migrations (version) VALUES ($1)")
            .bind(spec.version)
            .execute(pool)
            .await
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub async fn edit(args: &Args) -> Result<Value, String> {
    let pool = open(&args.path("dir")?).await?;
    let updated =
        sqlx::query("UPDATE memories SET body = $2, updated_at = updated_at + 1 WHERE id = $1")
            .bind(args.text("memory")?)
            .bind(args.text("body")?)
            .execute(&pool)
            .await
            .map_err(|e| e.to_string())?;
    pool.close().await;
    Ok(json!({"edited": updated.rows_affected()}))
}

pub async fn delete(args: &Args) -> Result<Value, String> {
    let pool = open(&args.path("dir")?).await?;
    let deleted = sqlx::query("DELETE FROM memories WHERE id = $1")
        .bind(args.text("memory")?)
        .execute(&pool)
        .await
        .map_err(|e| e.to_string())?;
    pool.close().await;
    Ok(json!({"deleted": deleted.rows_affected()}))
}

pub async fn tag(args: &Args) -> Result<Value, String> {
    let pool = open(&args.path("dir")?).await?;
    let spelling = args.text("name")?;
    sqlx::query(
        "INSERT OR IGNORE INTO memory_tags (memory_id, tag_name, added_by, tag_key)
         VALUES ($1, $2, 'user', $3)",
    )
    .bind(args.text("memory")?)
    .bind(spelling)
    .bind(crate::tags::tag_key(spelling))
    .execute(&pool)
    .await
    .map_err(|e| e.to_string())?;
    pool.close().await;
    Ok(json!({"tagged": spelling}))
}

pub async fn lock_tag(args: &Args) -> Result<Value, String> {
    let pool = open(&args.path("dir")?).await?;
    let spelling = args.text("name")?;
    sqlx::query(
        "INSERT OR IGNORE INTO space_locked_tags (space_id, tag_name, tag_key) VALUES ($1, $2, $3)",
    )
    .bind(args.text("space")?)
    .bind(spelling)
    .bind(crate::tags::tag_key(spelling))
    .execute(&pool)
    .await
    .map_err(|e| e.to_string())?;
    pool.close().await;
    Ok(json!({"locked": spelling}))
}
