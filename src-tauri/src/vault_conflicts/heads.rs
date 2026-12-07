use std::collections::BTreeMap;

use sqlx::SqliteConnection;

use crate::sync::resolution::ResolutionResult;
use crate::sync::versions::DeviceId;
use crate::vault::{blob_ids, get_blob, open_memory, SealedMemory, UnlockedSpace};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Identity<'a> {
    Deleted,
    Content(&'a str),
}

pub fn identity_of(version: &SealedMemory) -> Identity<'_> {
    match version.header.content_hash.as_deref() {
        Some(hash) if !version.header.tombstone => Identity::Content(hash),
        _ => Identity::Deleted,
    }
}

pub type VersionsByMemory = BTreeMap<String, Vec<SealedMemory>>;

pub async fn load_versions(
    conn: &mut SqliteConnection,
    unlocked: &UnlockedSpace,
) -> ResolutionResult<VersionsByMemory> {
    let mut by_memory: VersionsByMemory = BTreeMap::new();
    for blob_id in blob_ids(conn, unlocked.space_id()).await? {
        let Some(bytes) = get_blob(conn, blob_id).await? else {
            continue;
        };
        let Ok(version) = open_memory(unlocked, &bytes) else {
            continue;
        };
        let group = by_memory
            .entry(version.header.memory_id.clone())
            .or_default();
        let known = group
            .iter()
            .any(|held| held.header.version_id == version.header.version_id);
        if !known {
            group.push(version);
        }
    }
    Ok(by_memory)
}

pub fn heads(versions: &[SealedMemory]) -> Vec<&SealedMemory> {
    let mut found: Vec<&SealedMemory> = versions
        .iter()
        .filter(|version| !versions.iter().any(|other| other.supersedes(version)))
        .collect();
    found.sort_by(|a, b| a.header.version_id.cmp(&b.header.version_id));
    found
}

pub fn pick_mine<'a>(heads: &[&'a SealedMemory], device: &DeviceId) -> &'a SealedMemory {
    heads
        .iter()
        .copied()
        .max_by(|a, b| rank(a, device).cmp(&rank(b, device)))
        .expect("a memory with versions has at least one head")
}

fn rank<'a>(version: &'a SealedMemory, device: &DeviceId) -> (i64, i64, &'a str) {
    (
        version.header.vector.counter(device.as_str()),
        version.header.memory_updated_at,
        version.header.version_id.as_str(),
    )
}

pub fn class_representative<'a>(
    heads: &[&'a SealedMemory],
    identity: Identity<'_>,
) -> &'a SealedMemory {
    heads
        .iter()
        .copied()
        .filter(|head| identity_of(head) == identity)
        .max_by(|a, b| a.header.version_id.cmp(&b.header.version_id))
        .expect("the identity came from one of the heads")
}
