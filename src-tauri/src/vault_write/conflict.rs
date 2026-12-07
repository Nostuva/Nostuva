use std::path::Path;
use std::sync::Arc;

use sqlx::SqliteConnection;

use super::commit::{begin_immediate, discard_staged, publish_staged, store, Prepared};
use super::context::WriteContext;
use super::files::{open_sealed_thumbnail, sealed_source, Original, PortableFile};
use super::header::{successor_header, Content};
use super::save::{next_position, open_write, OpenWrite};
use super::seal::{seal_version, Draft};
use super::{fresh_id, now_ms};
use crate::aggregate::{MemoryAggregateV1, Package, SpaceMembershipRecord};
use crate::sync::resolution::{
    Choice, Outcome, Pick, Refresh, Resolution, ResolutionError, ResolutionResult,
};
use crate::sync::versions::remap_memory_ids;
use crate::vault::{seal_memory, ObjectRef, ObjectRole, SealedMemory, UnlockedSpace};
use crate::vault_conflicts::{
    entries_for_memory, heads, identity_of, load_versions, open_record, row_by_id, scan_with,
};
use crate::vault_files;
use crate::vault_session::{
    load_sealed, thumbnail_of, Lineage, Projection, Session, SessionEpoch, Sessions,
};

pub async fn resolve_protected(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    space_id: &str,
    epoch: Option<SessionEpoch>,
    pick: Pick<'_>,
) -> ResolutionResult<Outcome> {
    let Pick {
        conflict_id,
        expected_local,
        expected_remote,
        choice,
    } = pick;
    let open = open_write(sessions, space_id, epoch).await?;
    let mut conn = ctx.pool.acquire().await?;
    let known = row_by_id(&mut conn, conflict_id).await?;
    if known.as_ref().is_some_and(|row| row.space_id != space_id) {
        return Err(ResolutionError::UnknownConflict(conflict_id.to_string()));
    }
    begin_immediate(&mut conn).await?;
    let versions = match refreshed_versions(&mut conn, &open, ctx).await {
        Ok(versions) => versions,
        Err(error) => return rollback_with(&mut conn, error).await,
    };
    sqlx::query("COMMIT").execute(&mut *conn).await?;

    let Some(row) = row_by_id(&mut conn, conflict_id).await? else {
        return Ok(stale(conflict_id, Vec::new()));
    };
    let record = open_record(&open.key, &row.bytes)?;
    if record.local_version_id != expected_local || record.remote_version_id != expected_remote {
        let current =
            entries_for_memory(&mut conn, &open.key, ctx.device, &record.memory_id).await?;
        return Ok(stale(conflict_id, current));
    }

    let group = versions
        .get(&record.memory_id)
        .ok_or(ResolutionError::ContentUnavailable("local"))?;
    let current_heads = heads(group);
    let find = |id: &str| {
        current_heads
            .iter()
            .copied()
            .find(|h| h.header.version_id == id)
    };
    let local =
        find(&record.local_version_id).ok_or(ResolutionError::ContentUnavailable("local"))?;
    let remote =
        find(&record.remote_version_id).ok_or(ResolutionError::ContentUnavailable("remote"))?;
    let covered = [identity_of(local), identity_of(remote)];
    let parents: Vec<&SealedMemory> = current_heads
        .iter()
        .copied()
        .filter(|head| covered.contains(&identity_of(head)))
        .collect();

    let chosen = if choice == Choice::Theirs {
        remote
    } else {
        local
    };
    require_files(ctx.attachments(), &chosen.header.object_refs)?;
    let copies = choice == Choice::Both && remote.aggregate.is_some();
    if copies {
        require_files(ctx.attachments(), &remote.header.object_refs)?;
    }

    let resolution = seal_resolution(ctx, &open, &record.memory_id, &parents, chosen)?;
    let mut prepared = Prepared {
        blobs: vec![resolution.blob],
        objects: Vec::new(),
        private_spaces: Default::default(),
    };
    let mut copy_memory_id = None;
    if copies {
        let copy = seal_copy(ctx, &open, remote).await?;
        copy_memory_id = Some(copy.memory_id);
        prepared.absorb(copy.prepared);
    }

    commit(ctx, &mut conn, &open, &prepared)
        .await
        .inspect_err(|_| {
            discard_staged(ctx.attachments(), &prepared.objects);
        })?;
    publish_staged(ctx.attachments(), &prepared.objects)?;
    advance_projection(sessions, &open.session, &open.key, &mut conn).await?;
    Ok(Outcome::Resolved {
        resolution: Resolution {
            conflict_id: conflict_id.to_string(),
            memory_id: record.memory_id.clone(),
            resolution_version_id: resolution.version_id,
            copy_memory_id,
            deleted_memory: chosen.header.tombstone,
        },
    })
}

fn stale(conflict_id: &str, current: Vec<crate::sync::resolution::ConflictEntry>) -> Outcome {
    Outcome::Stale {
        refresh: Refresh {
            conflict_id: conflict_id.to_string(),
            current,
        },
    }
}

async fn rollback_with<T>(
    conn: &mut SqliteConnection,
    error: ResolutionError,
) -> ResolutionResult<T> {
    let _ = sqlx::query("ROLLBACK").execute(&mut *conn).await;
    Err(error)
}

async fn refreshed_versions(
    conn: &mut SqliteConnection,
    open: &OpenWrite,
    ctx: &WriteContext<'_>,
) -> ResolutionResult<crate::vault_conflicts::VersionsByMemory> {
    let versions = load_versions(conn, &open.key).await?;
    scan_with(conn, &open.key, ctx.device, &versions).await?;
    Ok(versions)
}

