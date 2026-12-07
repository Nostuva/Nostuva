use std::collections::BTreeMap;

use sqlx::SqliteConnection;

use super::commit::{begin_immediate, settle, store, Prepared};
use super::context::WriteContext;
use super::files::{
    open_sealed_thumbnail, sealed_source, write_plain_copy, Original, PortableFile,
};
use super::fresh_id;
use super::header::require_lineage;
use super::restore::{place_restored_files, store_thumbnail, Placement};
use super::restore_journal::JournalTarget;
use super::save::{advance, open_write, require_current_heads, Change, OpenWrite};
use super::seal::{invalid, seal_tombstone};
use crate::aggregate::{
    apply_memory_aggregate, apply_tag_descriptor, MemoryAggregateV1, SpaceMembershipRecord,
    TagDescriptorV1,
};
use crate::commands::ingest::{generate_thumbnail, is_thumbnail_supported};
use crate::sync::versions::remap_memory_ids;
use crate::vault::{ObjectRef, ObjectRole, SealedProfile, UnlockedSpace};
use crate::vault_files;
use crate::vault_locks::release_held_attachments;
use crate::vault_session::{thumbnail_of, SessionEpoch, SessionError, SessionResult, Sessions};
use crate::vault_stream::THUMBNAIL_SOURCE_LIMIT;

pub struct MoveOutcome {
    pub moved: Vec<(String, String)>,
}

pub(super) struct Extracted {
    pub old_id: String,
    pub aggregate: MemoryAggregateV1,
    pub files: Vec<PortableFile>,
    pub tags: Vec<TagDescriptorV1>,
    pub sealed: BTreeMap<String, (ObjectRef, Option<ObjectRef>)>,
}

pub(super) enum Sink<'a> {
    Stage(&'a mut Vec<Placement>),
    Journal(JournalTarget<'a>),
}

pub(super) async fn extract(
    ctx: &WriteContext<'_>,
    open: &OpenWrite,
    memory_id: &str,
    profile: &crate::vault::SealedProfile,
) -> SessionResult<Extracted> {
    open.session
        .projection
        .get(memory_id)
        .ok_or(SessionError::NotFound("memory"))?;
    let mut item = extract_as(ctx, open, memory_id, &fresh_id(), profile).await?;
    item.aggregate.memory.deleted_at = None;
    item.aggregate.space_memberships.clear();
    item.aggregate.space_layouts.clear();
    Ok(item)
}

pub(super) async fn extract_as(
    ctx: &WriteContext<'_>,
    open: &OpenWrite,
    memory_id: &str,
    new_id: &str,
    profile: &crate::vault::SealedProfile,
) -> SessionResult<Extracted> {
    let projected = open
        .session
        .projection
        .find_including_trashed(memory_id)
        .ok_or(SessionError::NotFound("memory"))?;
    extract_version(
        ctx,
        &open.key,
        &projected.aggregate,
        &projected.lineage.object_refs,
        &open.session.projection.tags,
        new_id,
        &mut fresh_id,
        profile,
    )
    .await
}

pub(super) async fn extract_version(
    ctx: &WriteContext<'_>,
    key: &std::sync::Arc<UnlockedSpace>,
    source: &MemoryAggregateV1,
    object_refs: &[ObjectRef],
    tag_pool: &[TagDescriptorV1],
    new_id: &str,
    child_ids: &mut (dyn FnMut() -> String + Send),
    profile: &crate::vault::SealedProfile,
) -> SessionResult<Extracted> {
    let memory_id = source.memory.id.as_str();
    let mut aggregate = remap_memory_ids(source, new_id, child_ids);
    aggregate.space_removals.clear();
    {
        let mut conn = ctx.pool.acquire().await?;
        if let Some(state) = &profile.private_membership {
            for row in state.removals_for(memory_id) {
                let exists: bool =
                    sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM spaces WHERE id = ?)")
                        .bind(&row.space_id)
                        .fetch_one(&mut *conn)
                        .await?;
                if exists {
                    aggregate.space_removals.push(row);
                }
            }
        }
    }
    let mut files = Vec::new();
    let mut sealed = BTreeMap::new();
    for record in &mut aggregate.files {
        let Some(reference) = object_refs
            .iter()
            .find(|r| r.role == ObjectRole::Original && r.content_hash == record.content_hash)
        else {
            return Err(invalid("A file of this memory has no sealed original"));
        };
        let original = match restored_copy(ctx, reference).await? {
            Some(library) => library,
            None => sealed_source(ctx.attachments(), key, reference)?,
        };
        let thumbnail_ref = thumbnail_of(object_refs, source, record).cloned();
        sealed.insert(
            record.content_hash.clone(),
            (reference.clone(), thumbnail_ref),
        );
        let thumbnail = match thumbnail_of(object_refs, source, record) {
            Some(thumbnail) if sealed_object_exists(ctx, thumbnail) => {
                Some(open_sealed_thumbnail(ctx.attachments(), key, thumbnail).await?)
            }
            _ => None,
        };
        if thumbnail.is_none() {
            record.thumbnail = None;
        }
        files.push(PortableFile {
            record: record.clone(),
            original: Original::Source(original),
            thumbnail,
        });
    }
    let tags = aggregate
        .tags
        .iter()
        .filter_map(|tag| {
            tag_pool
                .iter()
                .find(|descriptor| descriptor.tag_key == tag.tag_key)
                .cloned()
        })
        .collect();
    Ok(Extracted {
        old_id: memory_id.to_string(),
        aggregate,
        files,
        tags,
        sealed,
    })
}

