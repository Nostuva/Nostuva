use sqlx::{Row, SqliteConnection};

use super::context::SyncContext;
use crate::aggregate::{apply_memory_aggregate, ApplyReport, MemoryAggregateV1, Package};
use crate::sync::capture::{ReceiveTransaction, ResourceKind, ResourceRef};
use crate::sync::protocol::ProtocolError;
use crate::sync::versions::{load_payload, local_head};

fn local(error: impl ToString) -> ProtocolError {
    ProtocolError::Local(error.to_string())
}

pub async fn record(
    conn: &mut SqliteConnection,
    memory_id: &str,
    version_id: &str,
    report: &ApplyReport,
) -> Result<(), ProtocolError> {
    if report.unresolved_link_targets.is_empty() && report.unresolved_space_ids.is_empty() {
        return clear(conn, memory_id).await;
    }
    sqlx::query(
        "INSERT INTO sync_pending_references
           (memory_id, version_id, missing_memories_json, missing_spaces_json)
         VALUES ($1, $2, $3, $4)
         ON CONFLICT (memory_id) DO UPDATE SET
           version_id = excluded.version_id,
           missing_memories_json = excluded.missing_memories_json,
           missing_spaces_json = excluded.missing_spaces_json",
    )
    .bind(memory_id)
    .bind(version_id)
    .bind(serde_json::to_string(&report.unresolved_link_targets).map_err(local)?)
    .bind(serde_json::to_string(&report.unresolved_space_ids).map_err(local)?)
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn clear(conn: &mut SqliteConnection, memory_id: &str) -> Result<(), ProtocolError> {
    sqlx::query("DELETE FROM sync_pending_references WHERE memory_id = $1")
        .bind(memory_id)
        .execute(conn)
        .await?;
    Ok(())
}

struct Pending {
    memory_id: String,
    version_id: String,
    missing_memories: Vec<String>,
    missing_spaces: Vec<String>,
}

async fn load_pending(conn: &mut SqliteConnection) -> Result<Vec<Pending>, ProtocolError> {
    let rows = sqlx::query(
        "SELECT memory_id, version_id, missing_memories_json, missing_spaces_json
         FROM sync_pending_references ORDER BY memory_id",
    )
    .fetch_all(conn)
    .await?;
    rows.iter()
        .map(|row| {
            Ok(Pending {
                memory_id: row.get("memory_id"),
                version_id: row.get("version_id"),
                missing_memories: serde_json::from_str(row.get::<&str, _>("missing_memories_json"))
                    .map_err(local)?,
                missing_spaces: serde_json::from_str(row.get::<&str, _>("missing_spaces_json"))
                    .map_err(local)?,
            })
        })
        .collect()
}

async fn exists(conn: &mut SqliteConnection, table: &str, id: &str) -> Result<bool, ProtocolError> {
    let found: Option<i64> = sqlx::query_scalar(&format!("SELECT 1 FROM {table} WHERE id = $1"))
        .bind(id)
        .fetch_optional(conn)
        .await?;
    Ok(found.is_some())
}

async fn any_target_arrived(
    conn: &mut SqliteConnection,
    pending: &Pending,
) -> Result<bool, ProtocolError> {
    for id in &pending.missing_memories {
        if exists(conn, "memories", id).await? {
            return Ok(true);
        }
    }
    for id in &pending.missing_spaces {
        if exists(conn, "spaces", id).await? {
            return Ok(true);
        }
    }
    Ok(false)
}

async fn is_dirty(conn: &mut SqliteConnection, memory_id: &str) -> Result<bool, ProtocolError> {
    let dirty: Option<i64> = sqlx::query_scalar(
        "SELECT is_dirty FROM sync_resource_versions
         WHERE resource_kind = 'memory' AND resource_id = $1",
    )
    .bind(memory_id)
    .fetch_optional(conn)
    .await?;
    Ok(dirty == Some(1))
}

pub async fn repair(ctx: &SyncContext) -> Result<u32, ProtocolError> {
    let mut conn = ctx.pool.acquire().await?;
    let pending = load_pending(&mut conn).await?;
    let mut repaired = 0;
    for entry in pending {
        let resource = ResourceRef::new(ResourceKind::Memory, entry.memory_id.clone());
        let head = local_head(&mut conn, &resource).await.map_err(local)?;
        let current = head.filter(|head| head.version_id == entry.version_id);
        if current.is_none() {
            clear(&mut conn, &entry.memory_id).await?;
            continue;
        }
        if !any_target_arrived(&mut conn, &entry).await?
            || is_dirty(&mut conn, &entry.memory_id).await?
        {
            continue;
        }
        let Some(payload) = load_payload(&mut conn, &entry.version_id)
            .await
            .map_err(local)?
        else {
            continue;
        };
        let aggregate = MemoryAggregateV1::decode(&payload).map_err(local)?;
        let mut rx = ReceiveTransaction::begin_immediate_on(&mut conn, &[resource]).await?;
        let report = apply_memory_aggregate(rx.connection(), &aggregate)
            .await
            .map_err(local)?;
        record(
            rx.connection(),
            &entry.memory_id,
            &entry.version_id,
            &report,
        )
        .await?;
        rx.commit().await?;
        repaired += 1;
    }
    Ok(repaired)
}
