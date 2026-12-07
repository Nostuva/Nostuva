use sqlx::SqlitePool;
use tauri::AppHandle;

#[tauri::command]
pub async fn set_space_dashboard_visibility(
    app: AppHandle,
    space_id: String,
    hidden: bool,
) -> Result<(), String> {
    let pool = crate::db::get_pool(&app)?;
    set_visibility(&pool, &space_id, hidden)
        .await
        .map_err(|error| {
            log::error!("Could not set dashboard visibility for space [{space_id}]: {error}");
            error
        })
}

pub(crate) async fn set_visibility(
    pool: &SqlitePool,
    space_id: &str,
    hidden: bool,
) -> Result<(), String> {
    let changed = sqlx::query(
        "UPDATE spaces SET hide_from_dashboard = $1,
         updated_at = CAST(unixepoch('subsec') * 1000 AS INTEGER) WHERE id = $2",
    )
    .bind(hidden)
    .bind(space_id)
    .execute(pool)
    .await
    .map_err(|error| error.to_string())?;
    if changed.rows_affected() == 0 {
        return Err("Can't find that ordinary space".into());
    }
    Ok(())
}

#[tauri::command]
pub async fn list_dashboard_hidden_memory_ids(app: AppHandle) -> Result<Vec<String>, String> {
    let pool = crate::db::get_pool(&app)?;
    hidden_memory_ids(&pool).await.map_err(|error| {
        log::error!("Could not load dashboard visibility: {error}");
        error.to_string()
    })
}

pub(crate) async fn hidden_memory_ids(pool: &SqlitePool) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT DISTINCT sm.memory_id FROM effective_space_memories sm
         JOIN spaces s ON s.id = sm.space_id
         JOIN memories m ON m.id = sm.memory_id
         WHERE s.hide_from_dashboard = 1 AND m.deleted_at IS NULL
         ORDER BY sm.memory_id",
    )
    .fetch_all(pool)
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn visibility_persists_and_any_hidden_membership_wins() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("library.db");
        let pool = crate::testing::migrated_pool_with_history(&path).await;
        sqlx::raw_sql("INSERT INTO spaces (id, slug) VALUES ('quiet', 'quiet'), ('visible', 'visible');
            INSERT INTO memories (id, type, is_pinned) VALUES ('shared', 'note', 1), ('hidden-only', 'counter', 0), ('visible-only', 'note', 0), ('unfiled', 'note', 0), ('trashed', 'note', 0);
            INSERT INTO space_memories (space_id, memory_id) VALUES ('quiet', 'shared'), ('visible', 'shared'), ('quiet', 'hidden-only'), ('visible', 'visible-only'), ('quiet', 'trashed');
            UPDATE memories SET deleted_at = 1 WHERE id = 'trashed';")
            .execute(&pool).await.unwrap();
        assert!(hidden_memory_ids(&pool).await.unwrap().is_empty());
        set_visibility(&pool, "quiet", true).await.unwrap();
        assert_eq!(
            hidden_memory_ids(&pool).await.unwrap(),
            ["hidden-only", "shared"]
        );
        let dirty: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sync_resource_versions WHERE resource_kind = 'space' AND resource_id = 'quiet' AND is_dirty = 1").fetch_one(&pool).await.unwrap();
        assert_eq!(dirty, 1);
        let index = crate::vectors::VectorIndex::new();
        let found =
            crate::search::memory_search::search_memories(&pool, &index, &[], None, None, None)
                .await
                .unwrap();
        assert!(found.memories.iter().any(|memory| memory.id == "shared"));
        let scoped = crate::search::memory_search::search_memories(
            &pool,
            &index,
            &[],
            None,
            None,
            Some("quiet"),
        )
        .await
        .unwrap();
        assert_eq!(scoped.memories.len(), 2);
        pool.close().await;
        let reopened = crate::testing::open_pool(&path).await;
        assert_eq!(
            hidden_memory_ids(&reopened).await.unwrap(),
            ["hidden-only", "shared"]
        );
        set_visibility(&reopened, "quiet", false).await.unwrap();
        assert!(hidden_memory_ids(&reopened).await.unwrap().is_empty());
        assert!(set_visibility(&reopened, "protected-or-missing", true)
            .await
            .is_err());
    }
}
