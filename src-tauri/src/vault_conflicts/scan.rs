use std::collections::BTreeSet;

use sqlx::SqliteConnection;

use super::heads::{
    class_representative, heads, identity_of, load_versions, pick_mine, VersionsByMemory,
};
use super::record::{
    delete_row, open_record, put_row, rows_of_space, seal_record, ConflictRecord, RECORD_FORMAT,
};
use crate::sync::resolution::{ConflictKind, ResolutionResult};
use crate::sync::versions::DeviceId;
use crate::vault::{BlobId, SealedMemory, UnlockedSpace};
use crate::vault_write::now_ms;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ScanReport {
    pub opened: usize,
    pub updated: usize,
    pub resolved: usize,
}

struct Wanted {
    memory_id: String,
    local_version_id: String,
    remote_version_id: String,
    kind: ConflictKind,
    local_device: String,
    remote_device: String,
    local_changed_at: i64,
    remote_changed_at: i64,
}

fn wanted_for_memory(versions: &[SealedMemory], device: &DeviceId) -> Vec<Wanted> {
    let current = heads(versions);
    if current.len() < 2 {
        return Vec::new();
    }
    let mine = pick_mine(&current, device);
    let mine_identity = identity_of(mine);
    let other_identities: BTreeSet<_> = current
        .iter()
        .map(|head| identity_of(head))
        .filter(|identity| *identity != mine_identity)
        .collect();
    other_identities
        .into_iter()
        .map(|identity| {
            let theirs = class_representative(&current, identity);
            Wanted {
                memory_id: mine.header.memory_id.clone(),
                local_version_id: mine.header.version_id.clone(),
                remote_version_id: theirs.header.version_id.clone(),
                kind: ConflictKind::between(mine.header.tombstone, theirs.header.tombstone),
                local_device: mine.header.origin_device.clone(),
                remote_device: theirs.header.origin_device.clone(),
                local_changed_at: mine.header.memory_updated_at,
                remote_changed_at: theirs.header.memory_updated_at,
            }
        })
        .collect()
}

fn remote_branch_continues(
    versions: &[SealedMemory],
    held: &ConflictRecord,
    wanted: &Wanted,
) -> bool {
    if held.remote_version_id == wanted.remote_version_id {
        return true;
    }
    let find = |id: &str| versions.iter().find(|v| v.header.version_id == id);
    match (
        find(&held.remote_version_id),
        find(&wanted.remote_version_id),
    ) {
        (Some(old), Some(new)) => new.header.vector.covers(&old.header.vector),
        _ => false,
    }
}

fn same_facts(held: &ConflictRecord, wanted: &Wanted) -> bool {
    held.local_version_id == wanted.local_version_id
        && held.remote_version_id == wanted.remote_version_id
        && held.kind == wanted.kind
}

pub async fn scan_space(
    conn: &mut SqliteConnection,
    unlocked: &UnlockedSpace,
    device: &DeviceId,
) -> ResolutionResult<ScanReport> {
    let versions = load_versions(conn, unlocked).await?;
    scan_with(conn, unlocked, device, &versions).await
}

pub async fn scan_with(
    conn: &mut SqliteConnection,
    unlocked: &UnlockedSpace,
    device: &DeviceId,
    versions: &VersionsByMemory,
) -> ResolutionResult<ScanReport> {
    let space_id = unlocked.space_id();
    let mut held = Vec::new();
    for row in rows_of_space(conn, space_id).await? {
        match open_record(unlocked, &row.bytes) {
            Ok(record) => held.push(record),
            Err(_) => delete_row(conn, &row.conflict_id).await?,
        }
    }
    let mut claimed: BTreeSet<String> = BTreeSet::new();
    let mut report = ScanReport::default();
    for (memory_id, group) in versions {
        for wanted in wanted_for_memory(group, device) {
            let existing = held.iter().find(|record| {
                !claimed.contains(&record.conflict_id)
                    && &record.memory_id == memory_id
                    && remote_branch_continues(group, record, &wanted)
            });
            let (record, is_new) = match existing {
                Some(found) if same_facts(found, &wanted) => {
                    claimed.insert(found.conflict_id.clone());
                    continue;
                }
                Some(found) => (
                    record_from(found.conflict_id.clone(), found.detected_at, &wanted),
                    false,
                ),
                None => (
                    record_from(BlobId::random().to_hex(), now_ms(), &wanted),
                    true,
                ),
            };
            claimed.insert(record.conflict_id.clone());
            put_row(conn, space_id, &seal_record(unlocked, &record)?).await?;
            if is_new {
                report.opened += 1;
            } else {
                report.updated += 1;
            }
        }
    }
    for record in &held {
        if !claimed.contains(&record.conflict_id) {
            delete_row(conn, &record.conflict_id).await?;
            report.resolved += 1;
        }
    }
    Ok(report)
}

fn record_from(conflict_id: String, detected_at: i64, wanted: &Wanted) -> ConflictRecord {
    ConflictRecord {
        format: RECORD_FORMAT,
        conflict_id,
        memory_id: wanted.memory_id.clone(),
        local_version_id: wanted.local_version_id.clone(),
        remote_version_id: wanted.remote_version_id.clone(),
        kind: wanted.kind,
        local_device: wanted.local_device.clone(),
        remote_device: wanted.remote_device.clone(),
        local_changed_at: wanted.local_changed_at,
        remote_changed_at: wanted.remote_changed_at,
        detected_at,
    }
}
