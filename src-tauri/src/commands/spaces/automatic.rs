use crate::automatic_spaces::{
    engine,
    query::{SavedQuery, SpaceQuery},
    runtime,
};
use crate::media::embeddings::EMBEDDING_MODEL_KEY;
use crate::search::memory_search::SemanticQuery;
use chrono::Local;
use serde::Serialize;
use sqlx::{Row, SqlitePool};
use tauri::{AppHandle, Emitter};

#[derive(Debug, Serialize)]
pub struct AutomaticSpaceSummary {
    pub space_id: String,
    pub slug: String,
    pub query: SpaceQuery,
    pub memory_count: usize,
}

#[tauri::command]
pub async fn save_search_as_space(
    app: AppHandle,
    name: Option<String>,
    query: SpaceQuery,
) -> Result<AutomaticSpaceSummary, String> {
    let pool = crate::db::get_pool(&app)?;
    let query = query.pin(&Local::now())?;
    let (space_id, slug) = save(&pool, name, query.clone()).await?;
    runtime::wake(&app);
    runtime::flush(&app).await?;
    Ok(AutomaticSpaceSummary {
        memory_count: engine::members(&pool, &space_id).await?.len(),
        space_id,
        slug,
        query,
    })
}

pub(crate) async fn save(
    pool: &SqlitePool,
    name: Option<String>,
    query: SpaceQuery,
) -> Result<(String, String), String> {
    let id = uuid::Uuid::new_v4().simple().to_string();
    let explicitly_unnamed = name.as_ref().is_some_and(|name| name.trim().is_empty());
    let name = match name {
        Some(name) => name,
        None => crate::search::blocks::blocks_text(&query.blocks)?,
    };
    let name = if name.is_empty() && !explicitly_unnamed {
        query
            .color
            .clone()
            .unwrap_or_else(|| "Automatic space".into())
    } else {
        name
    };
    let slug = super::ordinary::opaque_slug(&id);
    sqlx::query("INSERT INTO spaces(id, name, slug, query_string) VALUES (?, ?, ?, ?)")
        .bind(&id)
        .bind(if explicitly_unnamed {
            None
        } else {
            Some(name.trim())
        })
        .bind(&slug)
        .bind(SavedQuery::new(query).encode()?)
        .execute(pool)
        .await
        .map_err(|e| e.to_string())?;
    Ok((id, slug))
}

#[tauri::command]
pub async fn preview_space_query(
    app: AppHandle,
    space_id: String,
    query: SpaceQuery,
    restored_memory_ids: Option<Vec<String>>,
) -> Result<engine::QueryPreview, String> {
    runtime::wake(&app);
    runtime::flush(&app).await?;
    let pool = crate::db::get_pool(&app)?;
    let query = query.pin(&Local::now())?;
    let embedding = runtime::query_embedding(&app, &query).await?;
    let semantic = embedding.as_deref().map(|embedding| SemanticQuery {
        model_key: EMBEDDING_MODEL_KEY,
        embedding,
    });
    engine::preview_restoring(
        &pool,
        &space_id,
        query,
        semantic,
        &restored_memory_ids.unwrap_or_default(),
    )
    .await
}

#[tauri::command]
pub async fn update_space_query(
    app: AppHandle,
    space_id: String,
    query: SpaceQuery,
    restored_memory_ids: Option<Vec<String>>,
) -> Result<SpaceQuery, String> {
    let pool = crate::db::get_pool(&app)?;
    let query = query.pin(&Local::now())?;
    update_restoring(
        &pool,
        &space_id,
        query.clone(),
        &restored_memory_ids.unwrap_or_default(),
    )
    .await?;
    runtime::wake(&app);
    runtime::flush(&app).await?;
    Ok(query)
}

pub(crate) async fn update(
    pool: &SqlitePool,
    space_id: &str,
    query: SpaceQuery,
) -> Result<(), String> {
    update_restoring(pool, space_id, query, &[]).await
}

pub(crate) async fn update_restoring(
    pool: &SqlitePool,
    space_id: &str,
    query: SpaceQuery,
    restored: &[String],
) -> Result<(), String> {
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|e| e.to_string())?;
    let text: Option<String> =
        sqlx::query_scalar("SELECT query_string FROM spaces WHERE id = ? AND is_automatic")
            .bind(space_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
    let mut saved = SavedQuery::read(&text.ok_or("Can't find that automatic space")?)?;
    saved.query = query;
    sqlx::query("UPDATE spaces SET query_string = ?, updated_at = CAST(unixepoch('subsec') * 1000 AS INTEGER) WHERE id = ?")
        .bind(saved.encode()?).bind(space_id).execute(&mut *tx).await.map_err(|e| e.to_string())?;
    for id in restored {
        sqlx::query("DELETE FROM space_memory_removals WHERE space_id = ? AND memory_id = ?")
            .bind(space_id)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
    }
    tx.commit().await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn add_space_memories_by_hand(
    app: AppHandle,
    space_id: String,
    memory_ids: Vec<String>,
) -> Result<(), String> {
    let pool = crate::db::get_pool(&app)?;
    hand_edit(&pool, &space_id, &memory_ids, HandEdit::Add).await?;
    runtime::wake(&app);
    runtime::flush(&app).await?;
    let _ = app.emit("spaces:membership-changed", ());
    Ok(())
}

#[tauri::command]
pub async fn remove_space_memories_by_hand(
    app: AppHandle,
    space_id: String,
    memory_ids: Vec<String>,
) -> Result<(), String> {
    let pool = crate::db::get_pool(&app)?;
    hand_edit(&pool, &space_id, &memory_ids, HandEdit::Remove).await?;
    runtime::wake(&app);
    let _ = app.emit("spaces:membership-changed", ());
    Ok(())
}

#[derive(Clone, Copy)]
pub(crate) enum HandEdit {
    Add,
    Remove,
    Restore,
}

pub(crate) async fn hand_edit(
    pool: &SqlitePool,
    space_id: &str,
    ids: &[String],
    edit: HandEdit,
) -> Result<(), String> {
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|e| e.to_string())?;
    hand_edit_in(&mut tx, space_id, ids, edit).await?;
    tx.commit().await.map_err(|e| e.to_string())
}

