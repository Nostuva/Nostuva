use std::io::Write;
use std::path::Path;

use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use tauri::AppHandle;

use crate::aggregate::{apply_memory_aggregate, read_memory_aggregate, Package};
use crate::commands::spaces::protect::command::{dirs_for, local_device_id};
use crate::db;
use crate::pdf_annotations::{hash, layer_file, revision, update_aggregate, PdfAnnotationLayer};
use crate::storage_paths::attachment_relpath;
use crate::vault_session::{MediaContext, SessionEpoch, Sessions, SESSIONS};
use crate::vault_write::WriteContext;

mod original;
pub(crate) use original::{read_original_chunk, verify_original};
pub use original::{PdfOriginalCheck, PdfOriginalChunk};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PdfAnnotationTarget {
    pub memory_id: String,
    pub original_content_hash: String,
    pub space_id: Option<String>,
    pub epoch: Option<u64>,
}

#[derive(Debug, Serialize)]
pub struct PdfAnnotationState {
    pub revision: Option<String>,
    pub layer: Option<PdfAnnotationLayer>,
}

#[tauri::command]
pub async fn read_pdf_original_chunk(
    app: AppHandle,
    target: PdfAnnotationTarget,
    offset: u64,
    len: u32,
) -> Result<PdfOriginalChunk, String> {
    let pool = db::get_pool(&app)?;
    let dir = db::get_attachments_dir(&app)?;
    read_original_chunk(&pool, &dir, &SESSIONS, &target, offset, len).await
}

#[tauri::command]
pub async fn verify_pdf_original(
    app: AppHandle,
    target: PdfAnnotationTarget,
) -> Result<PdfOriginalCheck, String> {
    let pool = db::get_pool(&app)?;
    let dir = db::get_attachments_dir(&app)?;
    verify_original(&pool, &dir, &SESSIONS, &target).await
}

#[tauri::command]
pub async fn load_pdf_annotation_layer(
    app: AppHandle,
    target: PdfAnnotationTarget,
) -> Result<PdfAnnotationState, String> {
    let pool = db::get_pool(&app)?;
    let dir = db::get_attachments_dir(&app)?;
    load_layer(&pool, &dir, &SESSIONS, &target).await
}

pub(crate) async fn load_layer(
    pool: &SqlitePool,
    dir: &Path,
    sessions: &Sessions,
    target: &PdfAnnotationTarget,
) -> Result<PdfAnnotationState, String> {
    let (revision, bytes) = if let Some(space) = &target.space_id {
        let session = sessions
            .get(space, target.epoch.map(SessionEpoch))
            .map_err(|e| e.to_string())?;
        let memory = session
            .projection
            .get(&target.memory_id)
            .ok_or("PDF memory not found")?;
        require_original(&memory.aggregate, &target.original_content_hash)?;
        let revision =
            revision(&memory.aggregate, &target.original_content_hash).map(str::to_string);
        let bytes = if let Some(hash) = &revision {
            let id = memory
                .media_ids
                .get(hash)
                .ok_or("PDF layer media not found")?;
            let media = session
                .read_media(
                    &MediaContext {
                        attachments_dir: dir,
                    },
                    id,
                    None,
                )
                .await
                .map_err(|e| e.to_string())?;
            if media.total != media.bytes.len() as u64 {
                return Err("PDF layer is too large".to_string());
            }
            session.ensure_open().map_err(|e| e.to_string())?;
            Some(media.bytes.to_vec())
        } else {
            None
        };
        (revision, bytes)
    } else {
        crate::vault_locks::ensure_memory_open(pool, &target.memory_id).await?;
        let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
        let aggregate = read_memory_aggregate(&mut tx, &target.memory_id)
            .await
            .map_err(|e| e.to_string())?
            .ok_or("PDF memory not found")?;
        require_original(&aggregate, &target.original_content_hash)?;
        let revision = revision(&aggregate, &target.original_content_hash).map(str::to_string);
        let bytes = if let Some(hash) = &revision {
            let (id, relpath): (String, String) = sqlx::query_as(
                "SELECT id, storage_relpath FROM attachments WHERE content_hash = $1",
            )
            .bind(hash)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
            crate::vault_locks::ensure_attachment_open(&mut *tx, &id).await?;
            Some(std::fs::read(dir.join(relpath)).map_err(|e| e.to_string())?)
        } else {
            None
        };
        (revision, bytes)
    };
    let layer = bytes
        .map(|bytes| {
            if Some(hash(&bytes)) != revision {
                return Err("PDF layer hash mismatch".to_string());
            }
            crate::pdf_annotations::decode_bound_layer(&bytes, &target.original_content_hash)
        })
        .transpose()?;
    Ok(PdfAnnotationState { revision, layer })
}

fn require_original(
    aggregate: &crate::aggregate::MemoryAggregateV1,
    original: &str,
) -> Result<(), String> {
    if aggregate.memory.deleted_at.is_some()
        || !aggregate
            .attachments
            .iter()
            .any(|a| a.content_hash == original)
        || !aggregate
            .files
            .iter()
            .any(|f| f.content_hash == original && f.mime_type == "application/pdf")
    {
        return Err("PDF memory not found or deleted".to_string());
    }
    Ok(())
}

