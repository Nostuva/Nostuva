use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::{Duration, SystemTime};

use sqlx::{SqliteConnection, SqlitePool};

use super::commit::{begin_immediate, settle};
use super::context::WriteContext;
use super::now_ms;
use super::save::open_write;
use crate::vault::{
    blob_ids, get_blob, open_memory, open_profile, BlobId, GcList, ObjectId, ObjectRef,
    SealedMemory, SealedProfile, UnlockedSpace,
};
use crate::vault_files;
use crate::vault_locks::files_held_by;
use crate::vault_session::{SessionEpoch, SessionError, SessionResult, Sessions};

pub const ORPHAN_FILE_MIN_AGE: Duration = Duration::from_secs(60 * 60);
const PLAN_ATTEMPTS: usize = 3;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct GarbagePlan {
    pub examined_blobs: Vec<BlobId>,
    pub obsolete_blobs: Vec<BlobId>,
    pub obsolete_objects: Vec<ObjectId>,
    pub objects_were_swept: bool,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Collected {
    pub removed_blobs: Vec<BlobId>,
    pub removed_objects: Vec<ObjectId>,
    pub removed_orphan_files: usize,
    pub objects_were_swept: bool,
}

impl Collected {
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn gc_list(&self, space_id: crate::vault::SpaceId) -> GcList {
        let mut obsolete_blobs = self.removed_blobs.clone();
        obsolete_blobs.sort();
        GcList {
            space_id,
            issued_at: now_ms(),
            obsolete_blobs,
        }
    }
}

pub(super) struct Opened {
    pub memories: Vec<(BlobId, SealedMemory)>,
    pub profiles: Vec<(BlobId, SealedProfile)>,
    pub unreadable: usize,
}

pub struct Retention<'a> {
    pub attachments: &'a Path,
    pub unreferenced_min_age: Duration,
}

pub async fn plan_garbage(
    conn: &mut SqliteConnection,
    unlocked: &UnlockedSpace,
    retention: &Retention<'_>,
) -> SessionResult<GarbagePlan> {
    let examined_blobs = blob_ids(conn, unlocked.space_id()).await?;
    let opened = open_all(conn, unlocked, &examined_blobs).await?;
    let (retained_memories, superseded_memories) = split_memory_versions(&opened.memories);
    let (retained_profiles, superseded_profiles) = split_profiles(&opened.profiles);
    let mut held_hashes = held_hashes_of(conn, unlocked).await?;
    for reference in retained_memories
        .iter()
        .flat_map(|m| m.header.object_refs.iter())
        .chain(retained_profiles.iter().flat_map(|p| p.object_refs.iter()))
    {
        held_hashes.remove(&reference.content_hash);
    }
    let (pinned_memories, obsolete_memories) = superseded_memories
        .into_iter()
        .partition::<Vec<_>, _>(|(_, memory)| {
            carries_held_file(&memory.header.object_refs, &held_hashes)
        });
    let (pinned_profiles, obsolete_profiles) = superseded_profiles
        .into_iter()
        .partition::<Vec<_>, _>(|(_, profile)| {
            carries_held_file(&profile.object_refs, &held_hashes)
        });
    let mut obsolete_blobs: Vec<BlobId> = obsolete_memories
        .iter()
        .map(|(blob_id, _)| *blob_id)
        .chain(obsolete_profiles.iter().map(|(blob_id, _)| *blob_id))
        .collect();
    obsolete_blobs.sort();

    let objects_were_swept = opened.unreadable == 0;
    let obsolete_objects = if objects_were_swept {
        let kept = referenced_objects(
            retained_memories
                .iter()
                .map(|m| &m.header.object_refs)
                .chain(pinned_memories.iter().map(|(_, m)| &m.header.object_refs)),
            retained_profiles
                .iter()
                .map(|p| &p.object_refs)
                .chain(pinned_profiles.iter().map(|(_, p)| &p.object_refs)),
        );
        let dropped = referenced_objects(
            obsolete_memories.iter().map(|(_, m)| &m.header.object_refs),
            obsolete_profiles.iter().map(|(_, p)| &p.object_refs),
        );
        let journaled: std::collections::BTreeSet<String> = sqlx::query_scalar(
            "SELECT object_id FROM vault_restore_journal WHERE vault_space_id = $1 AND placed IN (0, 2)",
        )
        .bind(unlocked.space_id().to_hex())
        .fetch_all(&mut *conn)
        .await?
        .into_iter()
        .collect();
        stored_objects(conn, unlocked)
            .await?
            .into_iter()
            .filter(|object| !kept.contains(object))
            .filter(|object| !journaled.contains(&object.to_hex()))
            .filter(|object| {
                dropped.contains(object)
                    || is_older_than(
                        retention.attachments,
                        &object.to_hex(),
                        retention.unreferenced_min_age,
                    )
            })
            .collect()
    } else {
        Vec::new()
    };
    Ok(GarbagePlan {
        examined_blobs,
        obsolete_blobs,
        obsolete_objects,
        objects_were_swept,
    })
}

