use ed25519_dalek::VerifyingKey;
use sqlx::SqliteConnection;

use super::blob::inspect_blob;
use super::descriptor::SpaceKeyDescriptor;
use super::error::VaultError;
use super::gc::GcList;
use super::ids::{BlobId, ObjectId, SpaceId};
use super::object::{inspect_object_header, ObjectDigest, OBJECT_HEADER_LEN};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stored {
    New,
    AlreadyHeld,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectManifestEntry {
    pub object_id: ObjectId,
    pub ciphertext_len: u64,
    pub ciphertext_sha256: String,
}

pub async fn put_descriptor(
    conn: &mut SqliteConnection,
    descriptor: &SpaceKeyDescriptor,
) -> Result<Stored, VaultError> {
    let encoded = descriptor.encode();
    let space_id = descriptor.space_id().to_hex();
    let held: Option<Vec<u8>> =
        sqlx::query_scalar("SELECT descriptor FROM vault_spaces WHERE space_id = $1")
            .bind(&space_id)
            .fetch_optional(&mut *conn)
            .await?;
    match held {
        Some(bytes) if bytes == encoded => Ok(Stored::AlreadyHeld),
        Some(_) => Err(VaultError::DescriptorMismatch),
        None => {
            sqlx::query(
                "INSERT INTO vault_spaces (space_id, descriptor, epoch) VALUES ($1, $2, $3)",
            )
            .bind(&space_id)
            .bind(encoded)
            .bind(descriptor.epoch() as i64)
            .execute(&mut *conn)
            .await?;
            Ok(Stored::New)
        }
    }
}

pub async fn replace_descriptor_after_rewrap(
    conn: &mut SqliteConnection,
    descriptor: &SpaceKeyDescriptor,
) -> Result<(), VaultError> {
    let held = get_descriptor(conn, descriptor.space_id())
        .await?
        .ok_or(VaultError::UnknownSpace)?;
    if held.epoch() != descriptor.epoch() {
        return Err(VaultError::DescriptorMismatch);
    }
    sqlx::query("UPDATE vault_spaces SET descriptor = $2 WHERE space_id = $1")
        .bind(descriptor.space_id().to_hex())
        .bind(descriptor.encode())
        .execute(&mut *conn)
        .await?;
    Ok(())
}

pub async fn get_descriptor(
    conn: &mut SqliteConnection,
    space_id: SpaceId,
) -> Result<Option<SpaceKeyDescriptor>, VaultError> {
    let bytes: Option<Vec<u8>> =
        sqlx::query_scalar("SELECT descriptor FROM vault_spaces WHERE space_id = $1")
            .bind(space_id.to_hex())
            .fetch_optional(&mut *conn)
            .await?;
    bytes
        .map(|bytes| SpaceKeyDescriptor::decode(&bytes))
        .transpose()
}

pub async fn put_blob(conn: &mut SqliteConnection, bytes: &[u8]) -> Result<Stored, VaultError> {
    let outer = inspect_blob(bytes)?;
    require_space(conn, outer.space_id).await?;
    let blob_id = outer.blob_id.to_hex();
    let held: Option<Vec<u8>> =
        sqlx::query_scalar("SELECT bytes FROM vault_blobs WHERE blob_id = $1")
            .bind(&blob_id)
            .fetch_optional(&mut *conn)
            .await?;
    match held {
        Some(existing) if existing == bytes => Ok(Stored::AlreadyHeld),
        Some(_) => Err(VaultError::BlobConflict),
        None => {
            sqlx::query(
                "INSERT INTO vault_blobs (blob_id, space_id, padded_len, bytes) VALUES ($1, $2, $3, $4)",
            )
            .bind(&blob_id)
            .bind(outer.space_id.to_hex())
            .bind(outer.padded_len as i64)
            .bind(bytes)
            .execute(&mut *conn)
            .await?;
            Ok(Stored::New)
        }
    }
}

pub async fn get_blob(
    conn: &mut SqliteConnection,
    blob_id: BlobId,
) -> Result<Option<Vec<u8>>, VaultError> {
    Ok(
        sqlx::query_scalar("SELECT bytes FROM vault_blobs WHERE blob_id = $1")
            .bind(blob_id.to_hex())
            .fetch_optional(&mut *conn)
            .await?,
    )
}

pub async fn blob_ids(
    conn: &mut SqliteConnection,
    space_id: SpaceId,
) -> Result<Vec<BlobId>, VaultError> {
    let ids: Vec<String> =
        sqlx::query_scalar("SELECT blob_id FROM vault_blobs WHERE space_id = $1 ORDER BY blob_id")
            .bind(space_id.to_hex())
            .fetch_all(&mut *conn)
            .await?;
    ids.iter().map(|id| BlobId::parse(id)).collect()
}

pub async fn apply_signed_gc_list(
    conn: &mut SqliteConnection,
    signed: &[u8],
    account_key: &VerifyingKey,
) -> Result<usize, VaultError> {
    let list = GcList::verify(signed, account_key)?;
    require_space(conn, list.space_id).await?;
    let mut removed = 0;
    for blob_id in &list.obsolete_blobs {
        let result = sqlx::query("DELETE FROM vault_blobs WHERE blob_id = $1 AND space_id = $2")
            .bind(blob_id.to_hex())
            .bind(list.space_id.to_hex())
            .execute(&mut *conn)
            .await?;
        removed += result.rows_affected() as usize;
    }
    Ok(removed)
}

pub async fn put_object_manifest(
    conn: &mut SqliteConnection,
    header_bytes: &[u8],
    digest: &ObjectDigest,
) -> Result<Stored, VaultError> {
    let header = inspect_object_header(header_bytes)?;
    require_space(conn, header.space_id).await?;
    if digest.ciphertext_len < OBJECT_HEADER_LEN as u64 {
        return Err(VaultError::InvalidObject(
            "ciphertext length is shorter than the header",
        ));
    }
    let object_id = header.object_id.to_hex();
    let held: Option<(i64, String)> = sqlx::query_as(
        "SELECT ciphertext_len, ciphertext_sha256 FROM vault_objects WHERE object_id = $1",
    )
    .bind(&object_id)
    .fetch_optional(&mut *conn)
    .await?;
    let sha = digest.ciphertext_sha256_hex();
    match held {
        Some((len, held_sha)) if len as u64 == digest.ciphertext_len && held_sha == sha => {
            Ok(Stored::AlreadyHeld)
        }
        Some(_) => Err(VaultError::BlobConflict),
        None => {
            sqlx::query(
                "INSERT INTO vault_objects (object_id, space_id, ciphertext_len, ciphertext_sha256)
                 VALUES ($1, $2, $3, $4)",
            )
            .bind(&object_id)
            .bind(header.space_id.to_hex())
            .bind(digest.ciphertext_len as i64)
            .bind(sha)
            .execute(&mut *conn)
            .await?;
            Ok(Stored::New)
        }
    }
}

pub async fn object_manifest(
    conn: &mut SqliteConnection,
    space_id: SpaceId,
) -> Result<Vec<ObjectManifestEntry>, VaultError> {
    let rows: Vec<(String, i64, String)> = sqlx::query_as(
        "SELECT object_id, ciphertext_len, ciphertext_sha256 FROM vault_objects
         WHERE space_id = $1 ORDER BY object_id",
    )
    .bind(space_id.to_hex())
    .fetch_all(&mut *conn)
    .await?;
    rows.into_iter()
        .map(|(id, len, sha)| {
            Ok(ObjectManifestEntry {
                object_id: ObjectId::parse(&id)?,
                ciphertext_len: len as u64,
                ciphertext_sha256: sha,
            })
        })
        .collect()
}

async fn require_space(conn: &mut SqliteConnection, space_id: SpaceId) -> Result<(), VaultError> {
    let known: Option<i64> = sqlx::query_scalar("SELECT 1 FROM vault_spaces WHERE space_id = $1")
        .bind(space_id.to_hex())
        .fetch_optional(&mut *conn)
        .await?;
    known.map(|_| ()).ok_or(VaultError::UnknownSpace)
}
