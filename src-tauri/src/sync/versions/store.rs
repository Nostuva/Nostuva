use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqliteConnection};

use super::error::VersionError;
use super::model::{VersionBundle, VersionHeader};
use super::vector::{DeviceId, VersionVector};
use crate::sync::capture::{ResourceKind, ResourceRef};

const HEADER_COLUMNS: &str = "version_id, resource_kind, resource_id, origin_device, dot,
    vector_json, tombstone, content_hash, created_at";

pub(super) fn parse_kind(text: &str) -> Result<ResourceKind, VersionError> {
    match text {
        "memory" => Ok(ResourceKind::Memory),
        "space" => Ok(ResourceKind::Space),
        "tag" => Ok(ResourceKind::Tag),
        other => Err(VersionError::invalid(format!("resource kind {other:?}"))),
    }
}

async fn parents_of(
    conn: &mut SqliteConnection,
    version_id: &str,
) -> Result<Vec<String>, VersionError> {
    Ok(sqlx::query_scalar(
        "SELECT parent_version_id FROM sync_version_parents
         WHERE version_id = $1 ORDER BY parent_version_id",
    )
    .bind(version_id)
    .fetch_all(conn)
    .await?)
}

async fn header_from_row(
    conn: &mut SqliteConnection,
    row: &SqliteRow,
) -> Result<VersionHeader, VersionError> {
    let version_id: String = row.try_get("version_id")?;
    let kind = parse_kind(row.try_get::<&str, _>("resource_kind")?)?;
    Ok(VersionHeader {
        resource: ResourceRef::new(kind, row.try_get::<String, _>("resource_id")?),
        origin: DeviceId::parse(row.try_get::<&str, _>("origin_device")?)?,
        dot: row.try_get("dot")?,
        vector: VersionVector::from_json(row.try_get::<&str, _>("vector_json")?)?,
        parents: parents_of(conn, &version_id).await?,
        tombstone: row.try_get::<i64, _>("tombstone")? != 0,
        content_hash: row.try_get("content_hash")?,
        created_at: row.try_get("created_at")?,
        version_id,
    })
}

pub async fn load_header(
    conn: &mut SqliteConnection,
    version_id: &str,
) -> Result<Option<VersionHeader>, VersionError> {
    let row = sqlx::query(&format!(
        "SELECT {HEADER_COLUMNS} FROM sync_versions WHERE version_id = $1"
    ))
    .bind(version_id)
    .fetch_optional(&mut *conn)
    .await?;
    match row {
        Some(row) => Ok(Some(header_from_row(conn, &row).await?)),
        None => Ok(None),
    }
}

pub async fn require_header(
    conn: &mut SqliteConnection,
    version_id: &str,
) -> Result<VersionHeader, VersionError> {
    load_header(conn, version_id)
        .await?
        .ok_or_else(|| VersionError::invalid(format!("version {version_id} is not stored")))
}

pub async fn load_payload(
    conn: &mut SqliteConnection,
    version_id: &str,
) -> Result<Option<Vec<u8>>, VersionError> {
    Ok(
        sqlx::query_scalar("SELECT payload FROM sync_version_payloads WHERE version_id = $1")
            .bind(version_id)
            .fetch_optional(conn)
            .await?,
    )
}

pub(super) async fn load_verified_payload(
    conn: &mut SqliteConnection,
    header: &VersionHeader,
) -> Result<Option<Vec<u8>>, VersionError> {
    let mut bytes = load_payload(conn, &header.version_id).await?;
    if bytes.is_none() {
        if let Some(hash) = &header.content_hash {
            bytes = sqlx::query_scalar("SELECT p.payload FROM sync_version_payloads p JOIN sync_versions v ON v.version_id = p.version_id WHERE v.resource_kind = $1 AND v.resource_id = $2 AND v.content_hash = $3 ORDER BY v.version_id LIMIT 1")
                .bind(header.resource.kind.as_str()).bind(&header.resource.id).bind(hash).fetch_optional(&mut *conn).await?;
        }
    }
    if bytes.is_some() || header.tombstone {
        super::payload::validate_bundle(&VersionBundle {
            header: header.clone(),
            payload: bytes.clone(),
        })?;
    }
    Ok(bytes)
}

pub async fn load_bundle(
    conn: &mut SqliteConnection,
    version_id: &str,
) -> Result<Option<VersionBundle>, VersionError> {
    let Some(header) = load_header(conn, version_id).await? else {
        return Ok(None);
    };
    let payload = load_payload(conn, version_id).await?;
    Ok(Some(VersionBundle { header, payload }))
}

pub async fn insert_header(
    conn: &mut SqliteConnection,
    header: &VersionHeader,
) -> Result<(), VersionError> {
    sqlx::query(
        "INSERT INTO sync_versions
           (version_id, resource_kind, resource_id, origin_device, dot, vector_json,
            tombstone, content_hash)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(&header.version_id)
    .bind(header.resource.kind.as_str())
    .bind(&header.resource.id)
    .bind(header.origin.as_str())
    .bind(header.dot)
    .bind(header.vector.to_json())
    .bind(header.tombstone)
    .bind(&header.content_hash)
    .execute(&mut *conn)
    .await?;
    for parent in &header.parents {
        sqlx::query(
            "INSERT INTO sync_version_parents (version_id, parent_version_id) VALUES ($1, $2)",
        )
        .bind(&header.version_id)
        .bind(parent)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

pub async fn insert_payload(
    conn: &mut SqliteConnection,
    version_id: &str,
    payload: &[u8],
) -> Result<(), VersionError> {
    sqlx::query(
        "INSERT OR IGNORE INTO sync_version_payloads (version_id, payload) VALUES ($1, $2)",
    )
    .bind(version_id)
    .bind(payload)
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn local_head(
    conn: &mut SqliteConnection,
    resource: &ResourceRef,
) -> Result<Option<VersionHeader>, VersionError> {
    let version_id: Option<String> = sqlx::query_scalar(
        "SELECT version_id FROM sync_local_heads WHERE resource_kind = $1 AND resource_id = $2",
    )
    .bind(resource.kind.as_str())
    .bind(&resource.id)
    .fetch_optional(&mut *conn)
    .await?;
    match version_id {
        Some(version_id) => load_header(conn, &version_id).await,
        None => Ok(None),
    }
}

pub async fn set_local_head(
    conn: &mut SqliteConnection,
    resource: &ResourceRef,
    version_id: &str,
) -> Result<(), VersionError> {
    sqlx::query(
        "INSERT INTO sync_local_heads (resource_kind, resource_id, version_id) VALUES ($1, $2, $3)
         ON CONFLICT (resource_kind, resource_id) DO UPDATE SET version_id = excluded.version_id",
    )
    .bind(resource.kind.as_str())
    .bind(&resource.id)
    .bind(version_id)
    .execute(conn)
    .await?;
    Ok(())
}