pub(super) async fn open_all(
    conn: &mut SqliteConnection,
    unlocked: &UnlockedSpace,
    ids: &[BlobId],
) -> SessionResult<Opened> {
    let mut opened = Opened {
        memories: Vec::new(),
        profiles: Vec::new(),
        unreadable: 0,
    };
    for blob_id in ids {
        let Some(bytes) = get_blob(conn, *blob_id).await? else {
            continue;
        };
        if let Ok(memory) = open_memory(unlocked, &bytes) {
            opened.memories.push((*blob_id, memory));
        } else if let Ok(profile) = open_profile(unlocked, &bytes) {
            opened.profiles.push((*blob_id, profile));
        } else {
            opened.unreadable += 1;
        }
    }
    Ok(opened)
}

fn split_memory_versions(
    versions: &[(BlobId, SealedMemory)],
) -> (Vec<&SealedMemory>, Vec<(BlobId, &SealedMemory)>) {
    let mut by_memory: BTreeMap<&str, Vec<&(BlobId, SealedMemory)>> = BTreeMap::new();
    for version in versions {
        by_memory
            .entry(version.1.header.memory_id.as_str())
            .or_default()
            .push(version);
    }
    let mut retained = Vec::new();
    let mut obsolete = Vec::new();
    for group in by_memory.into_values() {
        let superseded: Vec<bool> = group
            .iter()
            .map(|(_, version)| group.iter().any(|(_, other)| other.supersedes(version)))
            .collect();
        for ((blob_id, version), is_superseded) in group.into_iter().zip(superseded) {
            if is_superseded {
                obsolete.push((*blob_id, version));
            } else {
                retained.push(version);
            }
        }
    }
    (retained, obsolete)
}

fn split_profiles(
    profiles: &[(BlobId, SealedProfile)],
) -> (Vec<&SealedProfile>, Vec<(BlobId, &SealedProfile)>) {
    let mut retained = Vec::new();
    let mut obsolete = Vec::new();
    for (blob_id, profile) in profiles {
        if profiles
            .iter()
            .any(|(_, candidate)| candidate.supersedes(profile))
        {
            obsolete.push((*blob_id, profile));
        } else {
            retained.push(profile);
        }
    }
    (retained, obsolete)
}

fn referenced_objects<'a>(
    from_memories: impl Iterator<Item = &'a Vec<ObjectRef>>,
    from_profiles: impl Iterator<Item = &'a Vec<ObjectRef>>,
) -> BTreeSet<ObjectId> {
    from_memories
        .chain(from_profiles)
        .flatten()
        .map(|reference| reference.object_id)
        .collect()
}

async fn held_hashes_of(
    conn: &mut SqliteConnection,
    unlocked: &UnlockedSpace,
) -> SessionResult<BTreeSet<String>> {
    Ok(files_held_by(conn, &unlocked.space_id().to_hex())
        .await?
        .into_iter()
        .map(|file| file.content_hash)
        .collect())
}

fn carries_held_file(references: &[ObjectRef], held_hashes: &BTreeSet<String>) -> bool {
    references
        .iter()
        .any(|reference| held_hashes.contains(&reference.content_hash))
}

async fn stored_objects(
    conn: &mut SqliteConnection,
    unlocked: &UnlockedSpace,
) -> SessionResult<Vec<ObjectId>> {
    let ids: Vec<String> =
        sqlx::query_scalar("SELECT object_id FROM vault_objects WHERE space_id = $1")
            .bind(unlocked.space_id().to_hex())
            .fetch_all(&mut *conn)
            .await?;
    ids.iter()
        .map(|id| ObjectId::parse(id).map_err(SessionError::from))
        .collect()
}

pub async fn collect_garbage(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    space_id: &str,
    epoch: Option<SessionEpoch>,
) -> SessionResult<Collected> {
    let open = open_write(sessions, space_id, epoch).await?;
    let retention = Retention {
        attachments: ctx.attachments(),
        unreferenced_min_age: ORPHAN_FILE_MIN_AGE,
    };
    let mut collected =
        remove_planned(ctx, &open.key, &retention, || open.session.ensure_open()).await?;
    collected.removed_orphan_files =
        sweep_orphan_objects(ctx.pool, ctx.attachments(), ORPHAN_FILE_MIN_AGE).await?;
    Ok(collected)
}

#[cfg(test)]
pub async fn collect_garbage_aged(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    space_id: &str,
    epoch: Option<SessionEpoch>,
    min_age: Duration,
) -> SessionResult<Collected> {
    let open = open_write(sessions, space_id, epoch).await?;
    let retention = Retention {
        attachments: ctx.attachments(),
        unreferenced_min_age: min_age,
    };
    let mut collected =
        remove_planned(ctx, &open.key, &retention, || open.session.ensure_open()).await?;
    collected.removed_orphan_files =
        sweep_orphan_objects(ctx.pool, ctx.attachments(), min_age).await?;
    Ok(collected)
}