#[tauri::command]
pub async fn save_pdf_annotation_layer(
    app: AppHandle,
    target: PdfAnnotationTarget,
    expected_revision: Option<String>,
    layer: PdfAnnotationLayer,
) -> Result<String, String> {
    if target.space_id.is_some() || target.epoch.is_some() {
        return Err("Use the protected PDF writer for this memory".into());
    }
    let pool = db::get_pool(&app)?;
    let dirs = dirs_for(&app)?;
    let bytes = layer.encode()?;
    save_plain_layer(
        &pool,
        &dirs.attachments,
        &target.memory_id,
        &target.original_content_hash,
        expected_revision.as_deref(),
        &bytes,
    )
    .await
}

#[tauri::command]
pub async fn session_save_pdf_annotation_layer(
    app: AppHandle,
    target: PdfAnnotationTarget,
    expected_revision: Option<String>,
    layer: PdfAnnotationLayer,
) -> Result<String, String> {
    let space = target
        .space_id
        .as_deref()
        .ok_or("A protected Space is required")?;
    let epoch = target.epoch.ok_or("An unlocked session is required")?;
    let pool = db::get_pool(&app)?;
    let dirs = dirs_for(&app)?;
    let device = local_device_id(&pool).await?;
    let ctx = WriteContext {
        pool: &pool,
        dirs: &dirs,
        device: &device,
    };
    crate::vault_write::save_pdf_layer(
        &ctx,
        &SESSIONS,
        space,
        Some(SessionEpoch(epoch)),
        &target.memory_id,
        &target.original_content_hash,
        expected_revision.as_deref(),
        layer.encode()?,
    )
    .await
    .map_err(|e| e.to_string())
}

pub(crate) async fn save_plain_layer(
    pool: &SqlitePool,
    dir: &Path,
    memory_id: &str,
    original_hash: &str,
    expected: Option<&str>,
    bytes: &[u8],
) -> Result<String, String> {
    let bound = crate::pdf_annotations::bind_layer(bytes, original_hash, memory_id)?;
    let bytes = bound.as_slice();
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|e| e.to_string())?;
    crate::vault_locks::ensure_memory_open(&mut *tx, memory_id).await?;
    let conflicted: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM sync_conflicts WHERE resource_kind = 'memory' AND resource_id = $1 AND status = 'open')")
        .bind(memory_id).fetch_one(&mut *tx).await.map_err(|e| e.to_string())?;
    if conflicted {
        return Err(
            "Resolve this memory's sync conflict before saving PDF annotations".to_string(),
        );
    }
    let mut aggregate = read_memory_aggregate(&mut tx, memory_id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or("PDF memory not found")?;
    let previous = revision(&aggregate, original_hash).map(str::to_string);
    let file = layer_file(bytes);
    let new_hash = file.content_hash.clone();
    update_aggregate(&mut aggregate, original_hash, expected, file)?;
    if previous.as_deref() == Some(new_hash.as_str()) {
        return Ok(new_hash);
    }
    aggregate.memory.updated_at = crate::vault_write::now_ms();
    aggregate.validate().map_err(|e| e.to_string())?;
    let relpath = attachment_relpath(&new_hash, crate::pdf_annotations::LAYER_MIME);
    publish(dir, &relpath, bytes)?;
    apply_memory_aggregate(&mut tx, &aggregate)
        .await
        .map_err(|e| e.to_string())?;
    let retired = retire_previous(&mut tx, previous.as_deref(), &new_hash).await?;
    tx.commit().await.map_err(|e| e.to_string())?;
    remove_retired_files(pool, dir, retired).await;
    log::info!("Saved PDF annotation layer for memory {memory_id}");
    Ok(new_hash)
}

fn publish(dir: &Path, relpath: &str, bytes: &[u8]) -> Result<(), String> {
    let path = dir.join(relpath);
    let parent = path.parent().ok_or("PDF layer directory missing")?;
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let mut temporary = tempfile::Builder::new()
        .prefix(".nostuva-pdf-layer-")
        .tempfile_in(parent)
        .map_err(|e| e.to_string())?;
    temporary.write_all(bytes).map_err(|e| e.to_string())?;
    temporary.as_file().sync_all().map_err(|e| e.to_string())?;
    match temporary.persist_noclobber(&path) {
        Ok(_) => Ok(()),
        Err(error) if error.error.kind() == std::io::ErrorKind::AlreadyExists => {
            let existing = std::fs::read(path).map_err(|e| e.to_string())?;
            if existing == bytes {
                Ok(())
            } else {
                Err("PDF layer file hash collision".to_string())
            }
        }
        Err(error) => Err(error.to_string()),
    }
}

