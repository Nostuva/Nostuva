use crate::db;
use crate::media::color::quantize_lab;
use crate::media::{ColorPaletteData, Signal, SignalType};
use crate::tags::tag_key;
use sqlx::{SqliteConnection, SqlitePool};
use tauri::AppHandle;

#[derive(Debug, Clone)]
pub struct AutoTagRecord {
    pub tag_name: String,
    pub confidence: Option<f32>,
    pub source: String,
}

pub async fn store_signal(pool: &SqlitePool, signal: &Signal) -> Result<(), String> {
    let mut conn = pool.acquire().await.map_err(|error| error.to_string())?;
    store_signal_on(&mut conn, signal).await
}

pub async fn store_signal_on(conn: &mut SqliteConnection, signal: &Signal) -> Result<(), String> {
    let data_str =
        serde_json::to_string(&signal.data).map_err(|e| format!("Failed to serialize: {}", e))?;

    sqlx::query(
        "DELETE FROM memory_signals WHERE memory_id = $1 AND signal_type = $2 AND producer = $3",
    )
    .bind(&signal.memory_id)
    .bind(signal.signal_type.to_string())
    .bind(&signal.producer)
    .execute(&mut *conn)
    .await
    .map_err(|e| format!("Failed to remove old signal: {}", e))?;

    sqlx::query(
        r#"INSERT INTO memory_signals (id, memory_id, signal_type, producer, confidence, data_json, version, model_id, dimension, created_at)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)"#,
    )
    .bind(&signal.id)
    .bind(&signal.memory_id)
    .bind(signal.signal_type.to_string())
    .bind(&signal.producer)
    .bind(signal.confidence)
    .bind(&data_str)
    .bind(&signal.version)
    .bind(&signal.model_id)
    .bind(signal.dimension)
    .bind(signal.created_at)
    .execute(conn)
    .await
    .map_err(|e| format!("Failed to store signal: {}", e))?;

    Ok(())
}

pub async fn store_color_index(
    pool: &SqlitePool,
    memory_id: &str,
    signal_id: &str,
    palette: &ColorPaletteData,
) -> Result<(), String> {
    for color in &palette.colors {
        let (l_bin, a_bin, b_bin) = quantize_lab(&color.lab);

        sqlx::query(
            r#"INSERT OR REPLACE INTO memory_colors (memory_id, signal_id, lab_l, lab_a, lab_b, weight, hex_color)
            VALUES ($1, $2, $3, $4, $5, $6, $7)"#,
        )
        .bind(memory_id)
        .bind(signal_id)
        .bind(l_bin)
        .bind(a_bin)
        .bind(b_bin)
        .bind(color.weight)
        .bind(&color.hex)
        .execute(pool)
        .await
        .map_err(|e| format!("Failed to store color index: {}", e))?;
    }

    Ok(())
}

/// Clears only auto tags whose `source` matches the given prefix (e.g. `"vlm_"`).
pub async fn clear_auto_tags_by_source_prefix(
    pool: &SqlitePool,
    memory_id: &str,
    source_prefix: &str,
) -> Result<(), String> {
    let pattern = format!("{}%", source_prefix);
    sqlx::query(
        "DELETE FROM memory_tags WHERE memory_id = $1 AND added_by = 'auto' AND source LIKE $2",
    )
    .bind(memory_id)
    .bind(&pattern)
    .execute(pool)
    .await
    .map_err(|e| format!("Failed to clear auto tags by source: {}", e))?;

    Ok(())
}

/// Deletes one kind of signal whose producer starts with `producer_prefix` (e.g. `"openrouter:"`).
pub async fn clear_signals_by_producer_prefix(
    pool: &SqlitePool,
    memory_id: &str,
    signal_type: SignalType,
    producer_prefix: &str,
) -> Result<u64, String> {
    crate::vault_locks::ensure_memory_open(pool, memory_id).await?;
    sqlx::query(
        "DELETE FROM memory_signals WHERE memory_id = $1 AND signal_type = $2 AND substr(producer, 1, length($3)) = $3",
    )
    .bind(memory_id)
    .bind(signal_type.to_string())
    .bind(producer_prefix)
    .execute(pool)
    .await
    .map(|done| done.rows_affected())
    .map_err(|e| format!("Failed to clear signals: {}", e))
}

