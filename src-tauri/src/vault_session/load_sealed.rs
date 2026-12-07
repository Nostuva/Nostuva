use std::collections::{BTreeMap, BTreeSet};

use sqlx::{Connection, SqliteConnection};

use super::error::{SessionError, SessionResult};
use super::projection::{
    Lineage, MediaEntry, MediaTable, ProjectedMemory, ProjectedSpace, ProjectionInput,
};
use crate::aggregate::{FileRecord, MemoryAggregateV1};
use crate::sync::versions::VersionVector;
use crate::vault::{
    blob_ids, get_blob, open_memory, open_profile, ObjectRef, ObjectRole, SealedMemory,
    SealedProfile, UnlockedSpace,
};

pub async fn load_sealed(
    conn: &mut SqliteConnection,
    unlocked: &UnlockedSpace,
) -> SessionResult<(ProjectionInput, MediaTable)> {
    let mut transaction = conn.begin().await?;
    let loaded = load_sealed_snapshot(&mut transaction, unlocked).await?;
    transaction.commit().await?;
    Ok(loaded)
}

async fn load_sealed_snapshot(
    conn: &mut SqliteConnection,
    unlocked: &UnlockedSpace,
) -> SessionResult<(ProjectionInput, MediaTable)> {
    let space_id = unlocked.space_id();
    let mut versions = Vec::new();
    let mut profiles = Vec::new();
    let mut unreadable_blobs = 0;
    let loaded_ids = blob_ids(conn, space_id).await?;
    let seen_blobs = loaded_ids.iter().map(|id| id.to_hex()).collect();
    let seen_conflicts: Vec<String> =
        sqlx::query_scalar("SELECT conflict_id FROM vault_conflicts WHERE space_id = $1")
            .bind(space_id.to_hex())
            .fetch_all(&mut *conn)
            .await?;
    for blob_id in loaded_ids {
        let Some(bytes) = get_blob(conn, blob_id).await? else {
            continue;
        };
        if let Ok(memory) = open_memory(unlocked, &bytes) {
            versions.push(memory);
        } else if let Ok(profile) = open_profile(unlocked, &bytes) {
            profiles.push(profile);
        } else {
            unreadable_blobs += 1;
        }
    }
    let profile = crate::vault::profile::merge_profiles(profiles)
        .ok_or(SessionError::NotFound("space profile"))?;
    if profile.retired {
        return Err(SessionError::UnknownSpace);
    }

    let mut media = MediaTable::new();
    let memories = heads_of(versions)
        .into_iter()
        .map(|found| project_memory(found, &mut media))
        .collect();
    let space = project_space(&profile, space_id.to_hex(), &mut media);
    Ok((
        ProjectionInput {
            seen_blobs,
            seen_conflicts: seen_conflicts.into_iter().collect(),
            space,
            tags: profile.tags,
            memories,
            unreadable_blobs,
        },
        media,
    ))
}

struct FoundHead {
    shown: SealedMemory,
    all_heads: Vec<(String, VersionVector)>,
    distinct_contents: usize,
}

fn heads_of(versions: Vec<SealedMemory>) -> Vec<FoundHead> {
    let mut by_memory: BTreeMap<String, Vec<SealedMemory>> = BTreeMap::new();
    for version in versions {
        by_memory
            .entry(version.header.memory_id.clone())
            .or_default()
            .push(version);
    }
    by_memory
        .into_values()
        .filter_map(|group| {
            let current: Vec<bool> = group
                .iter()
                .map(|version| !group.iter().any(|other| other.supersedes(version)))
                .collect();
            let mut heads: Vec<SealedMemory> = group
                .into_iter()
                .zip(current)
                .filter_map(|(version, is_head)| is_head.then_some(version))
                .collect();
            heads.sort_by(|a, b| {
                (a.header.memory_updated_at, &a.header.version_id)
                    .cmp(&(b.header.memory_updated_at, &b.header.version_id))
            });
            let all_heads = heads
                .iter()
                .map(|head| (head.header.version_id.clone(), head.header.vector.clone()))
                .collect();
            let distinct_contents = heads
                .iter()
                .map(|head| (head.header.tombstone, head.header.content_hash.clone()))
                .collect::<BTreeSet<_>>()
                .len();
            heads.pop().map(|shown| FoundHead {
                shown,
                all_heads,
                distinct_contents,
            })
        })
        .filter(|found| found.shown.aggregate.is_some() && !found.shown.header.tombstone)
        .collect()
}

