use sqlx::{Row, SqliteConnection, SqlitePool};

use super::conflicts;
use super::error::VersionError;
use super::model::VersionHeader;
use super::payload::{snapshot, Snapshot};
use super::store;
use super::vector::DeviceId;
use crate::sync::capture::{dirty_resources, mark_committed, ResourceRef};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Committed {
    Unchanged,
    Created { version_id: String },
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct CommitReport {
    pub created: Vec<(ResourceRef, String)>,
    pub unchanged: Vec<ResourceRef>,
}

pub async fn commit_dirty(
    pool: &SqlitePool,
    device: &DeviceId,
) -> Result<CommitReport, VersionError> {
    let mut report = CommitReport::default();
    for dirty in dirty_resources(pool).await? {
        let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
        let outcome = commit_resource(&mut tx, device, &dirty.resource).await?;
        tx.commit().await?;
        match outcome {
            Committed::Created { version_id } => report.created.push((dirty.resource, version_id)),
            Committed::Unchanged => report.unchanged.push(dirty.resource),
        }
    }
    settle_tombstones(pool).await?;
    Ok(report)
}

pub async fn commit_resource(
    conn: &mut SqliteConnection,
    device: &DeviceId,
    resource: &ResourceRef,
) -> Result<Committed, VersionError> {
    let revision = local_revision(conn, resource).await?;
    let head = store::local_head(conn, resource).await?;
    let nothing_pending = revision.is_none_or(|(local, committed)| local == committed);
    if nothing_pending && head.is_some() {
        return Ok(Committed::Unchanged);
    }

    let outcome = match snapshot(conn, resource).await? {
        Snapshot::Content { bytes, hash } => {
            let unchanged = head
                .as_ref()
                .is_some_and(|head| head.content_hash.as_deref() == Some(hash.as_str()));
            if unchanged {
                Committed::Unchanged
            } else {
                create_version(conn, device, resource, head.as_ref(), Some((hash, bytes))).await?
            }
        }
        Snapshot::Deleted => {
            let outcome = match head.as_ref() {
                Some(head) if !head.tombstone => {
                    create_version(conn, device, resource, Some(head), None).await?
                }
                _ => Committed::Unchanged,
            };
            forget_tombstone_marker(conn, resource).await?;
            outcome
        }
    };
    if let Some((local, _)) = revision {
        mark_committed(conn, resource, local).await?;
    }
    Ok(outcome)
}

async fn create_version(
    conn: &mut SqliteConnection,
    device: &DeviceId,
    resource: &ResourceRef,
    head: Option<&VersionHeader>,
    content: Option<(String, Vec<u8>)>,
) -> Result<Committed, VersionError> {
    let parents: Vec<&VersionHeader> = head.into_iter().collect();
    let hash = content.as_ref().map(|(hash, _)| hash.clone());
    let header = VersionHeader::successor(device, resource, &parents, hash);
    store::insert_header(conn, &header).await?;
    if let Some((_, bytes)) = &content {
        store::insert_payload(conn, &header.version_id, bytes).await?;
    }
    store::set_local_head(conn, resource, &header.version_id).await?;
    conflicts::follow_local_head(conn, &header).await?;
    let version_id = header.version_id.clone();
    conflicts::merge_branches_with_equal_content(conn, header).await?;
    Ok(Committed::Created { version_id })
}

async fn forget_tombstone_marker(
    conn: &mut SqliteConnection,
    resource: &ResourceRef,
) -> Result<(), VersionError> {
    sqlx::query("DELETE FROM sync_tombstones WHERE resource_kind = $1 AND resource_id = $2")
        .bind(resource.kind.as_str())
        .bind(&resource.id)
        .execute(conn)
        .await?;
    Ok(())
}

async fn local_revision(
    conn: &mut SqliteConnection,
    resource: &ResourceRef,
) -> Result<Option<(i64, i64)>, VersionError> {
    let row = sqlx::query(
        "SELECT local_revision, committed_revision FROM sync_resource_versions
         WHERE resource_kind = $1 AND resource_id = $2",
    )
    .bind(resource.kind.as_str())
    .bind(&resource.id)
    .fetch_optional(conn)
    .await?;
    Ok(row
        .map(|row| {
            Ok::<_, sqlx::Error>((
                row.try_get("local_revision")?,
                row.try_get("committed_revision")?,
            ))
        })
        .transpose()?)
}

pub async fn settle_tombstones(pool: &SqlitePool) -> Result<u64, VersionError> {
    let mut conn = pool.acquire().await?;
    settle_tombstones_on(&mut conn).await
}

pub async fn settle_tombstones_on(conn: &mut SqliteConnection) -> Result<u64, VersionError> {
    let removed = sqlx::query(
        "DELETE FROM sync_tombstones WHERE EXISTS (
           SELECT 1 FROM sync_local_heads head
           JOIN sync_versions version ON version.version_id = head.version_id
           WHERE head.resource_kind = sync_tombstones.resource_kind
             AND head.resource_id = sync_tombstones.resource_id
             AND version.tombstone = 1)",
    )
    .execute(conn)
    .await?;
    Ok(removed.rows_affected())
}
