use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};
use tauri::AppHandle;

use super::tag_key;
use crate::db;
use crate::vault_locks::{ensure_memory_open, memory_shows_held_sql};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TagPoolEntry {
    pub name: String,
    pub key: String,
    pub added_by: String,
    pub count: i64,
}

pub async fn pool_entries(
    pool: &SqlitePool,
    prefix: &str,
    limit: i64,
) -> Result<Vec<TagPoolEntry>, String> {
    let prefix_key = tag_key(prefix.trim());
    let rows = sqlx::query(&format!(
        "SELECT mt.tag_key AS key,
                COALESCE((SELECT tm.tag_name FROM tag_meta tm WHERE tm.tag_key = mt.tag_key),
                         MIN(mt.tag_name)) AS name,
                MAX(mt.added_by = 'user') AS has_user,
                COUNT(*) AS memory_count
         FROM memory_tags mt
         JOIN memories m ON m.id = mt.memory_id
         WHERE m.deleted_at IS NULL
           AND NOT {}
           AND substr(mt.tag_key, 1, $1) = $2
         GROUP BY mt.tag_key
         ORDER BY has_user DESC, memory_count DESC, mt.tag_key
         LIMIT $3",
        memory_shows_held_sql("m.id")
    ))
    .bind(prefix_key.chars().count() as i64)
    .bind(&prefix_key)
    .bind(limit.max(0))
    .fetch_all(pool)
    .await
    .map_err(|e| format!("Failed to list tags: {e}"))?;

    rows.iter()
        .map(|row| {
            let has_user: i64 = row.get("has_user");
            Ok(TagPoolEntry {
                name: row.get("name"),
                key: row.get("key"),
                added_by: if has_user == 1 { "user" } else { "auto" }.to_string(),
                count: row.get("memory_count"),
            })
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TagPlacement {
    Row,
    Chip,
}

impl TagPlacement {
    fn explicit(self) -> bool {
        self == TagPlacement::Row
    }
}

pub async fn add_tag(
    pool: &SqlitePool,
    memory_id: &str,
    name: &str,
    placement: TagPlacement,
) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("A tag needs a name".to_string());
    }
    ensure_memory_open(pool, memory_id).await?;
    let key = tag_key(name);
    let explicit = placement.explicit();
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    sqlx::query(
        "UPDATE memory_tags
         SET added_by = 'user', confidence = NULL, source = NULL, tag_name = $3, explicit = $4
         WHERE memory_id = $1 AND tag_key = $2 AND added_by = 'auto'",
    )
    .bind(memory_id)
    .bind(&key)
    .bind(name)
    .bind(explicit)
    .execute(&mut *tx)
    .await
    .map_err(|e| format!("Failed to adopt automatic tag: {e}"))?;
    sqlx::query(
        "INSERT INTO memory_tags (memory_id, tag_name, tag_key, added_by, explicit)
         VALUES ($1, $2, $3, 'user', $4)
         ON CONFLICT (memory_id, tag_key) DO UPDATE SET explicit = 1
         WHERE excluded.explicit = 1 AND memory_tags.explicit = 0",
    )
    .bind(memory_id)
    .bind(name)
    .bind(&key)
    .bind(explicit)
    .execute(&mut *tx)
    .await
    .map_err(|e| format!("Failed to add tag: {e}"))?;
    tx.commit().await.map_err(|e| e.to_string())
}

pub async fn remove_tag(
    pool: &SqlitePool,
    memory_id: &str,
    name: &str,
    placement: TagPlacement,
) -> Result<bool, String> {
    ensure_memory_open(pool, memory_id).await?;
    let key = tag_key(name.trim());
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    let row: Option<(String, bool)> = sqlx::query_as(
        "SELECT added_by, explicit FROM memory_tags WHERE memory_id = $1 AND tag_key = $2",
    )
    .bind(memory_id)
    .bind(&key)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|e| format!("Failed to read tag: {e}"))?;
    let Some((added_by, explicit)) = row else {
        return Ok(false);
    };
    if placement == TagPlacement::Chip && (explicit || added_by == "auto") {
        return Ok(explicit);
    }
    sqlx::query("DELETE FROM memory_tags WHERE memory_id = $1 AND tag_key = $2")
        .bind(memory_id)
        .bind(&key)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("Failed to remove tag: {e}"))?;
    if added_by == "auto" {
        sqlx::query(
            "INSERT INTO memory_removed_tags (memory_id, tag_key) VALUES ($1, $2)
             ON CONFLICT (memory_id, tag_key) DO UPDATE SET removed_at = unixepoch() * 1000",
        )
        .bind(memory_id)
        .bind(&key)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("Failed to remember the removed tag: {e}"))?;
    }
    tx.commit().await.map_err(|e| e.to_string())?;
    Ok(explicit)
}

#[tauri::command]
pub async fn list_tag_pool(
    app: AppHandle,
    prefix: String,
    limit: i64,
) -> Result<Vec<TagPoolEntry>, String> {
    pool_entries(&db::get_pool(&app)?, &prefix, limit).await
}

#[tauri::command]
pub async fn add_memory_tag(
    app: AppHandle,
    memory_id: String,
    tag: String,
    placement: TagPlacement,
) -> Result<(), String> {
    add_tag(&db::get_pool(&app)?, &memory_id, &tag, placement).await
}

#[tauri::command]
pub async fn remove_memory_tag(
    app: AppHandle,
    memory_id: String,
    tag: String,
    placement: TagPlacement,
) -> Result<bool, String> {
    remove_tag(&db::get_pool(&app)?, &memory_id, &tag, placement).await
}