fn project_memory(found: FoundHead, media: &mut MediaTable) -> ProjectedMemory {
    let FoundHead {
        shown: head,
        all_heads,
        distinct_contents,
    } = found;
    let conflicted = distinct_contents > 1;
    let aggregate = head.aggregate.expect("heads without content were filtered");
    let mut media_ids = BTreeMap::new();
    let mut thumbnail_ids = BTreeMap::new();
    for file in &aggregate.files {
        if let Some(reference) = original_of(&head.header.object_refs, file) {
            media_ids.insert(
                file.content_hash.clone(),
                register(media, reference, &file.mime_type),
            );
        }
        let thumbnail = thumbnail_of(&head.header.object_refs, &aggregate, file);
        if let (Some(reference), Some(record)) = (thumbnail, &file.thumbnail) {
            thumbnail_ids.insert(
                file.content_hash.clone(),
                register(media, reference, &record.mime_type),
            );
        }
    }
    ProjectedMemory {
        aggregate,
        media_ids,
        thumbnail_ids,
        conflicted,
        lineage: Lineage {
            versions: all_heads,
            object_refs: head.header.object_refs,
        },
    }
}

pub(crate) fn project_space(
    profile: &SealedProfile,
    space_id: String,
    media: &mut MediaTable,
) -> ProjectedSpace {
    let descriptor = &profile.space;
    let image_media_id = descriptor.image.as_ref().and_then(|image| {
        let reference = original_of(&profile.object_refs, image)?;
        Some(register(media, reference, &image.mime_type))
    });
    ProjectedSpace {
        id: space_id,
        automatic: profile.automatic,
        slug: descriptor.slug.clone(),
        name: descriptor.name.clone(),
        icon: descriptor.icon.clone(),
        image_media_id,
        backdrop: descriptor.backdrop.clone(),
        locked_tags: descriptor.locked_tags.clone(),
        created_at: descriptor.created_at,
        updated_at: descriptor.updated_at,
    }
}

fn original_of<'a>(references: &'a [ObjectRef], file: &FileRecord) -> Option<&'a ObjectRef> {
    references
        .iter()
        .find(|r| r.role == ObjectRole::Original && r.content_hash == file.content_hash)
}

pub fn thumbnail_of<'a>(
    references: &'a [ObjectRef],
    aggregate: &MemoryAggregateV1,
    file: &FileRecord,
) -> Option<&'a ObjectRef> {
    let thumbnails = || {
        references
            .iter()
            .filter(|r| r.role == ObjectRole::Thumbnail)
    };
    if let Some(linked) = thumbnails().find(|r| r.content_hash == file.content_hash) {
        return Some(linked);
    }
    let owners_hashes: BTreeSet<&str> = aggregate
        .files
        .iter()
        .map(|candidate| candidate.content_hash.as_str())
        .collect();
    let unlinked: Vec<&ObjectRef> = thumbnails()
        .filter(|r| !owners_hashes.contains(r.content_hash.as_str()))
        .collect();
    let with_thumbnail = aggregate
        .files
        .iter()
        .filter(|candidate| candidate.thumbnail.is_some())
        .count();
    match (
        unlinked.as_slice(),
        with_thumbnail,
        file.thumbnail.is_some(),
    ) {
        ([only], 1, true) => Some(only),
        _ => None,
    }
}

fn register(media: &mut MediaTable, reference: &ObjectRef, mime_type: &str) -> String {
    let media_id = reference.object_id.to_hex();
    media.insert(
        media_id.clone(),
        MediaEntry {
            mime_type: mime_type.to_string(),
            plaintext_len: reference.plaintext_len,
            object_id: reference.object_id,
            role: reference.role,
        },
    );
    media_id
}

pub fn project_single_head(version: SealedMemory) -> (ProjectedMemory, MediaTable) {
    let all_heads = vec![(
        version.header.version_id.clone(),
        version.header.vector.clone(),
    )];
    let mut media = MediaTable::new();
    let projected = project_memory(
        FoundHead {
            shown: version,
            all_heads,
            distinct_contents: 1,
        },
        &mut media,
    );
    (projected, media)
}

pub async fn latest_profile(
    conn: &mut SqliteConnection,
    unlocked: &UnlockedSpace,
) -> SessionResult<SealedProfile> {
    let mut profiles = Vec::new();
    for blob_id in blob_ids(conn, unlocked.space_id()).await? {
        let Some(bytes) = get_blob(conn, blob_id).await? else {
            continue;
        };
        if let Ok(profile) = open_profile(unlocked, &bytes) {
            profiles.push(profile);
        }
    }
    crate::vault::profile::merge_profiles(profiles).ok_or(SessionError::NotFound("space profile"))
}
