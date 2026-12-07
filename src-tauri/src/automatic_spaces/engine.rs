use super::query::{SavedQuery, SpaceQuery};
use crate::search::memory_search::{hydrate_ids, matching_memory_ids, SemanticQuery};
use serde::Serialize;
use sqlx::{Row, SqlitePool};
use std::collections::BTreeSet;

#[derive(Debug, Serialize)]
pub struct QueryPreview {
    pub query: SpaceQuery,
    pub memory_ids: Vec<String>,
    pub memories: Vec<crate::structs::SearchedMemory>,
    pub joining: Vec<String>,
    pub leaving: Vec<String>,
    pub hand_added: Vec<String>,
    pub found_by_meaning: Vec<String>,
}

pub async fn matches(
    pool: &SqlitePool,
    query: &SpaceQuery,
    semantic: Option<SemanticQuery<'_>>,
    memory_id: Option<&str>,
) -> Result<BTreeSet<String>, String> {
    matching_memory_ids(
        pool,
        &query.blocks,
        &query.pinned_dates,
        query.color.as_deref(),
        semantic,
        memory_id,
    )
    .await
}

pub async fn load(pool: &SqlitePool, space_id: &str) -> Result<SavedQuery, String> {
    let text: Option<String> =
        sqlx::query_scalar("SELECT query_string FROM spaces WHERE id = ? AND is_automatic")
            .bind(space_id)
            .fetch_optional(pool)
            .await
            .map_err(|e| e.to_string())?;
    SavedQuery::read(&text.ok_or("Can't find that automatic space")?)
}

pub async fn members(pool: &SqlitePool, space_id: &str) -> Result<BTreeSet<String>, String> {
    let ids: Vec<String> = sqlx::query_scalar("SELECT sm.memory_id FROM effective_space_memories sm JOIN memories m ON m.id = sm.memory_id WHERE sm.space_id = ? AND m.deleted_at IS NULL")
        .bind(space_id).fetch_all(pool).await.map_err(|e| e.to_string())?;
    Ok(ids.into_iter().collect())
}

pub async fn preview(
    pool: &SqlitePool,
    space_id: &str,
    query: SpaceQuery,
    semantic: Option<SemanticQuery<'_>>,
) -> Result<QueryPreview, String> {
    preview_restoring(pool, space_id, query, semantic, &[]).await
}

pub async fn preview_restoring(
    pool: &SqlitePool,
    space_id: &str,
    query: SpaceQuery,
    semantic: Option<SemanticQuery<'_>>,
    restored: &[String],
) -> Result<QueryPreview, String> {
    load(pool, space_id).await?;
    let before = members(pool, space_id).await?;
    let has_semantic = semantic.is_some();
    let mut after = matches(pool, &query, semantic, None).await?;
    let hand: Vec<String> = sqlx::query_scalar("SELECT sm.memory_id FROM space_memories sm JOIN memories m ON m.id = sm.memory_id WHERE sm.space_id = ? AND m.deleted_at IS NULL")
        .bind(space_id).fetch_all(pool).await.map_err(|e| e.to_string())?;
    let found_by_meaning = if has_semantic {
        let exact = matches(pool, &query, None, None).await?;
        after.difference(&exact).cloned().collect()
    } else {
        Vec::new()
    };
    let hand_added = hand.clone();
    after.extend(hand);
    let removed: Vec<String> =
        sqlx::query_scalar("SELECT memory_id FROM space_memory_removals WHERE space_id = ?")
            .bind(space_id)
            .fetch_all(pool)
            .await
            .map_err(|e| e.to_string())?;
    for id in removed {
        if !restored.contains(&id) {
            after.remove(&id);
        }
    }
    let ids = after.union(&before).cloned().collect();
    let memories = hydrate_ids(pool, ids).await?;
    Ok(QueryPreview {
        memories,
        joining: after.difference(&before).cloned().collect(),
        leaving: before.difference(&after).cloned().collect(),
        memory_ids: after.into_iter().collect(),
        query,
        hand_added,
        found_by_meaning,
    })
}

pub async fn enqueue_space(pool: &SqlitePool, space_id: &str) -> Result<(), String> {
    sqlx::query("INSERT INTO automatic_space_query_queue(space_id) SELECT id FROM spaces WHERE id = ? AND is_automatic ON CONFLICT(space_id) DO UPDATE SET revision = revision + 1")
        .bind(space_id).execute(pool).await.map_err(|e| e.to_string())?;
    Ok(())
}

pub async fn enqueue_all(pool: &SqlitePool) -> Result<(), String> {
    sqlx::query("INSERT INTO automatic_space_query_queue(space_id) SELECT id FROM spaces WHERE is_automatic ON CONFLICT(space_id) DO UPDATE SET revision = revision + 1")
        .execute(pool).await.map_err(|e| e.to_string())?;
    Ok(())
}

