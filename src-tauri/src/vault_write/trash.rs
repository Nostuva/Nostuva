use std::collections::BTreeSet;

use super::commit::Prepared;
use super::context::WriteContext;
use super::garbage::{collect_garbage, Collected};
use super::now_ms;
use super::save::{
    open_write, refuse_conflicted, write_and_advance, Change, OpenWrite, WriteOutcome,
};
use super::seal::{seal_tombstone, seal_version, Draft};
use crate::vault_session::{
    MediaTable, ProjectedMemory, SessionEpoch, SessionError, SessionResult, Sessions,
};

pub const TRASH_RETENTION_MS: i64 = 30 * 86_400_000;

pub async fn trash_memories(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    space_id: &str,
    epoch: Option<SessionEpoch>,
    memory_ids: &[String],
) -> SessionResult<WriteOutcome> {
    let open = open_write(sessions, space_id, epoch).await?;
    refuse_conflicted(&open.session.projection, memory_ids)?;
    let now = now_ms();
    let found = distinct(memory_ids)
        .into_iter()
        .map(|id| {
            open.session
                .projection
                .get(&id)
                .ok_or(SessionError::NotFound("memory"))
        })
        .collect::<SessionResult<Vec<_>>>()?;
    move_between_states(ctx, sessions, &open, found, |_| Some(now)).await
}

pub async fn restore_memories(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    space_id: &str,
    epoch: Option<SessionEpoch>,
    memory_ids: &[String],
) -> SessionResult<WriteOutcome> {
    let open = open_write(sessions, space_id, epoch).await?;
    refuse_conflicted(&open.session.projection, memory_ids)?;
    let found = distinct(memory_ids)
        .into_iter()
        .map(|id| {
            open.session
                .projection
                .get_trashed(&id)
                .ok_or(SessionError::NotFound("trashed memory"))
        })
        .collect::<SessionResult<Vec<_>>>()?;
    move_between_states(ctx, sessions, &open, found, |_| None).await
}

pub async fn delete_trashed(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    space_id: &str,
    epoch: Option<SessionEpoch>,
    memory_ids: &[String],
) -> SessionResult<WriteOutcome> {
    let open = open_write(sessions, space_id, epoch).await?;
    refuse_conflicted(&open.session.projection, memory_ids)?;
    let found = distinct(memory_ids)
        .into_iter()
        .map(|id| {
            open.session
                .projection
                .get_trashed(&id)
                .ok_or(SessionError::NotFound("trashed memory"))
        })
        .collect::<SessionResult<Vec<_>>>()?;
    let outcome = tombstone_all(ctx, sessions, &open, found).await;
    drop(open);
    sweep_after_delete(ctx, sessions, space_id, epoch).await;
    outcome
}

pub async fn purge_expired(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    space_id: &str,
    epoch: Option<SessionEpoch>,
    now: i64,
) -> SessionResult<Vec<String>> {
    let open = open_write(sessions, space_id, epoch).await?;
    let expired: Vec<&ProjectedMemory> = open
        .session
        .projection
        .trashed()
        .filter(|memory| !memory.conflicted && is_expired(memory, now))
        .collect();
    if expired.is_empty() {
        return Ok(Vec::new());
    }
    tombstone_all(ctx, sessions, &open, expired)
        .await
        .map(|outcome| outcome.memory_ids)
}

#[cfg(debug_assertions)]
pub async fn age_trash_for_dev(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    space_id: &str,
    epoch: Option<SessionEpoch>,
    days: i64,
) -> SessionResult<Vec<String>> {
    let open = open_write(sessions, space_id, epoch).await?;
    let found: Vec<&ProjectedMemory> = open.session.projection.trashed().collect();
    if found.is_empty() {
        return Ok(Vec::new());
    }
    let shift = days.saturating_mul(86_400_000);
    move_between_states(ctx, sessions, &open, found, |memory| {
        memory
            .aggregate
            .memory
            .deleted_at
            .map(|trashed_at| trashed_at - shift)
    })
    .await
    .map(|outcome| outcome.memory_ids)
}