fn sealed_object_exists(ctx: &WriteContext<'_>, reference: &ObjectRef) -> bool {
    crate::vault_files::object_path(ctx.attachments(), &reference.object_id.to_hex())
        .is_ok_and(|path| path.is_file())
}

async fn restored_copy(
    ctx: &WriteContext<'_>,
    reference: &ObjectRef,
) -> SessionResult<Option<crate::vault_stream::OriginalSource>> {
    if sealed_object_exists(ctx, reference) {
        return Ok(None);
    }
    let relpath: Option<String> =
        sqlx::query_scalar("SELECT storage_relpath FROM attachments WHERE content_hash = $1")
            .bind(&reference.content_hash)
            .fetch_optional(ctx.pool)
            .await?;
    relpath
        .map(|relpath| ctx.attachments().join(relpath))
        .filter(|path| path.is_file())
        .map(|path| {
            Some(crate::vault_stream::OriginalSource::Library {
                path,
                len: reference.plaintext_len,
            })
        })
        .ok_or_else(|| invalid("A file of this memory hasn't arrived on this device yet"))
}

#[cfg(test)]
pub async fn move_out_to_library(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    space_id: &str,
    epoch: Option<SessionEpoch>,
    memory_ids: &[String],
) -> SessionResult<MoveOutcome> {
    move_out_to_space(ctx, sessions, space_id, epoch, memory_ids, None).await
}