async fn retire_previous(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    previous: Option<&str>,
    current: &str,
) -> Result<Vec<String>, String> {
    let Some(previous) = previous.filter(|hash| *hash != current) else {
        return Ok(Vec::new());
    };
    let retained: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM sync_version_payloads p WHERE instr(CAST(p.payload AS TEXT), $1) > 0 AND p.version_id IN (
          SELECT local_version_id FROM sync_conflicts WHERE status = 'open' UNION SELECT remote_version_id FROM sync_conflicts WHERE status = 'open'))")
        .bind(previous).fetch_one(&mut **tx).await.map_err(|e| e.to_string())?;
    if retained {
        return Ok(Vec::new());
    }
    let ids: Vec<String> = sqlx::query_scalar("SELECT id FROM attachments WHERE content_hash = $1")
        .bind(previous)
        .fetch_all(&mut **tx)
        .await
        .map_err(|e| e.to_string())?;
    let unused = crate::trash::unreferenced_attachments(tx, &ids).await?;
    let paths = crate::trash::storage_paths(tx, &unused).await?;
    crate::trash::delete_attachment_rows(tx, &unused).await?;
    Ok(paths)
}

async fn remove_retired_files(pool: &SqlitePool, dir: &Path, paths: Vec<String>) {
    if paths.is_empty() {
        return;
    }
    let outcome = async {
        let mut tx = pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| e.to_string())?;
        for path in paths {
            let reused: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM attachments WHERE storage_relpath = $1)",
            )
            .bind(&path)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
            let held = crate::sync::snapshots::holds::path_is_held(&mut *tx, &path)
                .await
                .map_err(|e| e.to_string())?;
            if !reused && !held {
                match std::fs::remove_file(dir.join(&path)) {
                    Ok(()) => {}
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                    Err(error) => return Err(error.to_string()),
                }
            }
        }
        tx.commit().await.map_err(|e| e.to_string())
    }
    .await;
    if let Err(error) = outcome {
        log::warn!("Failed to remove a retired PDF annotation layer: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdf_annotations::tests::{layer, seed_pdf};
    use crate::sync::exchange::tests::fixture::Peer;

    #[tokio::test]
    async fn pdf_retirement_does_not_unlink_a_path_reattached_before_cleanup() {
        let peer = Peer::new("pdf-retirement").await;
        let original = seed_pdf(peer.pool(), &peer.attachments(), "memory").await;
        let bytes = layer("reused-layer").encode().unwrap();
        let revision = save_plain_layer(
            peer.pool(),
            &peer.attachments(),
            "memory",
            &original,
            None,
            &bytes,
        )
        .await
        .unwrap();
        let path = attachment_relpath(&revision, crate::pdf_annotations::LAYER_MIME);
        remove_retired_files(peer.pool(), &peer.attachments(), vec![path.clone()]).await;
        assert_eq!(
            std::fs::read(peer.attachments().join(path)).unwrap(),
            crate::pdf_annotations::bind_layer(&bytes, &original, "memory").unwrap()
        );
    }
}

pub(crate) async fn sweep_orphans(
    pool: &SqlitePool,
    dir: &Path,
    age: std::time::Duration,
) -> Result<usize, String> {
    let root = dir.to_path_buf();
    let candidates = tokio::task::spawn_blocking(move || orphan_candidates(&root, age))
        .await
        .map_err(|e| e.to_string())??;
    if candidates.is_empty() {
        return Ok(0);
    }
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|e| e.to_string())?;
    let mut removed = 0;
    for path in candidates {
        let hash = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        let retained: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM attachments WHERE content_hash = $1)
            OR EXISTS (SELECT 1 FROM sync_version_payloads p WHERE instr(CAST(p.payload AS TEXT), $1) > 0 AND p.version_id IN (
            SELECT local_version_id FROM sync_conflicts WHERE status = 'open' UNION SELECT remote_version_id FROM sync_conflicts WHERE status = 'open'))")
            .bind(hash).fetch_one(&mut *tx).await.map_err(|e| e.to_string())?;
        let held = crate::sync::snapshots::holds::is_held(&mut *tx, hash)
            .await
            .map_err(|e| e.to_string())?;
        if !retained && !held && std::fs::remove_file(path).is_ok() {
            removed += 1;
        }
    }
    tx.commit().await.map_err(|e| e.to_string())?;
    Ok(removed)
}

fn orphan_candidates(
    dir: &Path,
    age: std::time::Duration,
) -> Result<Vec<std::path::PathBuf>, String> {
    let mut pending = vec![(dir.to_path_buf(), 0)];
    let mut candidates = Vec::new();
    while let Some((folder, depth)) = pending.pop() {
        let entries = match std::fs::read_dir(folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error.to_string()),
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let kind = entry.file_type().map_err(|e| e.to_string())?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if kind.is_dir()
                && depth < 2
                && name.len() == 2
                && name.bytes().all(|b| b.is_ascii_hexdigit())
            {
                pending.push((path, depth + 1));
            } else if kind.is_file()
                && (path.extension().is_some_and(|ext| ext == "nkpdf")
                    || name.starts_with(".nostuva-pdf-layer-"))
            {
                let elapsed = entry
                    .metadata()
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|time| time.elapsed().ok());
                if elapsed.is_some_and(|elapsed| elapsed >= age) {
                    candidates.push(path);
                }
            }
        }
    }
    Ok(candidates)
}
