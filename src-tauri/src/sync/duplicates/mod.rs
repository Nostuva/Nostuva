//! Exact duplicates to review after this device first merged a library from another
//! device: the same file, the same note text, the same saved link, or two Spaces with
//! the same name. Merging writes through the ordinary captured tables, so it syncs.
//! Protected memories are never in these tables, so they are never compared.

use std::collections::HashSet;

use serde::Serialize;
use sqlx::{Row, SqlitePool};

use crate::vault_locks::memory_shows_held_sql;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MemoryCopy {
    pub id: String,
    pub memory_type: String,
    pub label: String,
    pub created_at: i64,
    /// Hex key of the device that first saved it, when its versions say.
    pub origin_device: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MemoryPair {
    /// "file", "note" or "link".
    pub kind: &'static str,
    pub keep: MemoryCopy,
    pub other: MemoryCopy,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SpaceCopy {
    pub id: String,
    pub name: String,
    pub slug: String,
    pub memory_count: i64,
    pub origin_device: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SpacePair {
    pub keep: SpaceCopy,
    pub other: SpaceCopy,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateReview {
    pub pending: bool,
    pub memories: Vec<MemoryPair>,
    pub spaces: Vec<SpacePair>,
}

const NOTE_TEXT: &str = "(SELECT f.body FROM memories_fts f
     WHERE f.rowid = (SELECT k.fts_rowid FROM memory_fts_keys k WHERE k.memory_id = m.id))";
const FILE_HASHES: &str = "(SELECT group_concat(content_hash, ',') FROM
     (SELECT a.content_hash FROM memory_attachments ma
        JOIN attachments a ON a.id = ma.attachment_id
       WHERE ma.memory_id = m.id ORDER BY a.content_hash))";
const TASK_ITEMS: &str = "(SELECT group_concat(item, char(2)) FROM
     (SELECT COALESCE(t.text, '') || char(1) || t.state AS item FROM memory_task_items t
       WHERE t.memory_id = m.id AND t.deleted_at IS NULL ORDER BY t.position, t.id))";
const FIRST_FILE_NAME: &str = "(SELECT a.original_name FROM memory_attachments ma
     JOIN attachments a ON a.id = ma.attachment_id WHERE ma.memory_id = m.id
     ORDER BY ma.position, a.content_hash LIMIT 1)";

fn origin_device_sql(kind: &str, id: &str) -> String {
    format!(
        "(SELECT v.origin_device FROM sync_versions v
           WHERE v.resource_kind = '{kind}' AND v.resource_id = {id}
             AND NOT EXISTS (SELECT 1 FROM sync_version_parents p WHERE p.version_id = v.version_id)
           ORDER BY v.created_at LIMIT 1)"
    )
}

/// Lists the duplicates while a review is pending; closes the review when none are left.
pub async fn review(pool: &SqlitePool) -> Result<DuplicateReview, String> {
    if !pending(pool).await? {
        return Ok(DuplicateReview::default());
    }
    let review = DuplicateReview {
        pending: true,
        memories: memory_pairs(pool).await?,
        spaces: space_pairs(pool).await?,
    };
    if review.memories.is_empty() && review.spaces.is_empty() {
        finish(pool).await?;
        return Ok(DuplicateReview::default());
    }
    Ok(review)
}

pub async fn pending(pool: &SqlitePool) -> Result<bool, String> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM sync_device_merges WHERE review_state = 'pending')",
    )
    .fetch_one(pool)
    .await
    .map_err(|e| e.to_string())
}

