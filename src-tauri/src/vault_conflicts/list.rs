use sqlx::{SqliteConnection, SqlitePool};

use super::record::{all_rows, open_record, rows_of_space, ConflictRecord, StoredRow};
use crate::sync::resolution::{
    device_label, BranchMeta, ConflictEntry, ConflictKind, ResolutionResult, PLAIN_LABEL,
    PROTECTED_LABEL,
};
use crate::sync::versions::DeviceId;
use crate::vault::UnlockedSpace;
use crate::vault_session::Sessions;

pub fn generic_entry(row: &StoredRow) -> ConflictEntry {
    ConflictEntry {
        conflict_id: row.conflict_id.clone(),
        protected: true,
        locked: true,
        label: PROTECTED_LABEL.to_string(),
        space_id: Some(row.space_id.clone()),
        memory_id: None,
        resource_kind: None,
        kind: None,
        mine: None,
        theirs: None,
        detected_at: None,
    }
}

pub async fn open_entry(
    conn: &mut SqliteConnection,
    local: &DeviceId,
    space_id: &str,
    record: &ConflictRecord,
) -> ConflictEntry {
    let local_deleted = matches!(
        record.kind,
        ConflictKind::LocalDeleted | ConflictKind::BothDeleted
    );
    let remote_deleted = matches!(
        record.kind,
        ConflictKind::RemoteDeleted | ConflictKind::BothDeleted
    );
    ConflictEntry {
        conflict_id: record.conflict_id.clone(),
        protected: true,
        locked: false,
        label: PLAIN_LABEL.to_string(),
        space_id: Some(space_id.to_string()),
        memory_id: Some(record.memory_id.clone()),
        resource_kind: Some("memory".to_string()),
        kind: Some(record.kind),
        mine: Some(BranchMeta {
            version_id: record.local_version_id.clone(),
            device: device_label(conn, local, &record.local_device).await,
            deleted: local_deleted,
            changed_at: record.local_changed_at,
        }),
        theirs: Some(BranchMeta {
            version_id: record.remote_version_id.clone(),
            device: device_label(conn, local, &record.remote_device).await,
            deleted: remote_deleted,
            changed_at: record.remote_changed_at,
        }),
        detected_at: Some(record.detected_at),
    }
}

pub async fn list_protected(
    pool: &SqlitePool,
    sessions: &Sessions,
    local: &DeviceId,
) -> ResolutionResult<Vec<ConflictEntry>> {
    let mut conn = pool.acquire().await?;
    let mut entries = Vec::new();
    for row in all_rows(&mut conn).await? {
        let opened = match sessions.get(&row.space_id, None) {
            Ok(session) if session.is_open() => open_record(&session.key(), &row.bytes).ok(),
            _ => None,
        };
        entries.push(match opened {
            Some(record) => open_entry(&mut conn, local, &row.space_id, &record).await,
            None => generic_entry(&row),
        });
    }
    Ok(entries)
}

pub async fn entries_for_memory(
    conn: &mut SqliteConnection,
    key: &UnlockedSpace,
    local: &DeviceId,
    memory_id: &str,
) -> ResolutionResult<Vec<ConflictEntry>> {
    let space_id = key.space_id();
    let mut entries = Vec::new();
    for row in rows_of_space(conn, space_id).await? {
        let Ok(record) = open_record(key, &row.bytes) else {
            continue;
        };
        if record.memory_id == memory_id {
            entries.push(open_entry(conn, local, &space_id.to_hex(), &record).await);
        }
    }
    Ok(entries)
}
