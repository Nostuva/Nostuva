use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

use sqlx::{SqliteConnection, SqlitePool};

use super::commit::{begin_immediate, settle};
use super::files::{open_sealed_thumbnail, sealed_source, write_plain_copy, Original};
use super::garbage::open_all;
use crate::commands::ingest::{generate_thumbnail, is_thumbnail_supported};
use crate::storage_paths::thumbnail_relpath;
use crate::vault::{blob_ids, ObjectRef, ObjectRole, UnlockedSpace};
use crate::vault_files;
use crate::vault_locks::{files_held_by, forget_scheduled_scrub, HeldFile};
use crate::vault_session::{
    thumbnail_of, ProjectedMemory, Projection, Session, SessionError, SessionResult,
};
use crate::vault_stream::{OriginalSource, THUMBNAIL_SOURCE_LIMIT};

pub(super) struct Placement {
    pub attachment_id: String,
    pub relpath: String,
    pub content_hash: String,
    pub mime_type: String,
    pub thumbnail: bool,
}

impl Placement {
    fn staged(&self, attachments: &Path) -> Result<std::path::PathBuf, String> {
        if self.thumbnail {
            vault_files::restore_thumb_path(attachments, &self.attachment_id)
        } else {
            vault_files::restore_path(attachments, &self.attachment_id)
        }
    }
}

pub(super) struct Heads {
    pub departing: Vec<ObjectRef>,
}

impl Heads {
    pub fn after(projection: &Projection, upserts: &[ProjectedMemory], removed: &[String]) -> Self {
        let replaced: BTreeSet<&str> = upserts
            .iter()
            .map(|memory| memory.aggregate.memory.id.as_str())
            .chain(removed.iter().map(String::as_str))
            .collect();
        let departing = replaced
            .iter()
            .filter_map(|id| projection.find_including_trashed(id))
            .flat_map(|memory| memory.lineage.object_refs.iter())
            .filter(|reference| reference.role == ObjectRole::Original)
            .cloned()
            .collect();
        Self { departing }
    }

    pub fn of(projection: &Projection) -> Self {
        Self::after(projection, &[], &[])
    }
}

pub(super) async fn restore_orphaned_holds(
    conn: &mut SqliteConnection,
    attachments: &Path,
    key: &Arc<UnlockedSpace>,
    heads: &Heads,
) -> SessionResult<Vec<Placement>> {
    let mut placements = Vec::new();
    match restore_into(conn, attachments, key, heads, &mut placements, None).await {
        Ok(()) => Ok(placements),
        Err(error) => {
            discard_staged_copies(attachments, &placements);
            Err(error)
        }
    }
}

pub(super) fn discard_staged_copies(attachments: &Path, placements: &[Placement]) {
    for placement in placements {
        if let Ok(path) = placement.staged(attachments) {
            let _ = std::fs::remove_file(path);
        }
    }
}

pub(super) async fn journal_orphaned_holds(
    conn: &mut SqliteConnection,
    attachments: &Path,
    key: &Arc<UnlockedSpace>,
    heads: &Heads,
    target: super::restore_journal::JournalTarget<'_>,
) -> SessionResult<()> {
    let mut unused = Vec::new();
    restore_into(conn, attachments, key, heads, &mut unused, Some(target)).await
}