pub async fn store_auto_tags(
    pool: &SqlitePool,
    memory_id: &str,
    tags: &[AutoTagRecord],
) -> Result<(), String> {
    let mut conn = pool.acquire().await.map_err(|error| error.to_string())?;
    store_auto_tags_on(&mut conn, memory_id, tags).await
}

pub async fn store_auto_tags_on(
    conn: &mut SqliteConnection,
    memory_id: &str,
    tags: &[AutoTagRecord],
) -> Result<(), String> {
    for tag in tags {
        let display_tag = tag.tag_name.trim();
        if display_tag.is_empty() {
            continue;
        }

        sqlx::query(
            r#"INSERT INTO memory_tags (memory_id, tag_name, tag_key, added_by, confidence, source)
            SELECT $1, $2, $3, 'auto', $4, $5
            WHERE NOT EXISTS (
                SELECT 1 FROM memory_removed_tags WHERE memory_id = $1 AND tag_key = $3
            )
            ON CONFLICT (memory_id, tag_key) DO UPDATE SET
                confidence = excluded.confidence, source = excluded.source
            WHERE memory_tags.added_by = 'auto'"#,
        )
        .bind(memory_id)
        .bind(display_tag)
        .bind(tag_key(display_tag))
        .bind(tag.confidence)
        .bind(&tag.source)
        .execute(&mut *conn)
        .await
        .map_err(|e| format!("Failed to store auto tag: {}", e))?;
    }

    Ok(())
}

pub async fn get_memory_file_path(
    app: &AppHandle,
    pool: &SqlitePool,
    memory_id: &str,
) -> Result<String, String> {
    use sqlx::Row;

    let attachments_dir = db::get_attachments_dir(app)?;
    crate::vault_locks::ensure_memory_open(pool, memory_id).await?;

    let row = sqlx::query(
        r#"SELECT a.storage_relpath
        FROM memory_attachments ma
        JOIN attachments a ON a.id = ma.attachment_id
        WHERE ma.memory_id = $1
        ORDER BY ma.position ASC, ma.created_at ASC
        LIMIT 1"#,
    )
    .bind(memory_id)
    .fetch_optional(pool)
    .await
    .map_err(|e| format!("Failed to query attachment: {}", e))?;

    let row = row.ok_or_else(|| "No attachment found for memory".to_string())?;
    let storage_relpath: String = row.get("storage_relpath");

    let full_path = attachments_dir.join(&storage_relpath);
    Ok(full_path.to_string_lossy().to_string())
}

/// Returns the path of the pre-generated thumbnail for a memory's primary attachment, if one exists.
pub async fn get_memory_thumb_path(
    app: &AppHandle,
    pool: &SqlitePool,
    memory_id: &str,
) -> Option<String> {
    use sqlx::Row;

    let attachments_dir = db::get_attachments_dir(app).ok()?;

    let row = sqlx::query(
        r#"SELECT at.storage_relpath
        FROM memory_attachments ma
        JOIN attachments a ON a.id = ma.attachment_id
        JOIN attachment_thumbs at ON at.attachment_id = a.id
        WHERE ma.memory_id = $1
          AND NOT EXISTS (SELECT 1 FROM held_attachments h WHERE h.attachment_id = a.id)
        ORDER BY ma.position ASC, ma.created_at ASC
        LIMIT 1"#,
    )
    .bind(memory_id)
    .fetch_optional(pool)
    .await
    .ok()??;

    let storage_relpath: String = row.get("storage_relpath");
    let full_path = attachments_dir.join(&storage_relpath);
    Some(full_path.to_string_lossy().to_string())
}

pub async fn remove_other_producers(
    pool: &SqlitePool,
    memory_id: &str,
    signal_type: SignalType,
    keep_producer: &str,
) -> Result<(), String> {
    sqlx::query(
        "DELETE FROM memory_signals WHERE memory_id = $1 AND signal_type = $2 AND producer != $3",
    )
    .bind(memory_id)
    .bind(signal_type.to_string())
    .bind(keep_producer)
    .execute(pool)
    .await
    .map_err(|e| format!("Failed to remove signals of other producers: {}", e))?;
    Ok(())
}

