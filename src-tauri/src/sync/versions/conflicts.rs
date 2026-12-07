use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqliteConnection};

use super::error::VersionError;
use super::model::{new_version_id, VersionBundle, VersionHeader};
use super::store::{self, parse_kind};
use super::vector::{Causality, DeviceId};
use crate::sync::capture::ResourceRef;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflictReason {
    BothChanged,
    LocalDeleted,
    RemoteDeleted,
}

impl ConflictReason {
    pub fn between(local: &VersionHeader, remote: &VersionHeader) -> Self {
        match (local.tombstone, remote.tombstone) {
            (true, false) => Self::LocalDeleted,
            (false, true) => Self::RemoteDeleted,
            _ => Self::BothChanged,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::BothChanged => "both_changed",
            Self::LocalDeleted => "local_deleted",
            Self::RemoteDeleted => "remote_deleted",
        }
    }

    fn parse(text: &str) -> Result<Self, VersionError> {
        match text {
            "both_changed" => Ok(Self::BothChanged),
            "local_deleted" => Ok(Self::LocalDeleted),
            "remote_deleted" => Ok(Self::RemoteDeleted),
            other => Err(VersionError::invalid(format!("conflict reason {other:?}"))),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conflict {
    pub conflict_id: String,
    pub resource: ResourceRef,
    pub peer: DeviceId,
    pub local_version_id: String,
    pub remote_version_id: String,
    pub reason: ConflictReason,
    pub resolved_by: Option<String>,
    pub detected_at: i64,
    pub resolved_at: Option<i64>,
}

impl Conflict {
    pub fn is_open(&self) -> bool {
        self.resolved_by.is_none()
    }
}

const COLUMNS: &str = "conflict_id, resource_kind, resource_id, peer_device_id, local_version_id,
    remote_version_id, reason, resolved_by_version_id, detected_at, resolved_at";

fn conflict_from_row(row: &SqliteRow) -> Result<Conflict, VersionError> {
    Ok(Conflict {
        conflict_id: row.try_get("conflict_id")?,
        resource: ResourceRef::new(
            parse_kind(row.try_get::<&str, _>("resource_kind")?)?,
            row.try_get::<String, _>("resource_id")?,
        ),
        peer: DeviceId::parse(row.try_get::<&str, _>("peer_device_id")?)?,
        local_version_id: row.try_get("local_version_id")?,
        remote_version_id: row.try_get("remote_version_id")?,
        reason: ConflictReason::parse(row.try_get::<&str, _>("reason")?)?,
        resolved_by: row.try_get("resolved_by_version_id")?,
        detected_at: row.try_get("detected_at")?,
        resolved_at: row.try_get("resolved_at")?,
    })
}

pub async fn conflict(
    conn: &mut SqliteConnection,
    conflict_id: &str,
) -> Result<Option<Conflict>, VersionError> {
    let row = sqlx::query(&format!(
        "SELECT {COLUMNS} FROM sync_conflicts WHERE conflict_id = $1"
    ))
    .bind(conflict_id)
    .fetch_optional(conn)
    .await?;
    row.as_ref().map(conflict_from_row).transpose()
}

pub async fn open_conflicts(conn: &mut SqliteConnection) -> Result<Vec<Conflict>, VersionError> {
    let rows = sqlx::query(&format!(
        "SELECT {COLUMNS} FROM sync_conflicts WHERE status = 'open'
         ORDER BY detected_at, conflict_id"
    ))
    .fetch_all(conn)
    .await?;
    rows.iter().map(conflict_from_row).collect()
}

async fn open_conflicts_of(
    conn: &mut SqliteConnection,
    resource: &ResourceRef,
) -> Result<Vec<Conflict>, VersionError> {
    let rows = sqlx::query(&format!(
        "SELECT {COLUMNS} FROM sync_conflicts
         WHERE status = 'open' AND resource_kind = $1 AND resource_id = $2
         ORDER BY detected_at, conflict_id"
    ))
    .bind(resource.kind.as_str())
    .bind(&resource.id)
    .fetch_all(conn)
    .await?;
    rows.iter().map(conflict_from_row).collect()
}

pub async fn ensure_current(
    conn: &mut SqliteConnection,
    conflict_id: &str,
    expected_local: &str,
    expected_remote: &str,
) -> Result<Conflict, VersionError> {
    let found =
        conflict(conn, conflict_id)
            .await?
            .ok_or_else(|| VersionError::UnknownConflict {
                conflict_id: conflict_id.to_string(),
            })?;
    let current = found.is_open()
        && found.local_version_id == expected_local
        && found.remote_version_id == expected_remote;
    if current {
        Ok(found)
    } else {
        Err(VersionError::StaleConflict {
            conflict_id: conflict_id.to_string(),
        })
    }
}

pub(super) async fn record_remote_branch(
    conn: &mut SqliteConnection,
    peer: &DeviceId,
    local: &VersionHeader,
    remote: &VersionHeader,
) -> Result<String, VersionError> {
    for open in open_conflicts_of(conn, &remote.resource).await? {
        let known = store::require_header(conn, &open.remote_version_id).await?;
        match remote.vector.compare(&known.vector) {
            Causality::Dominated => return Ok(open.conflict_id),
            Causality::Equal if remote.content_hash == known.content_hash => {
                return Ok(open.conflict_id)
            }
            Causality::Equal => {}
            Causality::Dominates => {
                sqlx::query(
                    "UPDATE sync_conflicts
                     SET remote_version_id = $2, local_version_id = $3, reason = $4
                     WHERE conflict_id = $1",
                )
                .bind(&open.conflict_id)
                .bind(&remote.version_id)
                .bind(&local.version_id)
                .bind(ConflictReason::between(local, remote).as_str())
                .execute(&mut *conn)
                .await?;
                return Ok(open.conflict_id);
            }
            Causality::Concurrent => {}
        }
    }
    let conflict_id = new_version_id();
    sqlx::query(
        "INSERT INTO sync_conflicts
           (conflict_id, resource_kind, resource_id, peer_device_id, local_version_id,
            remote_version_id, reason)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(&conflict_id)
    .bind(remote.resource.kind.as_str())
    .bind(&remote.resource.id)
    .bind(peer.as_str())
    .bind(&local.version_id)
    .bind(&remote.version_id)
    .bind(ConflictReason::between(local, remote).as_str())
    .execute(conn)
    .await?;
    Ok(conflict_id)
}

pub(super) async fn follow_local_head(
    conn: &mut SqliteConnection,
    head: &VersionHeader,
) -> Result<(), VersionError> {
    for open in open_conflicts_of(conn, &head.resource).await? {
        let local = store::require_header(conn, &open.local_version_id).await?;
        let remote = store::require_header(conn, &open.remote_version_id).await?;
        if head.includes_content(&local) && head.includes_content(&remote) {
            resolve(conn, &open.conflict_id, &head.version_id).await?;
        } else if head.includes_content(&local) {
            sqlx::query(
                "UPDATE sync_conflicts SET local_version_id = $2, reason = $3 WHERE conflict_id = $1",
            )
            .bind(&open.conflict_id)
            .bind(&head.version_id)
            .bind(ConflictReason::between(head, &remote).as_str())
            .execute(&mut *conn)
            .await?;
        }
    }
    Ok(())
}

async fn resolve(
    conn: &mut SqliteConnection,
    conflict_id: &str,
    resolved_by: &str,
) -> Result<(), VersionError> {
    sqlx::query(
        "UPDATE sync_conflicts
         SET status = 'resolved', resolved_by_version_id = $2, resolved_at = unixepoch() * 1000
         WHERE conflict_id = $1",
    )
    .bind(conflict_id)
    .bind(resolved_by)
    .execute(conn)
    .await?;
    Ok(())
}

pub(super) async fn merge_equal(
    conn: &mut SqliteConnection,
    head: &VersionHeader,
    remote: &VersionHeader,
) -> Result<VersionHeader, VersionError> {
    let payload = store::load_verified_payload(conn, head).await?;
    store_join(conn, head, remote, payload).await
}

pub(super) async fn merge_adopting(
    conn: &mut SqliteConnection,
    head: &VersionHeader,
    adopted: &VersionBundle,
) -> Result<VersionHeader, VersionError> {
    store_join(conn, &adopted.header, head, adopted.payload.clone()).await
}

async fn store_join(
    conn: &mut SqliteConnection,
    winner: &VersionHeader,
    other: &VersionHeader,
    payload: Option<Vec<u8>>,
) -> Result<VersionHeader, VersionError> {
    let join = winner.joined_with(other)?;
    super::payload::validate_bundle(&VersionBundle {
        header: join.clone(),
        payload: payload.clone(),
    })?;
    if let Some(known) = store::load_header(conn, &join.version_id).await? {
        if !known.same_version_as(&join) {
            return Err(VersionError::VersionIdReused {
                version_id: join.version_id,
            });
        }
    } else {
        store::insert_header(conn, &join).await?;
    }
    if let Some(bytes) = payload {
        store::insert_payload(conn, &join.version_id, &bytes).await?;
    }
    store::set_local_head(conn, &join.resource, &join.version_id).await?;
    follow_local_head(conn, &join).await?;
    Ok(join)
}

pub(super) async fn merge_branches_with_equal_content(
    conn: &mut SqliteConnection,
    head: VersionHeader,
) -> Result<(), VersionError> {
    let mut head = head;
    for open in open_conflicts_of(conn, &head.resource).await? {
        let remote = store::require_header(conn, &open.remote_version_id).await?;
        if remote.content_hash == head.content_hash && !head.vector.covers(&remote.vector) {
            head = merge_equal(conn, &head, &remote).await?;
        }
    }
    Ok(())
}