pub async fn finish(pool: &SqlitePool) -> Result<(), String> {
    sqlx::query(
        "UPDATE sync_device_merges SET review_state = 'done' WHERE review_state = 'pending'",
    )
    .execute(pool)
    .await
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub async fn memory_pairs(pool: &SqlitePool) -> Result<Vec<MemoryPair>, String> {
    let open = format!(
        "m.deleted_at IS NULL AND NOT {}",
        memory_shows_held_sql("m.id")
    );
    let label = format!(
        "COALESCE(NULLIF(trim(m.title), ''), NULLIF(substr(trim({NOTE_TEXT}), 1, 80), ''),
                  NULLIF(m.source_url, ''), {FIRST_FILE_NAME}, '')"
    );
    // Only these types are their file; a note or link holding a file is more than it.
    let file_key = format!(
        "CASE WHEN m.type IN ('image', 'video', 'file', 'voice')
         THEN m.type || char(0) || {FILE_HASHES} END"
    );
    // A link or note is named by what it is before the files it may carry.
    let kinds: [(&'static str, String); 3] = [
        (
            "link",
            "CASE WHEN m.type = 'link' THEN NULLIF(m.source_url, '') END".into(),
        ),
        (
            "note",
            format!(
                "CASE WHEN m.type = 'note' AND trim(COALESCE({NOTE_TEXT}, '')) <> ''
                 THEN COALESCE(m.title, '') || char(0) || {NOTE_TEXT}
                      || char(0) || COALESCE({FILE_HASHES}, '')
                      || char(0) || COALESCE({TASK_ITEMS}, '') END"
            ),
        ),
        ("file", file_key),
    ];
    let origin = origin_device_sql("memory", "keyed.id");
    let mut pairs = Vec::new();
    let mut seen = HashSet::new();
    for (kind, key) in kinds {
        let sql = format!(
            "WITH keyed AS (SELECT m.id, m.type, {label} AS label, m.created_at, {key} AS dup_key
                              FROM memories m WHERE {open})
             SELECT id, type, label, created_at, dup_key, {origin} AS origin_device FROM keyed
              WHERE dup_key IS NOT NULL
                AND dup_key IN (SELECT dup_key FROM keyed WHERE dup_key IS NOT NULL
                                 GROUP BY dup_key HAVING count(*) > 1)
              ORDER BY dup_key, created_at, id"
        );
        let rows = sqlx::query(&sql)
            .fetch_all(pool)
            .await
            .map_err(|e| e.to_string())?;
        let mut first: Option<(String, MemoryCopy)> = None;
        for row in rows {
            let copy = MemoryCopy {
                id: row.get("id"),
                memory_type: row.get("type"),
                label: row.get("label"),
                created_at: row.get("created_at"),
                origin_device: row.get("origin_device"),
            };
            let dup_key: String = row.get("dup_key");
            match &first {
                Some((key, keep)) if *key == dup_key => {
                    if seen.insert(copy.id.clone()) {
                        pairs.push(MemoryPair {
                            kind,
                            keep: keep.clone(),
                            other: copy,
                        });
                    }
                }
                _ => {
                    seen.insert(copy.id.clone());
                    first = Some((dup_key, copy));
                }
            }
        }
    }
    Ok(pairs)
}

pub async fn space_pairs(pool: &SqlitePool) -> Result<Vec<SpacePair>, String> {
    let origin = origin_device_sql("space", "s.id");
    let rows = sqlx::query(&format!(
        "WITH named AS (
           SELECT s.id, s.name, s.slug, s.created_at, lower(trim(s.name)) AS name_key,
                  {origin} AS origin_device,
                  (SELECT count(*) FROM effective_space_memories sm JOIN memories m ON m.id = sm.memory_id
                    WHERE sm.space_id = s.id AND m.deleted_at IS NULL) AS memory_count
             FROM spaces s
            WHERE NOT s.is_automatic AND trim(COALESCE(s.name, '')) <> ''
              AND s.id NOT IN (SELECT space_id FROM vault_spaces))
         SELECT * FROM named
          WHERE name_key IN (SELECT name_key FROM named GROUP BY name_key HAVING count(*) > 1)
          ORDER BY name_key, created_at, id"
    ))
    .fetch_all(pool)
    .await
    .map_err(|e| e.to_string())?;
    let mut pairs = Vec::new();
    let mut first: Option<(String, SpaceCopy)> = None;
    for row in rows {
        let copy = SpaceCopy {
            id: row.get("id"),
            name: row.get("name"),
            slug: row.get("slug"),
            memory_count: row.get("memory_count"),
            origin_device: row.get("origin_device"),
        };
        let key: String = row.get("name_key");
        match &first {
            Some((first_key, keep)) if *first_key == key => pairs.push(SpacePair {
                keep: keep.clone(),
                other: copy,
            }),
            _ => first = Some((key, copy)),
        }
    }
    Ok(pairs)
}

