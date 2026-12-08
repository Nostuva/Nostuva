use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use sqlx::Row;

use super::context::SyncContext;
use super::files::{partial_dir, resolve_inside};
use super::partial::is_partial_name;
use crate::aggregate::{is_content_hash, MemoryAggregateV1, Package, SpaceDescriptorV1};
use crate::sync::protocol::ProtocolError;
use crate::trash::{delete_attachment_rows, storage_paths, unreferenced_attachments};
use crate::vault_write::sweep_orphan_objects;

pub const GRACE_PERIOD: Duration = Duration::from_secs(60 * 60);
pub const UNLINKED_ROW_GRACE_PERIOD: Duration = Duration::from_secs(7 * 24 * 60 * 60);
pub const PARTIAL_MAX_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);
pub const PARTIAL_MAX_TOTAL_BYTES: u64 = 8 * 1024 * 1024 * 1024;
const CANDIDATES_PER_QUERY: usize = 400;
const NON_LIBRARY_FOLDERS: [&str; 2] = ["vault", "sync"];

#[derive(Debug, Clone, Copy)]
pub struct GarbagePolicy {
    pub grace: Duration,
    pub unlinked_row_grace: Duration,
    pub partial_max_age: Duration,
    pub partial_max_total_bytes: u64,
}

impl Default for GarbagePolicy {
    fn default() -> Self {
        Self {
            grace: GRACE_PERIOD,
            unlinked_row_grace: UNLINKED_ROW_GRACE_PERIOD,
            partial_max_age: PARTIAL_MAX_AGE,
            partial_max_total_bytes: PARTIAL_MAX_TOTAL_BYTES,
        }
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct GarbageReport {
    pub partials_removed: usize,
    pub attachment_rows_removed: usize,
    pub attachment_files_removed: usize,
    pub stray_files_removed: usize,
    pub vault_object_files_removed: usize,
    pub kept_for_open_conflicts: usize,
    pub file_sweep_skipped: bool,
}

fn local(error: impl ToString) -> ProtocolError {
    ProtocolError::Local(error.to_string())
}

pub async fn collect_garbage(
    ctx: &SyncContext,
    policy: &GarbagePolicy,
) -> Result<GarbageReport, ProtocolError> {
    let mut report = GarbageReport {
        partials_removed: sweep_partials(&ctx.attachments, policy),
        ..GarbageReport::default()
    };
    match retained_by_open_conflicts(ctx).await? {
        Some(retained) => {
            report.kept_for_open_conflicts = retained.len();
            sweep_unreferenced_attachments(ctx, policy, &retained, &mut report).await?;
            sweep_stray_files(ctx, policy, &retained, &mut report).await?;
        }
        None => report.file_sweep_skipped = true,
    }
    report.vault_object_files_removed =
        sweep_orphan_objects(&ctx.pool, &ctx.attachments, policy.grace)
            .await
            .map_err(local)?;
    Ok(report)
}

const OPEN_CONFLICT_PAYLOADS: &str = "SELECT v.resource_kind AS kind, p.payload AS payload
     FROM sync_version_payloads p
     JOIN sync_versions v ON v.version_id = p.version_id
     WHERE p.version_id IN (
             SELECT local_version_id FROM sync_conflicts WHERE status = 'open'
             UNION
             SELECT remote_version_id FROM sync_conflicts WHERE status = 'open')";

/// The library paths of the files both sides of every open plain conflict name.
pub(crate) async fn open_conflict_files(
    conn: &mut sqlx::SqliteConnection,
) -> Result<Vec<String>, sqlx::Error> {
    let rows = sqlx::query(OPEN_CONFLICT_PAYLOADS)
        .fetch_all(&mut *conn)
        .await?;
    let mut paths = Vec::new();
    for row in rows {
        let kind: String = row.get("kind");
        let payload: Vec<u8> = row.get("payload");
        for file in files_in(&kind, &payload).unwrap_or_default() {
            if is_content_hash(&file.content_hash) {
                paths.push(crate::storage_paths::attachment_relpath(
                    &file.content_hash,
                    &file.mime_type,
                ));
            }
        }
    }
    Ok(paths)
}

async fn retained_by_open_conflicts(
    ctx: &SyncContext,
) -> Result<Option<HashSet<String>>, ProtocolError> {
    let rows = sqlx::query(OPEN_CONFLICT_PAYLOADS)
        .fetch_all(&ctx.pool)
        .await?;
    let mut hashes = HashSet::new();
    for row in rows {
        let kind: String = row.get("kind");
        let payload: Vec<u8> = row.get("payload");
        match file_hashes_in(&kind, &payload) {
            Some(found) => hashes.extend(found),
            None => return Ok(None),
        }
    }
    Ok(Some(hashes))
}

fn file_hashes_in(kind: &str, payload: &[u8]) -> Option<Vec<String>> {
    let files = files_in(kind, payload)?;
    Some(files.into_iter().map(|file| file.content_hash).collect())
}

fn files_in(kind: &str, payload: &[u8]) -> Option<Vec<crate::aggregate::FileRecord>> {
    match kind {
        "memory" => Some(MemoryAggregateV1::decode(payload).ok()?.files),
        "space" => Some(
            SpaceDescriptorV1::decode(payload)
                .ok()?
                .image
                .into_iter()
                .collect(),
        ),
        _ => Some(Vec::new()),
    }
}

struct AttachmentRow {
    id: String,
    content_hash: String,
    storage_relpath: String,
}

async fn sweep_unreferenced_attachments(
    ctx: &SyncContext,
    policy: &GarbagePolicy,
    retained: &HashSet<String>,
    report: &mut GarbageReport,
) -> Result<(), ProtocolError> {
    let ids: Vec<String> = sqlx::query_scalar("SELECT id FROM attachments ORDER BY id")
        .fetch_all(&ctx.pool)
        .await?;
    for batch in ids.chunks(CANDIDATES_PER_QUERY) {
        let mut tx = ctx.pool.begin_with("BEGIN IMMEDIATE").await?;
        let unreferenced = unreferenced_attachments(&mut tx, batch)
            .await
            .map_err(local)?;
        let doomed = collectable_rows(ctx, policy, retained, &mut tx, &unreferenced).await?;
        if doomed.is_empty() {
            continue;
        }
        let relpaths = storage_paths(&mut tx, &doomed).await.map_err(local)?;
        let relpaths = unheld(&mut tx, relpaths).await?;
        let hashes = content_hashes(&mut tx, &doomed).await?;
        delete_attachment_rows(&mut tx, &doomed)
            .await
            .map_err(local)?;
        let unused = unused_hashes(&mut tx, hashes).await?;
        let released = unheld(&mut tx, unused).await?;
        tx.commit().await?;
        report.attachment_rows_removed += doomed.len();
        report.attachment_files_removed += remove_library_files(&ctx.attachments, &relpaths);
        discard_image_caches(&ctx.attachments, released).await;
    }
    Ok(())
}

/// Drops what a safety copy holds: a relpath or a content hash, keyed by its file name.
async fn unheld(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    names: Vec<String>,
) -> Result<Vec<String>, ProtocolError> {
    let mut kept = Vec::new();
    for name in names {
        if !crate::sync::snapshots::holds::path_is_held(&mut **tx, &name).await? {
            kept.push(name);
        }
    }
    Ok(kept)
}

async fn content_hashes(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    ids: &[String],
) -> Result<Vec<String>, ProtocolError> {
    let ids = serde_json::to_string(ids).map_err(|e| local(e.to_string()))?;
    Ok(sqlx::query_scalar(
        "SELECT DISTINCT content_hash FROM attachments
          WHERE id IN (SELECT value FROM json_each($1))",
    )
    .bind(ids)
    .fetch_all(&mut **tx)
    .await?)
}

async fn unused_hashes(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    hashes: Vec<String>,
) -> Result<Vec<String>, ProtocolError> {
    let mut unused = Vec::new();
    for hash in hashes {
        let used: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM attachments WHERE content_hash = $1)")
                .bind(&hash)
                .fetch_one(&mut **tx)
                .await?;
        if !used {
            unused.push(hash);
        }
    }
    Ok(unused)
}

/// Display and display-sized copies are caches of the file; they go with its last row.
async fn discard_image_caches(root: &Path, hashes: Vec<String>) {
    if hashes.is_empty() {
        return;
    }
    let root = root.to_path_buf();
    let _ = tokio::task::spawn_blocking(move || {
        for hash in hashes {
            crate::media::derived::discard(&root, &hash);
        }
    })
    .await;
}

async fn collectable_rows(
    ctx: &SyncContext,
    policy: &GarbagePolicy,
    retained: &HashSet<String>,
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    unreferenced: &[String],
) -> Result<Vec<String>, ProtocolError> {
    let mut doomed = Vec::new();
    for id in unreferenced {
        let row =
            sqlx::query("SELECT id, content_hash, storage_relpath FROM attachments WHERE id = $1")
                .bind(id)
                .fetch_optional(&mut **tx)
                .await?
                .map(|row| AttachmentRow {
                    id: row.get("id"),
                    content_hash: row.get("content_hash"),
                    storage_relpath: row.get("storage_relpath"),
                });
        let Some(row) = row else { continue };
        if retained.contains(&row.content_hash) {
            continue;
        }
        let path = resolve_inside(&ctx.attachments, &row.storage_relpath).ok();
        if path.is_some_and(|path| is_younger_than(&path, policy.unlinked_row_grace)) {
            continue;
        }
        doomed.push(row.id);
    }
    Ok(doomed)
}

fn is_younger_than(path: &Path, age: Duration) -> bool {
    std::fs::symlink_metadata(path)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|modified| SystemTime::now().duration_since(modified).ok())
        .is_some_and(|elapsed| elapsed < age)
}