pub struct Tidied {
    pub purged: Vec<String>,
    pub collected: Collected,
}

pub async fn tidy_after_unlock(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    space_id: &str,
    epoch: Option<SessionEpoch>,
    now: i64,
) -> SessionResult<Tidied> {
    let purged = purge_expired(ctx, sessions, space_id, epoch, now).await?;
    let collected = collect_garbage(ctx, sessions, space_id, epoch).await?;
    Ok(Tidied { purged, collected })
}

pub fn is_expired(memory: &ProjectedMemory, now: i64) -> bool {
    memory
        .aggregate
        .memory
        .deleted_at
        .is_some_and(|trashed_at| now.saturating_sub(trashed_at) >= TRASH_RETENTION_MS)
}

fn distinct(memory_ids: &[String]) -> Vec<String> {
    let mut seen = BTreeSet::new();
    memory_ids
        .iter()
        .filter(|id| seen.insert(id.as_str()))
        .cloned()
        .collect()
}

async fn move_between_states(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    open: &OpenWrite,
    found: Vec<&ProjectedMemory>,
    deleted_at: impl Fn(&ProjectedMemory) -> Option<i64>,
) -> SessionResult<WriteOutcome> {
    let mut prepared = Prepared::empty();
    let mut upserts = Vec::new();
    for existing in &found {
        let lineage = &existing.lineage;
        let mut aggregate = existing.aggregate.clone();
        aggregate.memory.deleted_at = deleted_at(existing);
        let sealed = seal_version(
            ctx,
            &open.key,
            Draft {
                aggregate,
                new_files: Vec::new(),
                kept_refs: lineage.object_refs.clone(),
            },
            Some(lineage),
        )
        .await?;
        prepared.absorb(sealed.prepared);
        upserts.push(sealed.projected);
    }
    let memory_ids = ids_of(&found);
    write_and_advance(ctx, sessions, &open.session, prepared, |_| {
        Change::memories(upserts, Vec::new())
    })
    .await
    .map(|session| WriteOutcome {
        memory_ids,
        session,
    })
}

async fn tombstone_all(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    open: &OpenWrite,
    found: Vec<&ProjectedMemory>,
) -> SessionResult<WriteOutcome> {
    let memory_ids = ids_of(&found);
    let mut prepared = Prepared::empty();
    for existing in &found {
        prepared.blobs.push(seal_tombstone(
            ctx,
            &open.key,
            &existing.aggregate.memory.id,
            &existing.lineage,
        )?);
    }
    let still_referenced: BTreeSet<String> = open
        .session
        .projection
        .including_trashed()
        .filter(|other| !memory_ids.contains(&other.aggregate.memory.id))
        .flat_map(|other| other.lineage.object_refs.iter())
        .map(|reference| reference.object_id.to_hex())
        .collect();
    let dropped_media: Vec<String> = found
        .iter()
        .flat_map(|memory| memory.lineage.object_refs.iter())
        .map(|reference| reference.object_id.to_hex())
        .filter(|media_id| !still_referenced.contains(media_id))
        .collect();
    let removed = memory_ids.clone();
    write_and_advance(
        ctx,
        sessions,
        &open.session,
        prepared,
        |media: &mut MediaTable| {
            for media_id in &dropped_media {
                media.remove(media_id);
            }
            Change::memories(Vec::new(), removed)
        },
    )
    .await
    .map(|session| WriteOutcome {
        memory_ids,
        session,
    })
}

fn ids_of(found: &[&ProjectedMemory]) -> Vec<String> {
    found
        .iter()
        .map(|memory| memory.aggregate.memory.id.clone())
        .collect()
}

async fn sweep_after_delete(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    space_id: &str,
    epoch: Option<SessionEpoch>,
) {
    if let Err(error) = collect_garbage(ctx, sessions, space_id, epoch).await {
        log::warn!("[vault_trash] sealed files of a deleted memory are still stored: {error}");
    }
}
