use sqlx::SqliteConnection;

use super::error::VersionError;

pub async fn prune_payloads(conn: &mut SqliteConnection) -> Result<u64, VersionError> {
    let removed = sqlx::query(
        "DELETE FROM sync_version_payloads
         WHERE NOT EXISTS (
             SELECT 1 FROM sync_local_heads head
             WHERE head.version_id = sync_version_payloads.version_id)
           AND NOT EXISTS (
             SELECT 1 FROM sync_conflicts conflict
             WHERE conflict.status = 'open'
               AND sync_version_payloads.version_id
                   IN (conflict.local_version_id, conflict.remote_version_id))",
    )
    .execute(conn)
    .await?;
    Ok(removed.rows_affected())
}
