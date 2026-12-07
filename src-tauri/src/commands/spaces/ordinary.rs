use sqlx::SqlitePool;
use tauri::AppHandle;

const BACKDROPS: [&str; 6] = ["field", "coast", "library", "kelp", "station", "wagon"];

pub(crate) fn validate_backdrop(backdrop: &str) -> Result<(), String> {
    if BACKDROPS.contains(&backdrop) {
        Ok(())
    } else {
        Err("That scene is not available".into())
    }
}

#[tauri::command]
pub async fn create_space(
    app: AppHandle,
    name: Option<String>,
    memory_ids: Option<Vec<String>>,
    backdrop: Option<String>,
) -> Result<String, String> {
    let pool = crate::db::get_pool(&app)?;
    create(
        &pool,
        name.as_deref(),
        &memory_ids.unwrap_or_default(),
        backdrop.as_deref().unwrap_or("field"),
    )
    .await
}

pub(crate) async fn create(
    pool: &SqlitePool,
    name: Option<&str>,
    memory_ids: &[String],
    backdrop: &str,
) -> Result<String, String> {
    validate_backdrop(backdrop)?;
    let id = uuid::Uuid::new_v4().simple().to_string();
    let name = name.map(str::trim).filter(|name| !name.is_empty());
    let slug = opaque_slug(&id);
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|e| e.to_string())?;
    sqlx::query("INSERT INTO spaces(id, name, slug, backdrop) VALUES (?, ?, ?, ?)")
        .bind(&id)
        .bind(name)
        .bind(slug)
        .bind(backdrop)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    for (position, memory_id) in memory_ids.iter().enumerate() {
        sqlx::query(&format!("INSERT OR IGNORE INTO space_memories(space_id, memory_id, position) SELECT ?, id, ? FROM memories m WHERE id = ? AND deleted_at IS NULL AND NOT {}", crate::vault_locks::memory_shows_held_sql("m.id")))
            .bind(&id).bind(position as i64).bind(memory_id).execute(&mut *tx).await.map_err(|e| e.to_string())?;
    }
    tx.commit().await.map_err(|e| e.to_string())?;
    Ok(id)
}

#[tauri::command]
pub async fn set_space_backdrop(
    app: AppHandle,
    space_id: String,
    backdrop: String,
) -> Result<(), String> {
    validate_backdrop(&backdrop)?;
    let pool = crate::db::get_pool(&app)?;
    let result = sqlx::query("UPDATE spaces SET backdrop = ?, updated_at = CAST(unixepoch('subsec') * 1000 AS INTEGER) WHERE id = ?")
        .bind(backdrop).bind(space_id).execute(&pool).await.map_err(|e| e.to_string())?;
    if result.rows_affected() == 0 {
        return Err("Can't find that space".into());
    }
    Ok(())
}

/// The id behind a `?space=<slug>` scope, without loading the space's members:
/// a scoped search needs only this. A protected space has no row in `spaces`
/// (protecting removes it), so its slug finds nothing.
#[tauri::command]
pub async fn space_id_for_slug(app: AppHandle, slug: String) -> Result<Option<String>, String> {
    let pool = crate::db::get_pool(&app)?;
    id_for_slug(&pool, &slug).await
}

pub(crate) async fn id_for_slug(pool: &SqlitePool, slug: &str) -> Result<Option<String>, String> {
    sqlx::query_scalar("SELECT id FROM spaces WHERE slug = ?")
        .bind(slug)
        .fetch_optional(pool)
        .await
        .map_err(|e| format!("Failed to find the space: {e}"))
}

/// Slugs reach URLs and so the WebView history; they carry no part of the name.
pub(crate) fn opaque_slug(id: &str) -> String {
    format!("space-{}", &id[..8])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_slug_finds_only_its_ordinary_space() {
        let root = tempfile::tempdir().unwrap();
        let pool = crate::testing::migrated_pool(&root.path().join("library.db")).await;
        let id = create(&pool, Some("Coast"), &[], "coast").await.unwrap();
        let slug: String = sqlx::query_scalar("SELECT slug FROM spaces WHERE id = ?")
            .bind(&id)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(id_for_slug(&pool, &slug).await.unwrap(), Some(id));
        assert_eq!(id_for_slug(&pool, "no-such-space").await.unwrap(), None);
    }

    #[tokio::test]
    async fn unnamed_creation_keeps_bulk_memories_and_captures_its_default_backdrop() {
        let root = tempfile::tempdir().unwrap();
        let pool = crate::testing::migrated_pool(&root.path().join("library.db")).await;
        crate::testing::insert_memory(&pool, "note", Some("Coast"), None).await;
        let id = create(&pool, Some("  "), &["note".into(), "gone".into()], "field")
            .await
            .unwrap();
        let row: (Option<String>, String, String) =
            sqlx::query_as("SELECT name, slug, backdrop FROM spaces WHERE id = ?")
                .bind(&id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(row.0, None);
        assert!(row.1.starts_with("space-"));
        assert_eq!(row.2, "field");
        assert_eq!(
            crate::automatic_spaces::engine::members(&pool, &id)
                .await
                .unwrap()
                .into_iter()
                .collect::<Vec<_>>(),
            ["note"]
        );
        let coast = create(&pool, None, &[], "coast").await.unwrap();
        let scene: String = sqlx::query_scalar("SELECT backdrop FROM spaces WHERE id = ?")
            .bind(&coast)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(scene, "coast");
        assert!(create(&pool, None, &[], "moon").await.is_err());
    }

    #[tokio::test]
    async fn a_named_space_keeps_its_name_out_of_the_slug() {
        let root = tempfile::tempdir().unwrap();
        let pool = crate::testing::migrated_pool(&root.path().join("library.db")).await;
        let id = create(&pool, Some("Quorvex Lantis"), &[], "field")
            .await
            .unwrap();
        let slug: String = sqlx::query_scalar("SELECT slug FROM spaces WHERE id = ?")
            .bind(&id)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(slug, format!("space-{}", &id[..8]));
    }
}