pub async fn move_out_to_space(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    space_id: &str,
    epoch: Option<SessionEpoch>,
    memory_ids: &[String],
    destination: Option<&str>,
) -> SessionResult<MoveOutcome> {
    let open = open_write(sessions, space_id, epoch).await?;
    super::save::refuse_conflicted(&open.session.projection, memory_ids)?;
    let profile = {
        let mut conn = ctx.pool.acquire().await?;
        crate::vault_session::latest_profile(&mut conn, &open.key).await?
    };
    let mut extracted = Vec::new();
    let mut tombstones = Prepared::empty();
    for memory_id in memory_ids.iter().collect::<std::collections::BTreeSet<_>>() {
        let mut item = extract(ctx, &open, memory_id, &profile).await?;
        if let Some(destination) = destination {
            item.aggregate
                .space_removals
                .retain(|row| row.space_id != destination);
            item.aggregate
                .space_memberships
                .push(SpaceMembershipRecord {
                    space_id: destination.to_string(),
                    position: None,
                    added_at: super::now_ms(),
                });
        }
        let lineage = require_lineage(open.session.projection.get(memory_id))?;
        tombstones
            .blobs
            .push(seal_tombstone(ctx, &open.key, memory_id, lineage)?);
        extracted.push(item);
    }
    let pairs = extracted
        .iter()
        .map(|item| (item.old_id.clone(), item.aggregate.memory.id.clone()))
        .collect::<Vec<_>>();
    super::private_membership::remember_move_out(
        &open.key,
        ctx.device,
        &profile,
        &pairs,
        &mut tombstones,
    )?;
    let blob_ids = tombstones.blob_ids()?;
    let placed =
        write_library_copies(ctx, &open, &extracted, &tombstones, &profile, destination).await?;
    place_restored_files(ctx.attachments(), &placed)?;
    add_thumbnails(ctx, &extracted).await;
    let removed: Vec<String> = memory_ids.to_vec();
    advance(sessions, &open.session, &blob_ids, |_| {
        Change::memories(Vec::new(), removed)
    });
    Ok(MoveOutcome {
        moved: extracted
            .iter()
            .map(|item| (item.old_id.clone(), item.aggregate.memory.id.clone()))
            .collect(),
    })
}

async fn write_library_copies(
    ctx: &WriteContext<'_>,
    open: &OpenWrite,
    extracted: &[Extracted],
    tombstones: &Prepared,
    profile: &SealedProfile,
    destination: Option<&str>,
) -> SessionResult<Vec<Placement>> {
    let mut conn = ctx.pool.acquire().await?;
    begin_immediate(&mut conn).await?;
    let mut placements = Vec::new();
    let outcome = async {
        open.session.ensure_open()?;
        require_current_heads(&mut conn, &open.session, Some(profile)).await?;
        if let Some(destination) = destination {
            let exists: bool =
                sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM spaces WHERE id = ?)")
                    .bind(destination)
                    .fetch_one(&mut *conn)
                    .await?;
            if !exists {
                return Err(SessionError::NotFound("destination space"));
            }
        }
        for item in extracted {
            apply_copy(ctx, &mut conn, item, &mut Sink::Stage(&mut placements)).await?;
        }
        store(&mut conn, tombstones).await?;
        open.session.ensure_open()
    }
    .await;
    if let Err(error) = settle(&mut conn, outcome).await {
        super::restore::discard_staged_copies(ctx.attachments(), &placements);
        return Err(error);
    }
    Ok(placements)
}

pub(super) async fn apply_copy(
    ctx: &WriteContext<'_>,
    conn: &mut SqliteConnection,
    item: &Extracted,
    sink: &mut Sink<'_>,
) -> SessionResult<()> {
    let mut library_copy = item.aggregate.clone();
    for record in &mut library_copy.files {
        record.thumbnail = None;
    }
    for tag in &item.tags {
        apply_tag_descriptor(conn, tag).await?;
    }
    let report = apply_memory_aggregate(conn, &library_copy).await?;
    if !report.unresolved_space_ids.is_empty() {
        return Err(invalid("the copy still names a protected space"));
    }
    relink_body_files(conn, &library_copy).await?;
    let moved_hashes: Vec<&str> = item
        .files
        .iter()
        .map(|file| file.record.content_hash.as_str())
        .collect();
    let mut to_place = report.missing_file_hashes.clone();
    to_place.extend(release_held_attachments(conn, &moved_hashes).await?);
    for hash in &moved_hashes {
        if !to_place.iter().any(|placed| placed == hash)
            && library_file_is_missing(ctx, conn, hash).await?
        {
            to_place.push(hash.to_string());
        }
    }
    match sink {
        Sink::Stage(placements) => {
            stage_plain_copies(ctx, conn, &item.files, &to_place, placements).await?;
            stage_saved_thumbnails(ctx, conn, &item.files, placements).await
        }
        Sink::Journal(target) => journal_copy(ctx, conn, *target, item, &to_place).await,
    }
}

