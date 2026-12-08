use std::fs;
use std::path::{Component, Path};
use std::time::Duration;

use sqlx::SqlitePool;

use super::error::{ProtectError, ProtectResult};
use super::{Dirs, Fault, Stage};
use crate::vault_files;

const CHECKPOINT_ATTEMPTS: usize = 40;
const CHECKPOINT_PAUSE: Duration = Duration::from_millis(100);

pub async fn recover(pool: &SqlitePool, dirs: &Dirs) -> ProtectResult<()> {
    recover_observed(pool, dirs, &|_| {}).await
}

pub async fn recover_observed(
    pool: &SqlitePool,
    dirs: &Dirs,
    fault: Fault<'_>,
) -> ProtectResult<()> {
    settle_staged_objects(pool, dirs).await?;
    crate::vault_write::recover_restores(pool, &dirs.attachments).await;
    if let Err(error) =
        crate::vault_locks::repair_present_plain_files(pool, &dirs.attachments).await
    {
        log::warn!("[vault_repair] existing plain files could not be reconciled: {error}");
    }
    if unfinished_work_exists(pool).await? {
        finish_pending(pool, dirs, fault).await?;
    }
    Ok(())
}

async fn unfinished_work_exists(pool: &SqlitePool) -> ProtectResult<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM vault_conversions WHERE stage <> 'complete')
             OR EXISTS (SELECT 1 FROM vault_conversion_scrub)",
    )
    .fetch_one(pool)
    .await?)
}

async fn settle_staged_objects(pool: &SqlitePool, dirs: &Dirs) -> ProtectResult<()> {
    place_restored_files(pool, dirs).await?;
    for object_id in vault_files::staged_object_ids(&dirs.attachments)? {
        let known: Option<i64> =
            sqlx::query_scalar("SELECT 1 FROM vault_objects WHERE object_id = $1")
                .bind(&object_id)
                .fetch_optional(pool)
                .await?;
        if known.is_some() {
            vault_files::publish_staged(&dirs.attachments, &object_id)?;
        } else {
            fs::remove_file(vault_files::staged_path(&dirs.attachments, &object_id)?)?;
        }
    }
    Ok(())
}

pub async fn finish_pending(pool: &SqlitePool, dirs: &Dirs, fault: Fault<'_>) -> ProtectResult<()> {
    settle_staged_objects(pool, dirs).await?;
    scrub_plaintext_files(pool, dirs).await?;
    fault(Stage::FilesScrubbed);
    rebuild_search_index(pool).await?;
    fault(Stage::SearchIndexRebuilt);
    sqlx::query("VACUUM").execute(pool).await?;
    fault(Stage::Vacuumed);
    empty_write_ahead_log(pool).await?;
    sqlx::query("UPDATE vault_conversions SET stage = 'complete' WHERE stage <> 'complete'")
        .execute(pool)
        .await?;
    empty_write_ahead_log(pool).await?;
    Ok(())
}

async fn scrub_plaintext_files(pool: &SqlitePool, dirs: &Dirs) -> ProtectResult<()> {
    let targets: Vec<(String, String)> =
        sqlx::query_as("SELECT kind, target FROM vault_conversion_scrub")
            .fetch_all(pool)
            .await?;
    for (kind, target) in targets {
        match kind.as_str() {
            "file" => {
                require_relative(&target)?;
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
                let rows: Vec<(String, bool)> = sqlx::query_as("SELECT a.id, EXISTS (SELECT 1 FROM held_attachments h WHERE h.attachment_id = a.id) FROM attachments a LEFT JOIN attachment_thumbs t ON t.attachment_id = a.id WHERE a.storage_relpath = $1 OR t.storage_relpath = $1").bind(&target).fetch_all(&mut *tx).await?;
                let mut retained = false;
                for (id, held) in rows {
                    if !held || crate::vault_locks::has_plain_reference(&mut *tx, &id).await? {
                        retained = true;
                        break;
                    }
                }
                if !retained && !crate::sync::snapshots::holds::path_is_held(&mut *tx, &target).await? {
                    vault_files::remove_file_and_empty_parents(&dirs.attachments, &target)?;
                }
                sqlx::query("DELETE FROM vault_conversion_scrub WHERE kind = $1 AND target = $2")
                    .bind(&kind)
                    .bind(&target)
                    .execute(&mut *tx)
                    .await?;
                tx.commit().await?;
                continue;
            }
            "opened_copy" => remove_opened_copy(dirs, &target)?,
            "image_caches" if crate::sync::snapshots::holds::is_held(pool, &target).await? => {}
            "image_caches" => {
                let root = dirs.attachments.clone();
                let hash = target.clone();
                tokio::task::spawn_blocking(move || crate::media::derived::discard(&root, &hash))
                    .await
                    .map_err(|e| ProtectError::Files(e.to_string()))?;
            }
            _ => {}
        }
        sqlx::query("DELETE FROM vault_conversion_scrub WHERE kind = $1 AND target = $2")
            .bind(&kind)
            .bind(&target)
            .execute(pool)
            .await?;
    }
    Ok(())
}

