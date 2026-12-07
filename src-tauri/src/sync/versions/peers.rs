use sqlx::SqliteConnection;

use super::error::VersionError;
use super::model::{VersionBundle, VersionHeader};
use super::store;
use super::vector::{Causality, DeviceId};
use crate::sync::capture::ResourceRef;

pub async fn record_peer_holds(
    conn: &mut SqliteConnection,
    peer: &DeviceId,
    held: &VersionHeader,
) -> Result<(), VersionError> {
    let current = peer_heads(conn, peer, &held.resource).await?;
    if current.iter().any(|head| head.satisfies_advertised(held)) {
        return Ok(());
    }
    for head in current.iter().filter(|head| {
        held.vector.compare(&head.vector) == Causality::Dominates
            || (held.vector == head.vector
                && held.content_hash == head.content_hash
                && held.version_id < head.version_id)
    }) {
        sqlx::query(
            "DELETE FROM sync_peer_heads
             WHERE peer_device_id = $1 AND resource_kind = $2 AND resource_id = $3
               AND version_id = $4",
        )
        .bind(peer.as_str())
        .bind(held.resource.kind.as_str())
        .bind(&held.resource.id)
        .bind(&head.version_id)
        .execute(&mut *conn)
        .await?;
    }
    sqlx::query(
        "INSERT INTO sync_peer_heads (peer_device_id, resource_kind, resource_id, version_id)
         VALUES ($1, $2, $3, $4)",
    )
    .bind(peer.as_str())
    .bind(held.resource.kind.as_str())
    .bind(&held.resource.id)
    .bind(&held.version_id)
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn record_peer_acknowledged(
    conn: &mut SqliteConnection,
    peer: &DeviceId,
    version_id: &str,
) -> Result<(), VersionError> {
    let header = store::require_header(conn, version_id).await?;
    record_peer_holds(conn, peer, &header).await
}

pub async fn peer_heads(
    conn: &mut SqliteConnection,
    peer: &DeviceId,
    resource: &ResourceRef,
) -> Result<Vec<VersionHeader>, VersionError> {
    let ids: Vec<String> = sqlx::query_scalar(
        "SELECT version_id FROM sync_peer_heads
         WHERE peer_device_id = $1 AND resource_kind = $2 AND resource_id = $3
         ORDER BY version_id",
    )
    .bind(peer.as_str())
    .bind(resource.kind.as_str())
    .bind(&resource.id)
    .fetch_all(&mut *conn)
    .await?;
    let mut headers = Vec::with_capacity(ids.len());
    for id in ids {
        headers.push(store::require_header(conn, &id).await?);
    }
    Ok(headers)
}

pub async fn versions_to_send(
    conn: &mut SqliteConnection,
    peer: &DeviceId,
) -> Result<Vec<VersionBundle>, VersionError> {
    let head_ids: Vec<String> = sqlx::query_scalar(
        "SELECT version_id FROM sync_local_heads ORDER BY resource_kind, resource_id",
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut outgoing = Vec::new();
    for id in head_ids {
        let head = store::require_header(conn, &id).await?;
        let known = peer_heads(conn, peer, &head.resource).await?;
        if known.iter().any(|held| held.satisfies_advertised(&head)) {
            continue;
        }
        let payload = store::load_payload(conn, &id).await?;
        outgoing.push(VersionBundle {
            header: head,
            payload,
        });
    }
    Ok(outgoing)
}
