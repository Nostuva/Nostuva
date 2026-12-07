use serde::{Deserialize, Serialize};
use sqlx::SqliteConnection;

use crate::sync::resolution::{ConflictKind, ResolutionError, ResolutionResult};
use crate::vault::{
    inspect_blob, open_conflict_record, seal_conflict_record, BlobId, SpaceId, UnlockedSpace,
};

pub const RECORD_FORMAT: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConflictRecord {
    pub format: u32,
    pub conflict_id: String,
    pub memory_id: String,
    pub local_version_id: String,
    pub remote_version_id: String,
    pub kind: ConflictKind,
    pub local_device: String,
    pub remote_device: String,
    pub local_changed_at: i64,
    pub remote_changed_at: i64,
    pub detected_at: i64,
}

#[derive(Clone, Debug)]
pub struct StoredRow {
    pub conflict_id: String,
    pub space_id: String,
    pub bytes: Vec<u8>,
}

pub fn seal_record(space: &UnlockedSpace, record: &ConflictRecord) -> ResolutionResult<Vec<u8>> {
    let conflict_id = BlobId::parse(&record.conflict_id)?;
    let encoded =
        serde_json::to_vec(record).map_err(|e| ResolutionError::Invalid(e.to_string()))?;
    Ok(seal_conflict_record(space, conflict_id, &encoded)?.bytes)
}

pub fn open_record(space: &UnlockedSpace, bytes: &[u8]) -> ResolutionResult<ConflictRecord> {
    let plaintext = open_conflict_record(space, bytes)?;
    let record: ConflictRecord = serde_json::from_slice(&plaintext)
        .map_err(|e| ResolutionError::Invalid(format!("conflict record: {e}")))?;
    if record.format != RECORD_FORMAT {
        return Err(ResolutionError::Invalid(format!(
            "conflict record format {}",
            record.format
        )));
    }
    let outer = inspect_blob(bytes)?;
    if outer.blob_id.to_hex() != record.conflict_id {
        return Err(ResolutionError::Invalid(
            "conflict record names another conflict".to_string(),
        ));
    }
    Ok(record)
}

pub async fn rows_of_space(
    conn: &mut SqliteConnection,
    space_id: SpaceId,
) -> ResolutionResult<Vec<StoredRow>> {
    let rows: Vec<(String, String, Vec<u8>)> = sqlx::query_as(
        "SELECT conflict_id, space_id, bytes FROM vault_conflicts
         WHERE space_id = $1 ORDER BY conflict_id",
    )
    .bind(space_id.to_hex())
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().map(into_row).collect())
}

pub async fn all_rows(conn: &mut SqliteConnection) -> ResolutionResult<Vec<StoredRow>> {
    let rows: Vec<(String, String, Vec<u8>)> = sqlx::query_as(
        "SELECT conflict_id, space_id, bytes FROM vault_conflicts ORDER BY space_id, conflict_id",
    )
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().map(into_row).collect())
}

pub async fn row_by_id(
    conn: &mut SqliteConnection,
    conflict_id: &str,
) -> ResolutionResult<Option<StoredRow>> {
    let row: Option<(String, String, Vec<u8>)> = sqlx::query_as(
        "SELECT conflict_id, space_id, bytes FROM vault_conflicts WHERE conflict_id = $1",
    )
    .bind(conflict_id)
    .fetch_optional(conn)
    .await?;
    Ok(row.map(into_row))
}

fn into_row((conflict_id, space_id, bytes): (String, String, Vec<u8>)) -> StoredRow {
    StoredRow {
        conflict_id,
        space_id,
        bytes,
    }
}

pub async fn put_row(
    conn: &mut SqliteConnection,
    space_id: SpaceId,
    bytes: &[u8],
) -> ResolutionResult<()> {
    let outer = inspect_blob(bytes)?;
    sqlx::query(
        "INSERT INTO vault_conflicts (conflict_id, space_id, padded_len, bytes)
         VALUES ($1, $2, $3, $4)
         ON CONFLICT (conflict_id) DO UPDATE SET
           padded_len = excluded.padded_len, bytes = excluded.bytes
         WHERE vault_conflicts.space_id = excluded.space_id",
    )
    .bind(outer.blob_id.to_hex())
    .bind(space_id.to_hex())
    .bind(outer.padded_len as i64)
    .bind(bytes)
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn delete_row(conn: &mut SqliteConnection, conflict_id: &str) -> ResolutionResult<()> {
    sqlx::query("DELETE FROM vault_conflicts WHERE conflict_id = $1")
        .bind(conflict_id)
        .execute(conn)
        .await?;
    Ok(())
}