fn remove_library_files(root: &Path, relpaths: &[String]) -> usize {
    let mut removed = 0;
    for relpath in relpaths {
        let Ok(path) = resolve_inside(root, relpath) else {
            log::warn!("[sync_gc] not removing {relpath:?}: it leaves the attachments folder");
            continue;
        };
        if std::fs::remove_file(&path).is_ok() {
            removed += 1;
            remove_empty_parents(root, &path);
        }
    }
    removed
}

fn remove_empty_parents(root: &Path, file: &Path) {
    let mut current = file.parent();
    while let Some(dir) = current {
        if dir == root || std::fs::remove_dir(dir).is_err() {
            break;
        }
        current = dir.parent();
    }
}

async fn sweep_stray_files(
    ctx: &SyncContext,
    policy: &GarbagePolicy,
    retained: &HashSet<String>,
    report: &mut GarbageReport,
) -> Result<(), ProtocolError> {
    let known: HashSet<String> = sqlx::query_scalar("SELECT content_hash FROM attachments")
        .fetch_all(&ctx.pool)
        .await?
        .into_iter()
        .collect();
    for path in library_files(&ctx.attachments) {
        let Some(hash) = hash_in_file_name(&path) else {
            continue;
        };
        if known.contains(&hash)
            || retained.contains(&hash)
            || is_younger_than(&path, policy.grace)
            || crate::sync::snapshots::holds::is_held(&ctx.pool, &hash).await?
        {
            continue;
        }
        if std::fs::remove_file(&path).is_ok() {
            report.stray_files_removed += 1;
            remove_empty_parents(&ctx.attachments, &path);
        }
    }
    Ok(())
}