pub(super) async fn collect_retired(
    ctx: &WriteContext<'_>,
    unlocked: &UnlockedSpace,
) -> SessionResult<Collected> {
    let retention = Retention {
        attachments: ctx.attachments(),
        unreferenced_min_age: ORPHAN_FILE_MIN_AGE,
    };
    remove_planned(ctx, unlocked, &retention, || Ok(())).await
}

async fn remove_planned(
    ctx: &WriteContext<'_>,
    unlocked: &UnlockedSpace,
    retention: &Retention<'_>,
    still_open: impl Fn() -> SessionResult<()>,
) -> SessionResult<Collected> {
    for _ in 0..PLAN_ATTEMPTS {
        let mut conn = ctx.pool.acquire().await?;
        let plan = plan_garbage(&mut conn, unlocked, retention).await?;
        if plan.obsolete_blobs.is_empty() && plan.obsolete_objects.is_empty() {
            return Ok(Collected {
                objects_were_swept: plan.objects_were_swept,
                ..Collected::default()
            });
        }
        begin_immediate(&mut conn).await?;
        let outcome = apply_plan(&mut conn, unlocked, &plan, &still_open).await;
        match settle(&mut conn, outcome).await? {
            Some(collected) => {
                remove_object_files(ctx.pool, ctx.attachments(), &collected.removed_objects).await;
                return Ok(collected);
            }
            None => continue,
        }
    }
    Err(SessionError::Invalid(
        "the vault kept changing while it was being cleaned up; try again".to_string(),
    ))
}

pub(super) async fn apply_plan(
    conn: &mut SqliteConnection,
    unlocked: &UnlockedSpace,
    plan: &GarbagePlan,
    still_open: &impl Fn() -> SessionResult<()>,
) -> SessionResult<Option<Collected>> {
    still_open()?;
    if blob_ids(conn, unlocked.space_id()).await? != plan.examined_blobs {
        return Ok(None);
    }
    let space = unlocked.space_id().to_hex();
    for blob_id in &plan.obsolete_blobs {
        sqlx::query("DELETE FROM vault_blobs WHERE blob_id = $1 AND space_id = $2")
            .bind(blob_id.to_hex())
            .bind(&space)
            .execute(&mut *conn)
            .await?;
    }
    for object_id in &plan.obsolete_objects {
        sqlx::query("DELETE FROM vault_objects WHERE object_id = $1 AND space_id = $2")
            .bind(object_id.to_hex())
            .bind(&space)
            .execute(&mut *conn)
            .await?;
    }
    Ok(Some(Collected {
        removed_blobs: plan.obsolete_blobs.clone(),
        removed_objects: plan.obsolete_objects.clone(),
        removed_orphan_files: 0,
        objects_were_swept: plan.objects_were_swept,
    }))
}

async fn remove_object_files(pool: &SqlitePool, attachments: &Path, object_ids: &[ObjectId]) {
    for object_id in object_ids {
        let Ok(relpath) = vault_files::object_relpath(&object_id.to_hex()) else {
            continue;
        };
        if !matches!(crate::sync::snapshots::holds::is_held(pool, &object_id.to_hex()).await, Ok(false)) {
            continue;
        }
        if let Err(error) = vault_files::remove_file_and_empty_parents(attachments, &relpath) {
            log::warn!("[vault_gc] could not remove a sealed object: {error}");
        }
    }
}

pub async fn sweep_orphan_objects(
    pool: &SqlitePool,
    attachments: &Path,
    min_age: Duration,
) -> SessionResult<usize> {
    let known: BTreeSet<String> = sqlx::query_scalar("SELECT object_id FROM vault_objects")
        .fetch_all(pool)
        .await?
        .into_iter()
        .collect();
    let mut removed = 0;
    for object_id in vault_files::published_object_ids(attachments).map_err(SessionError::Files)? {
        if known.contains(&object_id)
            || !is_older_than(attachments, &object_id, min_age)
            || crate::sync::snapshots::holds::is_held(pool, &object_id).await?
        {
            continue;
        }
        let relpath = vault_files::object_relpath(&object_id).map_err(SessionError::Files)?;
        vault_files::remove_file_and_empty_parents(attachments, &relpath)
            .map_err(SessionError::Files)?;
        removed += 1;
    }
    Ok(removed)
}

fn is_older_than(attachments: &Path, object_id: &str, min_age: Duration) -> bool {
    let Ok(path) = vault_files::object_path(attachments, object_id) else {
        return false;
    };
    std::fs::metadata(path)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|modified| SystemTime::now().duration_since(modified).ok())
        .is_some_and(|age| age >= min_age)
}