fn remove_opened_copy(dirs: &Dirs, attachment_id: &str) -> ProtectResult<()> {
    let Some(root) = &dirs.opened_copies else {
        return Ok(());
    };
    require_relative(attachment_id)?;
    match fs::remove_dir_all(root.join(attachment_id)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

async fn rebuild_search_index(pool: &SqlitePool) -> ProtectResult<()> {
    sqlx::query("INSERT INTO memories_fts (memories_fts) VALUES ('rebuild')")
        .execute(pool)
        .await?;
    sqlx::query("INSERT INTO memories_fts (memories_fts) VALUES ('optimize')")
        .execute(pool)
        .await?;
    Ok(())
}

async fn empty_write_ahead_log(pool: &SqlitePool) -> ProtectResult<()> {
    for _ in 0..CHECKPOINT_ATTEMPTS {
        let (busy, _, _): (i64, i64, i64) = sqlx::query_as("PRAGMA wal_checkpoint(TRUNCATE)")
            .fetch_one(pool)
            .await?;
        if busy == 0 {
            return Ok(());
        }
        tokio::time::sleep(CHECKPOINT_PAUSE).await;
    }
    Err(ProtectError::CheckpointIncomplete)
}

fn require_relative(target: &str) -> ProtectResult<()> {
    let clean = !target.is_empty()
        && Path::new(target)
            .components()
            .all(|part| matches!(part, Component::Normal(_)));
    if clean {
        Ok(())
    } else {
        Err(ProtectError::Files(format!(
            "refusing to scrub the unsafe path {target:?}"
        )))
    }
}

async fn place_restored_files(pool: &SqlitePool, dirs: &Dirs) -> ProtectResult<()> {
    for attachment_id in vault_files::restore_thumb_candidates(&dirs.attachments)? {
        let relpath: Option<String> = sqlx::query_scalar(
            "SELECT t.storage_relpath FROM attachment_thumbs t WHERE t.attachment_id = $1
             AND NOT EXISTS (SELECT 1 FROM held_attachments h WHERE h.attachment_id = t.attachment_id)",
        )
        .bind(&attachment_id)
        .fetch_optional(pool)
        .await?;
        match relpath {
            Some(relpath) => {
                require_relative(&relpath)?;
                vault_files::place_restored_thumb(&dirs.attachments, &attachment_id, &relpath)?;
            }
            None => fs::remove_file(vault_files::restore_thumb_path(
                &dirs.attachments,
                &attachment_id,
            )?)?,
        }
    }
    for attachment_id in vault_files::restore_candidates(&dirs.attachments)? {
        // A committed release deletes every hold row with it, so a staged copy whose file is still held belongs to a transaction that never committed.
        let relpath: Option<String> = sqlx::query_scalar(
            "SELECT storage_relpath FROM attachments a WHERE id = $1
             AND NOT EXISTS (SELECT 1 FROM held_attachments h WHERE h.attachment_id = a.id)",
        )
        .bind(&attachment_id)
        .fetch_optional(pool)
        .await?;
        match relpath {
            Some(relpath) => {
                require_relative(&relpath)?;
                vault_files::place_restored(&dirs.attachments, &attachment_id, &relpath)?;
            }
            None => fs::remove_file(vault_files::restore_path(
                &dirs.attachments,
                &attachment_id,
            )?)?,
        }
    }
    Ok(())
}