fn hash_in_file_name(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    let hash = name.get(..64)?;
    is_content_hash(hash).then(|| hash.to_string())
}

/// The content-named files of the library, outside the vault and sync folders.
pub(crate) fn library_files(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let Ok(entries) = std::fs::read_dir(root) else {
        return files;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if NON_LIBRARY_FOLDERS.contains(&name.as_str()) {
            continue;
        }
        collect_regular_files(&entry.path(), 3, &mut files);
    }
    files
}

fn collect_regular_files(path: &Path, depth: u8, files: &mut Vec<PathBuf>) {
    let Ok(metadata) = std::fs::symlink_metadata(path) else {
        return;
    };
    if metadata.is_file() {
        files.push(path.to_path_buf());
    } else if metadata.is_dir() && depth > 0 {
        if let Ok(children) = std::fs::read_dir(path) {
            for child in children.flatten() {
                collect_regular_files(&child.path(), depth - 1, files);
            }
        }
    }
}

struct PartialFile {
    path: PathBuf,
    modified: SystemTime,
    len: u64,
}

fn sweep_partials(root: &Path, policy: &GarbagePolicy) -> usize {
    let Ok(entries) = std::fs::read_dir(partial_dir(root)) else {
        return 0;
    };
    let mut removed = 0;
    let mut kept = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let Ok(metadata) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        let modified = metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        let expired = SystemTime::now()
            .duration_since(modified)
            .is_ok_and(|age| age > policy.partial_max_age);
        if !metadata.is_file() || !is_partial_name(&name) || expired {
            removed += remove_any(&path, &metadata) as usize;
        } else {
            kept.push(PartialFile {
                path,
                modified,
                len: metadata.len(),
            });
        }
    }
    removed + trim_to_budget(kept, policy.partial_max_total_bytes)
}

fn remove_any(path: &Path, metadata: &std::fs::Metadata) -> bool {
    if metadata.is_dir() {
        std::fs::remove_dir_all(path).is_ok()
    } else {
        std::fs::remove_file(path).is_ok()
    }
}

fn trim_to_budget(mut kept: Vec<PartialFile>, budget: u64) -> usize {
    kept.sort_by_key(|file| file.modified);
    let mut total: u64 = kept.iter().map(|file| file.len).sum();
    let mut removed = 0;
    for file in kept {
        if total <= budget {
            break;
        }
        if std::fs::remove_file(&file.path).is_ok() {
            total -= file.len;
            removed += 1;
        }
    }
    removed
}