pub async fn recompute_space(
    pool: &SqlitePool,
    space_id: &str,
    semantic: Option<SemanticQuery<'_>>,
) -> Result<bool, String> {
    let row = sqlx::query("SELECT s.query_string, q.revision FROM spaces s JOIN automatic_space_query_queue q ON q.space_id = s.id WHERE s.id = ? AND s.is_automatic")
        .bind(space_id).fetch_optional(pool).await.map_err(|e| e.to_string())?;
    let Some(row) = row else { return Ok(false) };
    let text: String = row.get("query_string");
    let revision: i64 = row.get("revision");
    let saved = SavedQuery::read(&text)?;
    let ids = matches(pool, &saved.query, semantic, None).await?;
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|e| e.to_string())?;
    let current: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM spaces s JOIN automatic_space_query_queue q ON q.space_id = s.id WHERE s.id = ? AND s.query_string = ? AND q.revision = ?)")
        .bind(space_id).bind(&text).bind(revision).fetch_one(&mut *tx).await.map_err(|e| e.to_string())?;
    if !current {
        return Ok(false);
    }
    let previous: BTreeSet<String> =
        sqlx::query_scalar("SELECT memory_id FROM automatic_space_matches WHERE space_id = ?")
            .bind(space_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| e.to_string())?
            .into_iter()
            .collect();
    let mut changed = false;
    for id in previous.difference(&ids) {
        changed |=
            sqlx::query("DELETE FROM automatic_space_matches WHERE space_id = ? AND memory_id = ?")
                .bind(space_id)
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(|e| e.to_string())?
                .rows_affected()
                > 0;
    }
    for id in ids.difference(&previous) {
        changed |= sqlx::query("INSERT OR IGNORE INTO automatic_space_matches(space_id, memory_id) SELECT ?, id FROM memories WHERE id = ? AND deleted_at IS NULL")
            .bind(space_id).bind(id).execute(&mut *tx).await.map_err(|e| e.to_string())?.rows_affected() > 0;
    }
    sqlx::query("DELETE FROM automatic_space_query_queue WHERE space_id = ? AND revision = ?")
        .bind(space_id)
        .bind(revision)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    tx.commit().await.map_err(|e| e.to_string())?;
    Ok(changed)
}

pub async fn recompute_memory(
    pool: &SqlitePool,
    memory_id: &str,
    spaces: &[(String, String, Option<Vec<f32>>)],
    model_key: &str,
) -> Result<bool, String> {
    let revision: Option<i64> =
        sqlx::query_scalar("SELECT revision FROM automatic_space_memory_queue WHERE memory_id = ?")
            .bind(memory_id)
            .fetch_optional(pool)
            .await
            .map_err(|e| e.to_string())?;
    let Some(revision) = revision else {
        return Ok(false);
    };
    let mut changes = Vec::new();
    for (id, text, embedding) in spaces {
        let Ok(saved) = SavedQuery::read(text) else {
            continue;
        };
        let semantic = embedding.as_deref().map(|embedding| SemanticQuery {
            model_key,
            embedding,
        });
        changes.push((
            id,
            text,
            matches(pool, &saved.query, semantic, Some(memory_id))
                .await?
                .contains(memory_id),
        ));
    }
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|e| e.to_string())?;
    let removed = sqlx::query(
        "DELETE FROM automatic_space_memory_queue WHERE memory_id = ? AND revision = ?",
    )
    .bind(memory_id)
    .bind(revision)
    .execute(&mut *tx)
    .await
    .map_err(|e| e.to_string())?;
    if removed.rows_affected() == 0 {
        return Ok(false);
    }
    let mut changed = false;
    for (space_id, text, matched) in changes {
        let current: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM spaces WHERE id = ? AND query_string = ?)",
        )
        .bind(space_id)
        .bind(text)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
        if !current {
            continue;
        }
        let result = if matched {
            sqlx::query("INSERT OR IGNORE INTO automatic_space_matches(space_id, memory_id) SELECT ?, id FROM memories WHERE id = ? AND deleted_at IS NULL")
                .bind(space_id).bind(memory_id).execute(&mut *tx).await
        } else {
            sqlx::query("DELETE FROM automatic_space_matches WHERE space_id = ? AND memory_id = ?")
                .bind(space_id).bind(memory_id).execute(&mut *tx).await
        }.map_err(|e| e.to_string())?;
        changed |= result.rows_affected() > 0;
    }

    tx.commit().await.map_err(|e| e.to_string())?;
    Ok(changed)
}