async fn restore_into(
    conn: &mut SqliteConnection,
    attachments: &Path,
    key: &Arc<UnlockedSpace>,
    heads: &Heads,
    placements: &mut Vec<Placement>,
    journal: Option<super::restore_journal::JournalTarget<'_>>,
) -> SessionResult<()> {
    let vault_space_id = key.space_id().to_hex();
    let held = files_held_by(conn, &vault_space_id).await?;
    if held.is_empty() {
        return Ok(());
    }
    let wanted = held.iter().map(|file| file.content_hash.clone()).collect();
    let sources = locate_originals(conn, key, &wanted, &heads.departing).await?;
    for file in held {
        if !crate::vault_locks::has_plain_reference(&mut *conn, &file.attachment_id).await? {
            continue;
        }
        let Some(reference) = sources.get(&file.content_hash) else {
            log::warn!("[vault_holds] no sealed copy was found for a held file; the hold stays");
            continue;
        };
        if let Some(target) = journal {
            super::restore_journal::record_original(conn, target, reference).await?;
        } else {
            if let Err(error) = stage_plain_copy(attachments, key, reference, &file).await {
                log::warn!(
                    "[vault_holds] a held file could not be restored; the hold stays: {error}"
                );
                continue;
            }
            placements.push(Placement {
                attachment_id: file.attachment_id.clone(),
                relpath: file.storage_relpath.clone(),
                content_hash: file.content_hash,
                mime_type: file.mime_type,
                thumbnail: false,
            });
        }
        sqlx::query("DELETE FROM held_attachments WHERE attachment_id = $1")
            .bind(&file.attachment_id)
            .execute(&mut *conn)
            .await?;
        forget_scheduled_scrub(conn, &file.storage_relpath).await?;
    }
    Ok(())
}

async fn stage_plain_copy(
    attachments: &Path,
    key: &Arc<UnlockedSpace>,
    reference: &ObjectRef,
    file: &HeldFile,
) -> SessionResult<()> {
    let staged =
        vault_files::restore_path(attachments, &file.attachment_id).map_err(SessionError::Files)?;
    let source = sealed_source(attachments, key, reference)?;
    write_plain_copy(&Original::Source(source), staged, &file.content_hash).await
}

async fn locate_originals(
    conn: &mut SqliteConnection,
    key: &Arc<UnlockedSpace>,
    wanted: &BTreeSet<String>,
    hints: &[ObjectRef],
) -> SessionResult<BTreeMap<String, ObjectRef>> {
    let mut found = BTreeMap::new();
    collect_originals(&mut found, wanted, hints);
    if found.len() == wanted.len() {
        return Ok(found);
    }
    let ids = blob_ids(conn, key.space_id()).await?;
    let opened = open_all(conn, key, &ids).await?;
    for (_, memory) in &opened.memories {
        collect_originals(&mut found, wanted, &memory.header.object_refs);
    }
    Ok(found)
}

fn collect_originals(
    found: &mut BTreeMap<String, ObjectRef>,
    wanted: &BTreeSet<String>,
    references: &[ObjectRef],
) {
    for reference in references {
        if reference.role == ObjectRole::Original
            && wanted.contains(&reference.content_hash)
            && !found.contains_key(&reference.content_hash)
        {
            found.insert(reference.content_hash.clone(), reference.clone());
        }
    }
}

pub(super) fn place_restored_files(
    attachments: &Path,
    placements: &[Placement],
) -> SessionResult<()> {
    let mut first_failure = None;
    for placement in placements {
        let placed = if placement.thumbnail {
            vault_files::place_restored_thumb(
                attachments,
                &placement.attachment_id,
                &placement.relpath,
            )
        } else {
            vault_files::place_restored(attachments, &placement.attachment_id, &placement.relpath)
        };
        if let Err(error) = placed {
            first_failure.get_or_insert(error);
        }
    }
    match first_failure {
        Some(error) => Err(SessionError::Files(error)),
        None => Ok(()),
    }
}

pub(super) async fn finish_restoring(
    pool: &SqlitePool,
    attachments: &Path,
    placements: &[Placement],
) {
    if let Err(error) = place_restored_files(attachments, placements) {
        log::warn!("[vault_holds] a restored file is waiting to be placed: {error}");
        return;
    }
    for placement in placements {
        if placement.thumbnail || !is_thumbnail_supported(&placement.mime_type) {
            continue;
        }
        if let Err(error) = add_library_thumbnail(pool, attachments, placement).await {
            log::warn!("[vault_holds] thumbnail for a restored file was not made: {error}");
        }
    }
}

