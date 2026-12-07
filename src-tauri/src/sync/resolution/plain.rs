use sqlx::{SqliteConnection, SqlitePool};

use super::error::{ResolutionError, ResolutionResult};
use super::labels::device_label;
use super::model::*;
use super::summary::summarize;
use crate::aggregate::{MemoryAggregateV1, Package};
use crate::sync::capture::{ReceiveTransaction, ResourceKind, ResourceRef};
use crate::sync::exchange::{apply_decoded, decode_payload, delete_resource, Prepared};
use crate::sync::versions::{
    commit_resource, conflict, ensure_current, load_bundle, local_head, open_conflicts,
    record_resolution, remap_memory_ids, settle_tombstones_on, snapshot, Committed, Conflict,
    DeviceId, Snapshot, VersionBundle, VersionError,
};
use crate::vault_write::fresh_id;

struct Branches {
    local: VersionBundle,
    remote: VersionBundle,
}

enum Resolved {
    Done(Resolution),
    Stale,
}

pub async fn list_plain(
    pool: &SqlitePool,
    local: &DeviceId,
) -> ResolutionResult<Vec<ConflictEntry>> {
    let mut conn = pool.acquire().await?;
    let open = open_conflicts(&mut conn).await?;
    let mut entries = Vec::with_capacity(open.len());
    for found in &open {
        entries.push(entry_of(&mut conn, local, found).await?);
    }
    Ok(entries)
}

pub async fn open_conflict_entries_for(
    conn: &mut SqliteConnection,
    local: &DeviceId,
    resource: &ResourceRef,
) -> ResolutionResult<Vec<ConflictEntry>> {
    let mut entries = Vec::new();
    for found in open_conflicts(conn).await? {
        if &found.resource == resource {
            entries.push(entry_of(conn, local, &found).await?);
        }
    }
    Ok(entries)
}

async fn entry_of(
    conn: &mut SqliteConnection,
    local: &DeviceId,
    found: &Conflict,
) -> ResolutionResult<ConflictEntry> {
    let branches = load_branches(conn, found).await?;
    Ok(ConflictEntry {
        conflict_id: found.conflict_id.clone(),
        protected: false,
        locked: false,
        label: PLAIN_LABEL.to_string(),
        space_id: None,
        memory_id: Some(found.resource.id.clone()),
        resource_kind: Some(found.resource.kind.as_str().to_string()),
        kind: Some(ConflictKind::of(
            &branches.local.header,
            &branches.remote.header,
        )),
        mine: Some(meta_of(conn, local, &branches.local).await),
        theirs: Some(meta_of(conn, local, &branches.remote).await),
        detected_at: Some(found.detected_at),
    })
}

async fn meta_of(
    conn: &mut SqliteConnection,
    local: &DeviceId,
    bundle: &VersionBundle,
) -> BranchMeta {
    BranchMeta {
        version_id: bundle.header.version_id.clone(),
        device: device_label(conn, local, bundle.header.origin.as_str()).await,
        deleted: bundle.header.tombstone,
        changed_at: bundle.header.created_at,
    }
}

async fn load_branches(
    conn: &mut SqliteConnection,
    found: &Conflict,
) -> ResolutionResult<Branches> {
    Ok(Branches {
        local: require_bundle(conn, &found.local_version_id).await?,
        remote: require_bundle(conn, &found.remote_version_id).await?,
    })
}

async fn require_bundle(
    conn: &mut SqliteConnection,
    version_id: &str,
) -> ResolutionResult<VersionBundle> {
    load_bundle(conn, version_id).await?.ok_or_else(|| {
        ResolutionError::Version(VersionError::invalid(format!(
            "version {version_id} is not stored"
        )))
    })
}

pub async fn preview_plain(
    pool: &SqlitePool,
    local: &DeviceId,
    conflict_id: &str,
) -> ResolutionResult<ConflictPreview> {
    let mut conn = pool.acquire().await?;
    let found = conflict(&mut conn, conflict_id)
        .await?
        .ok_or_else(|| ResolutionError::UnknownConflict(conflict_id.to_string()))?;
    let entry = entry_of(&mut conn, local, &found).await?;
    let branches = load_branches(&mut conn, &found).await?;
    Ok(ConflictPreview {
        mine: preview_of(&mut conn, local, &branches.local).await,
        theirs: preview_of(&mut conn, local, &branches.remote).await,
        entry,
    })
}

async fn preview_of(
    conn: &mut SqliteConnection,
    local: &DeviceId,
    bundle: &VersionBundle,
) -> BranchPreview {
    let summary = match (bundle.header.resource.kind, bundle.payload.as_deref()) {
        (ResourceKind::Memory, Some(bytes)) => {
            MemoryAggregateV1::decode(bytes).ok().map(|a| summarize(&a))
        }
        _ => None,
    };
    BranchPreview {
        meta: meta_of(conn, local, bundle).await,
        summary,
        missing_files: 0,
    }
}

pub async fn resolve_plain(
    pool: &SqlitePool,
    device: &DeviceId,
    pick: Pick<'_>,
) -> ResolutionResult<Outcome> {
    let Pick {
        conflict_id,
        expected_local,
        expected_remote,
        choice,
    } = pick;
    let mut conn = pool.acquire().await?;
    let found = conflict(&mut conn, conflict_id)
        .await?
        .ok_or_else(|| ResolutionError::UnknownConflict(conflict_id.to_string()))?;
    if choice == Choice::Both && found.resource.kind != ResourceKind::Memory {
        return Err(ResolutionError::CannotCopy("a space or tag"));
    }
    let mut rx =
        ReceiveTransaction::begin_immediate_on(&mut conn, std::slice::from_ref(&found.resource))
            .await?;
    let resolved = resolve_in(
        rx.connection(),
        device,
        &found,
        expected_local,
        expected_remote,
        choice,
    )
    .await?;
    rx.commit().await?;
    match resolved {
        Resolved::Done(resolution) => Ok(Outcome::Resolved { resolution }),
        Resolved::Stale => {
            let current = open_conflict_entries_for(&mut conn, device, &found.resource).await?;
            Ok(Outcome::Stale {
                refresh: Refresh {
                    conflict_id: conflict_id.to_string(),
                    current,
                },
            })
        }
    }
}