async fn journal_copy(
    ctx: &WriteContext<'_>,
    conn: &mut SqliteConnection,
    target: JournalTarget<'_>,
    item: &Extracted,
    to_place: &[String],
) -> SessionResult<()> {
    for hash in to_place {
        let Some((original, _)) = item.sealed.get(hash) else {
            return Err(invalid("A file to put back has no readable copy"));
        };
        super::restore_journal::record_original(conn, target, original).await?;
    }
    for file in &item.files {
        let (Some((_, Some(thumbnail))), Some(record)) = (
            item.sealed.get(&file.record.content_hash),
            &file.record.thumbnail,
        ) else {
            continue;
        };
        super::restore_journal::record_thumbnail(
            ctx,
            conn,
            target,
            thumbnail,
            &file.record.content_hash,
            record,
        )
        .await?;
    }
    Ok(())
}

async fn library_file_is_missing(
    ctx: &WriteContext<'_>,
    conn: &mut SqliteConnection,
    hash: &str,
) -> SessionResult<bool> {
    let row: Option<(String, String)> = sqlx::query_as(
        "SELECT a.id, a.storage_relpath FROM attachments a WHERE a.content_hash = $1
         AND NOT EXISTS (SELECT 1 FROM held_attachments h WHERE h.attachment_id = a.id)",
    )
    .bind(hash)
    .fetch_optional(&mut *conn)
    .await?;
    Ok(row.is_some_and(|(_, relpath)| !ctx.attachments().join(relpath).is_file()))
}

fn staged_already(placements: &[Placement], attachment_id: &str, thumbnail: bool) -> bool {
    placements.iter().any(|placement| {
        placement.attachment_id == attachment_id && placement.thumbnail == thumbnail
    })
}

pub(super) async fn stage_saved_thumbnails(
    ctx: &WriteContext<'_>,
    conn: &mut SqliteConnection,
    files: &[PortableFile],
    placements: &mut Vec<Placement>,
) -> SessionResult<()> {
    for file in files {
        let (Some(bytes), Some(record)) = (&file.thumbnail, &file.record.thumbnail) else {
            continue;
        };
        let attachment_id: String =
            sqlx::query_scalar("SELECT id FROM attachments WHERE content_hash = $1")
                .bind(&file.record.content_hash)
                .fetch_one(&mut *conn)
                .await?;
        let present: Option<String> = sqlx::query_scalar(
            "SELECT storage_relpath FROM attachment_thumbs WHERE attachment_id = $1",
        )
        .bind(&attachment_id)
        .fetch_optional(&mut *conn)
        .await?;
        if staged_already(placements, &attachment_id, true)
            || present.is_some_and(|relpath| ctx.attachments().join(relpath).is_file())
        {
            continue;
        }
        let relpath = crate::storage_paths::thumbnail_relpath(&file.record.content_hash);
        sqlx::query(
            "INSERT OR REPLACE INTO attachment_thumbs
               (attachment_id, mime_type, byte_size, width, height, storage_relpath, content_sha256)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(&attachment_id)
        .bind(&record.mime_type)
        .bind(bytes.len() as i64)
        .bind(record.width)
        .bind(record.height)
        .bind(&relpath)
        .bind(crate::thumbnail_hash::of_bytes(bytes))
        .execute(&mut *conn)
        .await?;
        let staged = vault_files::restore_thumb_path(ctx.attachments(), &attachment_id)
            .map_err(SessionError::Files)?;
        if let Some(parent) = staged.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&staged, &bytes[..])?;
        placements.push(Placement {
            attachment_id,
            relpath,
            content_hash: file.record.content_hash.clone(),
            mime_type: record.mime_type.clone(),
            thumbnail: true,
        });
    }
    Ok(())
}