/// Gives `keep` the tags, Spaces, pin and any missing title or description of `other`, and
/// moves `other` to Trash in the same transaction. Returns the tag names `keep` gained, for their
/// frontend side effects.
pub async fn combine_into(
    pool: &SqlitePool,
    keep: &str,
    other: &str,
    now_ms: i64,
) -> Result<Vec<String>, String> {
    if keep == other {
        return Err("Choose two different memories".into());
    }
    let open_sql = format!(
        "SELECT count(*) FROM memories m WHERE m.id IN ($1, $2) AND m.deleted_at IS NULL AND NOT {}",
        memory_shows_held_sql("m.id")
    );
    let open: i64 = sqlx::query_scalar(&open_sql)
        .bind(keep)
        .bind(other)
        .fetch_one(pool)
        .await
        .map_err(|e| e.to_string())?;
    if open != 2 {
        return Err("One of these memories is no longer in your library".into());
    }
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    sqlx::query(
        "UPDATE memory_tags AS k
            SET added_by = 'user', confidence = NULL, source = NULL,
                explicit = max(k.explicit, o.explicit)
           FROM memory_tags AS o
          WHERE k.memory_id = $1 AND k.added_by = 'auto'
            AND o.memory_id = $2 AND o.tag_key = k.tag_key AND o.added_by = 'user'",
    )
    .bind(keep)
    .bind(other)
    .execute(&mut *tx)
    .await
    .map_err(|e| format!("Failed to combine tags: {e}"))?;
    // An automatic tag the person removed from `keep` stays removed.
    let gained: Vec<String> = sqlx::query_scalar(
        "INSERT INTO memory_tags (memory_id, tag_name, tag_key, added_by, explicit, confidence, source)
         SELECT $1, t.tag_name, t.tag_key, t.added_by, t.explicit, t.confidence, t.source
           FROM memory_tags t
          WHERE t.memory_id = $2
            AND NOT EXISTS (SELECT 1 FROM memory_tags k WHERE k.memory_id = $1 AND k.tag_key = t.tag_key)
            AND NOT (t.added_by = 'auto' AND EXISTS (SELECT 1 FROM memory_removed_tags r
                                                      WHERE r.memory_id = $1 AND r.tag_key = t.tag_key))
         RETURNING tag_name",
    )
    .bind(keep)
    .bind(other)
    .fetch_all(&mut *tx)
    .await
    .map_err(|e| format!("Failed to combine tags: {e}"))?;
    sqlx::query(
        "INSERT OR IGNORE INTO space_memories (space_id, memory_id, position, added_at)
         SELECT space_id, $1, position, added_at FROM space_memories WHERE memory_id = $2",
    )
    .bind(keep)
    .bind(other)
    .execute(&mut *tx)
    .await
    .map_err(|e| format!("Failed to combine Spaces: {e}"))?;
    sqlx::query(
        "INSERT OR IGNORE INTO space_memory_layouts (space_id, memory_id, x, y, is_pinned, updated_at)
         SELECT space_id, $1, x, y, is_pinned, updated_at FROM space_memory_layouts WHERE memory_id = $2",
    )
    .bind(keep)
    .bind(other)
    .execute(&mut *tx)
    .await
    .map_err(|e| format!("Failed to combine Space layouts: {e}"))?;
    sqlx::query(
        "UPDATE memories AS k
            SET is_pinned = max(k.is_pinned, o.is_pinned),
                title = CASE WHEN trim(COALESCE(k.title, '')) = '' THEN o.title ELSE k.title END,
                description = CASE WHEN trim(COALESCE(k.description, '')) = ''
                                   THEN o.description ELSE k.description END,
                updated_at = $3
           FROM memories AS o
          WHERE k.id = $1 AND o.id = $2
            AND (k.is_pinned < o.is_pinned
                 OR (trim(COALESCE(k.title, '')) = '' AND trim(COALESCE(o.title, '')) <> '')
                 OR (trim(COALESCE(k.description, '')) = '' AND trim(COALESCE(o.description, '')) <> ''))",
    )
    .bind(keep)
    .bind(other)
    .bind(now_ms)
    .execute(&mut *tx)
    .await
    .map_err(|e| format!("Failed to combine the memories: {e}"))?;
    sqlx::query("UPDATE memories SET deleted_at = $2 WHERE id = $1 AND deleted_at IS NULL")
        .bind(other)
        .bind(now_ms)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("Failed to move the other copy to Trash: {e}"))?;
    tx.commit().await.map_err(|e| e.to_string())?;
    Ok(gained)
}

/// Moves the memories, layouts and locked tags of `other` into `keep` and deletes `other`.
pub async fn merge_spaces(pool: &SqlitePool, keep: &str, other: &str) -> Result<(), String> {
    if keep == other {
        return Err("Choose two different Spaces".into());
    }
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    let ordinary: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM spaces WHERE id IN ($1, $2) AND NOT is_automatic
            AND id NOT IN (SELECT space_id FROM vault_spaces)",
    )
    .bind(keep)
    .bind(other)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| e.to_string())?;
    if ordinary != 2 {
        return Err("One of these Spaces can't be merged".into());
    }
    let moves = [
        (
            "the memories",
            "INSERT OR IGNORE INTO space_memories (space_id, memory_id, position, added_at)
             SELECT $1, memory_id,
                    CASE WHEN position IS NULL THEN NULL
                         ELSE (SELECT COALESCE(max(position), -1) FROM space_memories WHERE space_id = $1)
                              + row_number() OVER (ORDER BY position, added_at, memory_id) END,
                    added_at
               FROM space_memories WHERE space_id = $2
              ORDER BY position, added_at, memory_id",
        ),
        (
            "the layout",
            "INSERT OR IGNORE INTO space_memory_layouts (space_id, memory_id, x, y, is_pinned, updated_at)
             SELECT $1, memory_id, x, y, is_pinned, updated_at FROM space_memory_layouts WHERE space_id = $2",
        ),
        (
            "the locked tags",
            "INSERT OR IGNORE INTO space_locked_tags (space_id, tag_name, tag_key)
             SELECT $1, tag_name, tag_key FROM space_locked_tags WHERE space_id = $2",
        ),
    ];
    for (what, sql) in moves {
        sqlx::query(sql)
            .bind(keep)
            .bind(other)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("Failed to move {what}: {e}"))?;
    }
    sqlx::query("DELETE FROM spaces WHERE id = $1")
        .bind(other)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("Failed to delete the Space: {e}"))?;
    tx.commit().await.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests;