pub async fn remove_embeddings(pool: &SqlitePool, memory_id: &str) -> Result<(), String> {
    sqlx::query("DELETE FROM memory_signals WHERE memory_id = $1 AND signal_type = 'embedding'")
        .bind(memory_id)
        .execute(pool)
        .await
        .map_err(|e| format!("Failed to remove embeddings: {}", e))?;
    Ok(())
}

pub enum EmbeddingSource {
    Image(String),
    Text(String),
    Nothing,
}

pub async fn embedding_source(
    app: &AppHandle,
    pool: &SqlitePool,
    memory_id: &str,
) -> Result<EmbeddingSource, String> {
    use sqlx::Row;

    crate::vault_locks::ensure_memory_open(pool, memory_id).await?;
    let attachment = sqlx::query(
        r#"SELECT a.mime_type AS mime_type
        FROM memory_attachments ma
        JOIN attachments a ON a.id = ma.attachment_id
        WHERE ma.memory_id = $1
        ORDER BY ma.position ASC, ma.created_at ASC
        LIMIT 1"#,
    )
    .bind(memory_id)
    .fetch_optional(pool)
    .await
    .map_err(|e| format!("Failed to query attachment: {}", e))?;
    if let Some(row) = attachment {
        let mime_type: String = row.get("mime_type");
        if crate::media::is_embeddable_image(&mime_type) {
            return Ok(EmbeddingSource::Image(
                get_memory_file_path(app, pool, memory_id).await?,
            ));
        }
        return Ok(EmbeddingSource::Nothing);
    }
    let note = sqlx::query("SELECT title, body FROM memories WHERE id = $1 AND deleted_at IS NULL")
        .bind(memory_id)
        .fetch_optional(pool)
        .await
        .map_err(|e| format!("Failed to read memory text: {}", e))?;
    let Some(row) = note else {
        return Ok(EmbeddingSource::Nothing);
    };
    let text = crate::media::document_text(
        row.get::<Option<String>, _>("title").as_deref(),
        row.get::<Option<String>, _>("body").as_deref(),
    );
    Ok(if text.is_empty() {
        EmbeddingSource::Nothing
    } else {
        EmbeddingSource::Text(text)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::*;

    async fn signal_producers(pool: &SqlitePool, signal_type: &str) -> Vec<String> {
        sqlx::query_scalar(
            "SELECT producer FROM memory_signals WHERE memory_id = 'm' AND signal_type = $1 ORDER BY producer",
        )
        .bind(signal_type)
        .fetch_all(pool)
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn a_new_reading_replaces_the_readings_of_other_producers_only() {
        let dir = tempfile::tempdir().unwrap();
        let pool = migrated_pool(&dir.path().join("memories.db")).await;
        insert_memory(&pool, "m", None, None).await;
        for producer in ["local:old", "local:new"] {
            insert_signal(
                &pool,
                "m",
                "ocr",
                producer,
                serde_json::json!({ "text": "x" }),
            )
            .await;
        }
        insert_signal(
            &pool,
            "m",
            "caption",
            "local:old",
            serde_json::json!({ "text": "y" }),
        )
        .await;

        remove_other_producers(&pool, "m", SignalType::OCR, "local:new")
            .await
            .unwrap();

        assert_eq!(signal_producers(&pool, "ocr").await, ["local:new"]);
        assert_eq!(signal_producers(&pool, "caption").await, ["local:old"]);
    }

    #[tokio::test]
    async fn removing_embeddings_leaves_other_signals() {
        let dir = tempfile::tempdir().unwrap();
        let pool = migrated_pool(&dir.path().join("memories.db")).await;
        insert_memory(&pool, "m", None, None).await;
        insert_embedding(&pool, "m", "local:a", &[1.0]).await;
        insert_signal(
            &pool,
            "m",
            "ocr",
            "local:b",
            serde_json::json!({ "text": "x" }),
        )
        .await;

        remove_embeddings(&pool, "m").await.unwrap();

        assert!(signal_producers(&pool, "embedding").await.is_empty());
        assert_eq!(signal_producers(&pool, "ocr").await, ["local:b"]);
    }
}