pub(super) async fn stage_plain_copies(
    ctx: &WriteContext<'_>,
    conn: &mut SqliteConnection,
    files: &[PortableFile],
    to_place: &[String],
    placements: &mut Vec<Placement>,
) -> SessionResult<()> {
    let bytes: BTreeMap<&str, &PortableFile> = files
        .iter()
        .map(|file| (file.record.content_hash.as_str(), file))
        .collect();
    for hash in to_place {
        let Some(file) = bytes.get(hash.as_str()) else {
            return Err(invalid("A file to put back has no readable copy"));
        };
        let (attachment_id, relpath): (String, String) =
            sqlx::query_as("SELECT id, storage_relpath FROM attachments WHERE content_hash = $1")
                .bind(hash)
                .fetch_one(&mut *conn)
                .await?;
        if staged_already(placements, &attachment_id, false) {
            continue;
        }
        let staged = vault_files::restore_path(ctx.attachments(), &attachment_id)
            .map_err(SessionError::Files)?;
        write_plain_copy(&file.original, staged, &file.record.content_hash).await?;
        placements.push(Placement {
            attachment_id,
            relpath,
            content_hash: file.record.content_hash.clone(),
            mime_type: file.record.mime_type.clone(),
            thumbnail: false,
        });
    }
    Ok(())
}

pub(super) async fn add_thumbnails(ctx: &WriteContext<'_>, extracted: &[Extracted]) {
    for item in extracted {
        for file in &item.files {
            let saved = file.thumbnail.is_some() && file.record.thumbnail.is_some();
            if saved || !is_thumbnail_supported(&file.record.mime_type) {
                continue;
            }
            if let Err(error) = add_thumbnail(ctx, file).await {
                log::warn!("[vault_write] thumbnail for a moved file was not made: {error}");
            }
        }
    }
}

async fn add_thumbnail(ctx: &WriteContext<'_>, file: &PortableFile) -> Result<(), String> {
    let (bytes, width, height) = library_thumbnail(file)?;
    store_thumbnail(
        ctx.pool,
        ctx.attachments(),
        &file.record.content_hash,
        &bytes,
        width,
        height,
    )
    .await
}

fn library_thumbnail(file: &PortableFile) -> Result<(Vec<u8>, i64, i64), String> {
    if let (Some(bytes), Some(record)) = (&file.thumbnail, &file.record.thumbnail) {
        let width = record.width.unwrap_or_default();
        let height = record.height.unwrap_or_default();
        return Ok((bytes.to_vec(), width, height));
    }
    let Original::Source(source) = &file.original else {
        return Err("the original is not readable".to_string());
    };
    let original = source
        .read_all(THUMBNAIL_SOURCE_LIMIT)
        .map_err(|e| e.to_string())?;
    let (bytes, width, height) = generate_thumbnail(&original, &file.record.mime_type)?;
    Ok((bytes, width as i64, height as i64))
}

async fn relink_body_files(
    conn: &mut SqliteConnection,
    copy: &MemoryAggregateV1,
) -> SessionResult<()> {
    let Some(body) = copy.memory.body.as_deref() else {
        return Ok(());
    };
    let mut ids = BTreeMap::new();
    for file in &copy.files {
        let id: Option<String> =
            sqlx::query_scalar("SELECT id FROM attachments WHERE content_hash = $1")
                .bind(&file.content_hash)
                .fetch_optional(&mut *conn)
                .await?;
        if let Some(id) = id {
            ids.insert(file.content_hash.clone(), id);
        }
    }
    let Some(relinked) =
        crate::attachment_url::rewrite_attachment_refs(body, |hash| ids.get(hash).cloned())
    else {
        return Ok(());
    };
    sqlx::query("UPDATE memories SET body = $1 WHERE id = $2")
        .bind(relinked)
        .bind(&copy.memory.id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}
