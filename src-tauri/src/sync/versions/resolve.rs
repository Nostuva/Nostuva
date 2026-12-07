use sqlx::SqliteConnection;

use super::conflicts::{self, ensure_current};
use super::error::VersionError;
use super::local::{commit_resource, Committed};
use super::model::{VersionBundle, VersionHeader};
use super::payload::{content_hash, validate_bundle};
use super::store;
use super::vector::DeviceId;

pub async fn record_resolution(
    conn: &mut SqliteConnection,
    device: &DeviceId,
    conflict_id: &str,
    expected_local: &str,
    expected_remote: &str,
    resolved_content: Option<&[u8]>,
) -> Result<String, VersionError> {
    let found = conflicts::conflict(conn, conflict_id)
        .await?
        .ok_or_else(|| VersionError::UnknownConflict {
            conflict_id: conflict_id.to_string(),
        })?;
    commit_resource(conn, device, &found.resource).await?;
    let found = ensure_current(conn, conflict_id, expected_local, expected_remote).await?;

    let local = store::require_header(conn, &found.local_version_id).await?;
    let remote = store::require_header(conn, &found.remote_version_id).await?;
    let header = VersionHeader::successor(
        device,
        &found.resource,
        &[&local, &remote],
        resolved_content.map(content_hash),
    );
    validate_bundle(&VersionBundle {
        header: header.clone(),
        payload: resolved_content.map(<[u8]>::to_vec),
    })?;

    store::insert_header(conn, &header).await?;
    if let Some(bytes) = resolved_content {
        store::insert_payload(conn, &header.version_id, bytes).await?;
    }
    store::set_local_head(conn, &found.resource, &header.version_id).await?;
    conflicts::follow_local_head(conn, &header).await?;
    Ok(header.version_id)
}