async fn resolve_in(
    conn: &mut SqliteConnection,
    device: &DeviceId,
    found: &Conflict,
    expected_local: &str,
    expected_remote: &str,
    choice: Choice,
) -> ResolutionResult<Resolved> {
    let resource = &found.resource;
    commit_resource(conn, device, resource).await?;
    let current =
        match ensure_current(conn, &found.conflict_id, expected_local, expected_remote).await {
            Ok(current) => current,
            Err(VersionError::StaleConflict { .. }) => return Ok(Resolved::Stale),
            Err(other) => return Err(other.into()),
        };
    let head = local_head(conn, resource).await?;
    if head.is_none_or(|head| head.version_id != current.local_version_id) {
        return Ok(Resolved::Stale);
    }
    let branches = load_branches(conn, &current).await?;
    let kind = ConflictKind::of(&branches.local.header, &branches.remote.header);

    let mut pending_references = None;
    let resolved_content = match (choice, branches.remote.payload.as_deref()) {
        (Choice::Theirs, Some(_)) => {
            pending_references = Some(apply_remote(conn, &branches.remote).await?);
            current_content(conn, resource).await?
        }
        (Choice::Theirs, None) => {
            delete_local(conn, resource).await?;
            None
        }
        _ => kept_local_content(&branches.local)?,
    };
    let deleted_memory = choice == Choice::Theirs
        && resolved_content.is_none()
        && kind != ConflictKind::BothDeleted
        && resource.kind == ResourceKind::Memory;

    let copy_memory_id = match (choice, &branches.remote) {
        (Choice::Both, remote) if remote.payload.is_some() => {
            Some(copy_remote(conn, device, remote).await?)
        }
        _ => None,
    };

    let resolution_version_id = record_resolution(
        conn,
        device,
        &current.conflict_id,
        &current.local_version_id,
        &current.remote_version_id,
        resolved_content.as_deref(),
    )
    .await?;
    if pending_references == Some(true) {
        retarget_pending_references(conn, &resource.id, &resolution_version_id).await?;
    }
    settle_tombstones_on(conn).await?;
    Ok(Resolved::Done(Resolution {
        conflict_id: current.conflict_id,
        memory_id: resource.id.clone(),
        resolution_version_id,
        copy_memory_id,
        deleted_memory,
    }))
}

fn kept_local_content(local: &VersionBundle) -> ResolutionResult<Option<Vec<u8>>> {
    match (local.header.tombstone, &local.payload) {
        (true, _) => Ok(None),
        (false, Some(bytes)) => Ok(Some(bytes.clone())),
        (false, None) => Err(ResolutionError::ContentUnavailable("local")),
    }
}

async fn current_content(
    conn: &mut SqliteConnection,
    resource: &ResourceRef,
) -> ResolutionResult<Option<Vec<u8>>> {
    match snapshot(conn, resource).await? {
        Snapshot::Content { bytes, .. } => Ok(Some(bytes)),
        Snapshot::Deleted => Ok(None),
    }
}

async fn apply_remote(
    conn: &mut SqliteConnection,
    remote: &VersionBundle,
) -> ResolutionResult<bool> {
    let decoded = decode_payload(&remote.header, remote.payload.as_deref())
        .map_err(ResolutionError::Invalid)?;
    let item = Prepared {
        bundle: remote.clone(),
        decoded,
    };
    apply_decoded(conn, &item)
        .await
        .map_err(ResolutionError::Invalid)?;
    let has_pending: Option<i64> =
        sqlx::query_scalar("SELECT 1 FROM sync_pending_references WHERE memory_id = $1")
            .bind(&remote.header.resource.id)
            .fetch_optional(&mut *conn)
            .await?;
    Ok(has_pending.is_some())
}

async fn retarget_pending_references(
    conn: &mut SqliteConnection,
    memory_id: &str,
    version_id: &str,
) -> ResolutionResult<()> {
    sqlx::query("UPDATE sync_pending_references SET version_id = $2 WHERE memory_id = $1")
        .bind(memory_id)
        .bind(version_id)
        .execute(conn)
        .await?;
    Ok(())
}

async fn delete_local(conn: &mut SqliteConnection, resource: &ResourceRef) -> ResolutionResult<()> {
    delete_resource(conn, resource)
        .await
        .map_err(ResolutionError::Invalid)?;
    Ok(())
}

async fn copy_remote(
    conn: &mut SqliteConnection,
    device: &DeviceId,
    remote: &VersionBundle,
) -> ResolutionResult<String> {
    let bytes = remote
        .payload
        .as_deref()
        .ok_or(ResolutionError::ContentUnavailable("remote"))?;
    let source = MemoryAggregateV1::decode(bytes)?;
    let copy_id = fresh_id();
    let copy = remap_memory_ids(&source, &copy_id, fresh_id);
    crate::aggregate::apply_memory_aggregate(conn, &copy).await?;
    let copied = ResourceRef::new(ResourceKind::Memory, copy_id.clone());
    commit_resource(conn, device, &copied).await?;
    Ok(copy_id)
}