pub(super) async fn add_library_thumbnail(
    pool: &SqlitePool,
    attachments: &Path,
    placement: &Placement,
) -> Result<(), String> {
    let source = OriginalSource::library_file(attachments.join(&placement.relpath))
        .map_err(|e| e.to_string())?;
    let original = source
        .read_all(THUMBNAIL_SOURCE_LIMIT)
        .map_err(|e| e.to_string())?;
    let (bytes, width, height) = generate_thumbnail(&original, &placement.mime_type)?;
    store_thumbnail(
        pool,
        attachments,
        &placement.content_hash,
        &bytes,
        width as i64,
        height as i64,
    )
    .await
}

pub(super) async fn store_thumbnail(
    pool: &SqlitePool,
    attachments: &Path,
    content_hash: &str,
    bytes: &[u8],
    width: i64,
    height: i64,
) -> Result<(), String> {
    let healthy: Option<String> = sqlx::query_scalar(
        "SELECT t.storage_relpath FROM attachment_thumbs t JOIN attachments a ON a.id = t.attachment_id
         WHERE a.content_hash = $1",
    )
    .bind(content_hash)
    .fetch_optional(pool)
    .await
    .map_err(|e| e.to_string())?;
    if healthy.is_some_and(|relpath| attachments.join(relpath).is_file()) {
        return Ok(());
    }
    let relpath = thumbnail_relpath(content_hash);
    let target = attachments.join(&relpath);
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&target, bytes).map_err(|e| e.to_string())?;
    sqlx::query(
        "INSERT OR IGNORE INTO attachment_thumbs
           (attachment_id, mime_type, byte_size, width, height, storage_relpath, content_sha256)
         SELECT id, 'image/webp', $2, $3, $4, $5, $6 FROM attachments WHERE content_hash = $1",
    )
    .bind(content_hash)
    .bind(bytes.len() as i64)
    .bind(width)
    .bind(height)
    .bind(&relpath)
    .bind(crate::thumbnail_hash::of_bytes(bytes))
    .execute(pool)
    .await
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub async fn reconcile_session_holds(
    pool: &SqlitePool,
    attachments: &Path,
    session: &Session,
) -> SessionResult<usize> {
    let _serialized = session.serialize_writes().await;
    session.ensure_open()?;
    let heads = Heads::of(&session.projection);
    let key = session.key();
    let mut conn = pool.acquire().await?;
    begin_immediate(&mut conn).await?;
    let outcome = async {
        session.ensure_open()?;
        restore_orphaned_holds(&mut conn, attachments, &key, &heads).await
    }
    .await;
    let placements = settle(&mut conn, outcome).await?;
    drop(conn);
    place_restored_files(attachments, &placements)?;
    for placement in &placements {
        let saved = restore_saved_thumbnail(pool, attachments, session, placement).await;
        if matches!(saved, Ok(true)) {
            continue;
        }
        if let Err(error) = saved {
            log::warn!("[vault_repair] a plain thumbnail could not be restored: {error}");
        }
        if is_thumbnail_supported(&placement.mime_type) {
            if let Err(error) = add_library_thumbnail(pool, attachments, placement).await {
                log::warn!("[vault_repair] a plain thumbnail could not be generated: {error}");
            }
        }
    }
    Ok(placements.len())
}

async fn restore_saved_thumbnail(
    pool: &SqlitePool,
    attachments: &Path,
    session: &Session,
    placement: &Placement,
) -> Result<bool, String> {
    for memory in session.projection.including_trashed() {
        let Some(file) = memory
            .aggregate
            .files
            .iter()
            .find(|file| file.content_hash == placement.content_hash)
        else {
            continue;
        };
        let Some(metadata) = &file.thumbnail else {
            continue;
        };
        let Some(reference) = thumbnail_of(&memory.lineage.object_refs, &memory.aggregate, file)
        else {
            continue;
        };
        let bytes = open_sealed_thumbnail(attachments, &session.key(), reference)
            .await
            .map_err(|error| error.to_string())?;
        store_thumbnail(
            pool,
            attachments,
            &placement.content_hash,
            &bytes,
            metadata.width.unwrap_or_default(),
            metadata.height.unwrap_or_default(),
        )
        .await?;
        return Ok(true);
    }
    Ok(false)
}