pub(crate) async fn hand_edit_in(
    tx: &mut sqlx::SqliteConnection,
    space_id: &str,
    ids: &[String],
    edit: HandEdit,
) -> Result<(), String> {
    let row = sqlx::query("SELECT query_string, is_automatic FROM spaces WHERE id = ?")
        .bind(space_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| e.to_string())?
        .ok_or("Can't find that space")?;
    let automatic: bool = row.get("is_automatic");
    if matches!(edit, HandEdit::Restore) && !automatic {
        return Err("That space is not automatic".into());
    }
    for id in ids {
        if matches!(edit, HandEdit::Add) {
            let active: bool = sqlx::query_scalar(&format!("SELECT EXISTS(SELECT 1 FROM memories m WHERE m.id = ? AND m.deleted_at IS NULL AND NOT {})", crate::vault_locks::memory_shows_held_sql("m.id")))
                .bind(id).fetch_one(&mut *tx).await.map_err(|e| e.to_string())?;
            if !active {
                continue;
            }
            sqlx::query("INSERT OR IGNORE INTO space_memories(space_id, memory_id, position) SELECT ?, ?, COALESCE(MAX(position), -1) + 1 FROM space_memories WHERE space_id = ?")
                .bind(space_id).bind(id).bind(space_id).execute(&mut *tx).await.map_err(|e| e.to_string())?;
        } else if matches!(edit, HandEdit::Remove) && !automatic {
            sqlx::query("DELETE FROM space_memories WHERE space_id = ? AND memory_id = ?")
                .bind(space_id)
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;
        }
        if automatic {
            if matches!(edit, HandEdit::Remove) {
                sqlx::query("INSERT INTO space_memory_removals(space_id, memory_id) VALUES (?, ?) ON CONFLICT(space_id, memory_id) DO NOTHING")
                    .bind(space_id).bind(id).execute(&mut *tx).await.map_err(|e| e.to_string())?;
            } else {
                sqlx::query(
                    "DELETE FROM space_memory_removals WHERE space_id = ? AND memory_id = ?",
                )
                .bind(space_id)
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;
            }
        }
    }

    if !automatic {
        sqlx::query("UPDATE spaces SET updated_at = CAST(unixepoch('subsec') * 1000 AS INTEGER) WHERE id = ?")
            .bind(space_id).execute(&mut *tx).await.map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[derive(Debug, Serialize)]
pub struct RemovedSpaceMemory {
    pub memory_id: String,
    pub title: Option<String>,
    pub memory_type: Option<String>,
    pub available: bool,
}

#[tauri::command]
pub async fn list_removed_space_memories(
    app: AppHandle,
    space_id: String,
) -> Result<Vec<RemovedSpaceMemory>, String> {
    let pool = crate::db::get_pool(&app)?;
    engine::load(&pool, &space_id).await?;
    let ids: Vec<String> = sqlx::query_scalar("SELECT memory_id FROM space_memory_removals WHERE space_id = ? ORDER BY removed_at, memory_id")
        .bind(&space_id).fetch_all(&pool).await.map_err(|e| e.to_string())?;
    let mut removed = Vec::new();
    for id in ids {
        let row = sqlx::query(&format!("SELECT m.title, m.type FROM memories m WHERE m.id = ? AND m.deleted_at IS NULL AND NOT {}", crate::vault_locks::memory_shows_held_sql("m.id")))
            .bind(&id).fetch_optional(&pool).await.map_err(|e| e.to_string())?;
        removed.push(RemovedSpaceMemory {
            memory_id: id,
            available: row.is_some(),
            title: row.as_ref().and_then(|r| r.get("title")),
            memory_type: row.as_ref().map(|r| r.get("type")),
        });
    }
    Ok(removed)
}

#[tauri::command]
pub async fn restore_removed_space_memory(
    app: AppHandle,
    space_id: String,
    memory_id: String,
) -> Result<(), String> {
    let pool = crate::db::get_pool(&app)?;
    hand_edit(&pool, &space_id, &[memory_id.clone()], HandEdit::Restore).await?;
    sqlx::query("INSERT INTO automatic_space_memory_queue(memory_id) VALUES (?) ON CONFLICT(memory_id) DO UPDATE SET revision = revision + 1")
        .bind(memory_id).execute(&pool).await.map_err(|e| e.to_string())?;
    runtime::wake(&app);
    runtime::flush(&app).await?;
    let _ = app.emit("spaces:membership-changed", ());
    Ok(())
}

#[tauri::command]
pub async fn refresh_automatic_spaces(app: AppHandle) -> Result<(), String> {
    runtime::flush(&app).await
}