fn require_files(attachments: &Path, references: &[ObjectRef]) -> ResolutionResult<()> {
    let missing = references
        .iter()
        .filter(|reference| {
            vault_files::object_path(attachments, &reference.object_id.to_hex())
                .map_or(true, |path| !path.is_file())
        })
        .count();
    if missing == 0 {
        Ok(())
    } else {
        Err(ResolutionError::FilesUnavailable { missing })
    }
}

struct SealedResolution {
    blob: Vec<u8>,
    version_id: String,
}

fn seal_resolution(
    ctx: &WriteContext<'_>,
    open: &OpenWrite,
    memory_id: &str,
    parents: &[&SealedMemory],
    chosen: &SealedMemory,
) -> ResolutionResult<SealedResolution> {
    let lineage = Lineage {
        versions: parents
            .iter()
            .map(|parent| {
                (
                    parent.header.version_id.clone(),
                    parent.header.vector.clone(),
                )
            })
            .collect(),
        object_refs: Vec::new(),
    };
    let now = now_ms();
    let (content, updated_at) = match (&chosen.aggregate, &chosen.header.content_hash) {
        (Some(_), Some(hash)) if !chosen.header.tombstone => (
            Content::Live {
                content_hash: hash.clone(),
                object_refs: chosen.header.object_refs.clone(),
            },
            chosen.header.memory_updated_at,
        ),
        _ => (Content::Tombstone, now),
    };
    let header = successor_header(
        ctx.device,
        memory_id,
        Some(&lineage),
        content,
        updated_at,
        now,
    )?;
    let version_id = header.version_id.clone();
    let aggregate = if header.tombstone {
        None
    } else {
        chosen.aggregate.clone()
    };
    let blob = seal_memory(&open.key, &SealedMemory { header, aggregate })?;
    Ok(SealedResolution {
        blob: blob.bytes,
        version_id,
    })
}

struct SealedCopy {
    memory_id: String,
    prepared: Prepared,
}

async fn seal_copy(
    ctx: &WriteContext<'_>,
    open: &OpenWrite,
    remote: &SealedMemory,
) -> ResolutionResult<SealedCopy> {
    let source = remote
        .aggregate
        .as_ref()
        .ok_or(ResolutionError::ContentUnavailable("remote"))?;
    let space_id = open.session.space_id().to_string();
    let memory_id = fresh_id();
    let mut copy = remap_memory_ids(source, &memory_id, fresh_id);
    place_copy(&space_id, &open.session, &mut copy);
    let files = reseal_inputs(ctx, &open.key, remote, &copy).await?;
    copy.validate()?;
    let sealed = seal_version(
        ctx,
        &open.key,
        Draft {
            aggregate: copy,
            new_files: files,
            kept_refs: Vec::new(),
        },
        None,
    )
    .await?;
    Ok(SealedCopy {
        memory_id,
        prepared: sealed.prepared,
    })
}

fn place_copy(space_id: &str, session: &Session, copy: &mut MemoryAggregateV1) {
    copy.space_memberships = vec![SpaceMembershipRecord {
        space_id: space_id.to_string(),
        position: Some(next_position(space_id, session)),
        added_at: now_ms(),
    }];
    copy.space_layouts
        .retain(|layout| layout.space_id == space_id);
}

async fn reseal_inputs(
    ctx: &WriteContext<'_>,
    key: &Arc<UnlockedSpace>,
    remote: &SealedMemory,
    copy: &MemoryAggregateV1,
) -> ResolutionResult<Vec<PortableFile>> {
    let references = &remote.header.object_refs;
    let mut files = Vec::with_capacity(copy.files.len());
    for record in &copy.files {
        let original = references
            .iter()
            .find(|r| r.role == ObjectRole::Original && r.content_hash == record.content_hash)
            .ok_or(ResolutionError::FilesUnavailable { missing: 1 })?;
        let source = sealed_source(ctx.attachments(), key, original)?;
        let thumbnail = match thumbnail_of(references, copy, record) {
            Some(reference) => {
                Some(open_sealed_thumbnail(ctx.attachments(), key, reference).await?)
            }
            None => None,
        };
        let mut record = record.clone();
        if thumbnail.is_none() {
            record.thumbnail = None;
        }
        files.push(PortableFile {
            record,
            original: Original::Source(source),
            thumbnail,
        });
    }
    Ok(files)
}

async fn commit(
    ctx: &WriteContext<'_>,
    conn: &mut SqliteConnection,
    open: &OpenWrite,
    prepared: &Prepared,
) -> ResolutionResult<()> {
    begin_immediate(conn).await?;
    let outcome: ResolutionResult<()> = async {
        open.session.ensure_open()?;
        store(conn, prepared).await?;
        let versions = load_versions(conn, &open.key).await?;
        scan_with(conn, &open.key, ctx.device, &versions).await?;
        Ok(())
    }
    .await;
    match outcome {
        Ok(()) => {
            sqlx::query("COMMIT").execute(&mut *conn).await?;
            Ok(())
        }
        Err(error) => rollback_with(conn, error).await,
    }
}

async fn advance_projection(
    sessions: &Sessions,
    session: &Arc<Session>,
    key: &UnlockedSpace,
    conn: &mut SqliteConnection,
) -> ResolutionResult<()> {
    let (input, media) = load_sealed(conn, key).await?;
    let successor = session.successor(Projection::build(input), media);
    let _ = sessions.advance(successor);
    Ok(())
}
