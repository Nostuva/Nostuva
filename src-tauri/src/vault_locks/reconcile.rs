use sqlx::SqlitePool;

use super::guard::held_inside_memory;
use crate::commands::spaces::protect::Dirs;
use crate::vault_session::Session;
use crate::vault_write::reconcile_session_holds;

pub async fn memories_touching_vault(
    pool: &SqlitePool,
    vault_space_id: &str,
) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar(&format!(
        "SELECT m.id FROM memories m
          WHERE EXISTS (SELECT 1 FROM held_attachments h
                         WHERE h.vault_space_id = $1 AND {})",
        held_inside_memory("h", "m.id")
    ))
    .bind(vault_space_id)
    .fetch_all(pool)
    .await
}

pub async fn repair_plain_files_of_session(
    pool: &SqlitePool,
    dirs: &Dirs,
    session: &Session,
) -> Result<usize, String> {
    reconcile_session_holds(pool, &dirs.attachments, session)
        .await
        .map_err(|e| e.to_string())
}

pub async fn repair_present_plain_files(
    pool: &SqlitePool,
    attachments: &std::path::Path,
) -> Result<usize, String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let rows: Vec<(String, String, String)> = sqlx::query_as("SELECT DISTINCT a.id, a.storage_relpath, a.content_hash FROM held_attachments h JOIN attachments a ON a.id = h.attachment_id").fetch_all(pool).await.map_err(|error| error.to_string())?;
    let mut repaired = 0;
    for (id, relpath, expected) in rows {
        let path = attachments.join(&relpath);
        let hashed_expected = expected.clone();
        let valid = tauri::async_runtime::spawn_blocking(move || {
            let Ok(mut file) = std::fs::File::open(path) else {
                return false;
            };
            let mut hash = Sha256::new();
            let mut buffer = [0u8; 64 * 1024];
            loop {
                match file.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(count) => hash.update(&buffer[..count]),
                    Err(_) => return false,
                }
            }
            hex::encode(hash.finalize()) == hashed_expected
        })
        .await
        .map_err(|error| error.to_string())?;
        if !valid {
            continue;
        }
        let mut tx = pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|error| error.to_string())?;
        let current: Option<(String, String)> =
            sqlx::query_as("SELECT storage_relpath, content_hash FROM attachments WHERE id = $1")
                .bind(&id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(|error| error.to_string())?;
        if current != Some((relpath.clone(), expected)) {
            continue;
        }
        if !super::guard::has_plain_reference(&mut *tx, &id)
            .await
            .map_err(|error| error.to_string())?
        {
            continue;
        }
        sqlx::query("DELETE FROM held_attachments WHERE attachment_id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(|error| error.to_string())?;
        super::hold::forget_scheduled_scrub(&mut tx, &relpath)
            .await
            .map_err(|error| error.to_string())?;
        tx.commit().await.map_err(|error| error.to_string())?;
        repaired += 1;
    }
    Ok(repaired)
}
