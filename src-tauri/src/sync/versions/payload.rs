use sha2::{Digest, Sha256};
use sqlx::SqliteConnection;

use super::error::VersionError;
use super::model::VersionBundle;
use crate::aggregate::{
    read_memory_aggregate, read_space_descriptor, read_tag_descriptor, AggregateError,
    MemoryAggregateV1, Package, SpaceDescriptorV1, TagDescriptorV1,
};
use crate::sync::capture::{ResourceKind, ResourceRef};

pub enum Snapshot {
    Content { bytes: Vec<u8>, hash: String },
    Deleted,
}

pub fn content_hash(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

pub async fn snapshot(
    conn: &mut SqliteConnection,
    resource: &ResourceRef,
) -> Result<Snapshot, VersionError> {
    let encoded = match resource.kind {
        ResourceKind::Memory => read_memory_aggregate(conn, &resource.id)
            .await
            .and_then(|found| found.map(|package| package.encode()).transpose()),
        ResourceKind::Space => read_space_descriptor(conn, &resource.id)
            .await
            .and_then(|found| found.map(|package| package.encode()).transpose()),
        ResourceKind::Tag => read_tag_descriptor(conn, &resource.id)
            .await
            .and_then(|found| found.map(|package| package.encode()).transpose()),
    };
    match encoded {
        Ok(Some(bytes)) => Ok(Snapshot::Content {
            hash: content_hash(&bytes),
            bytes,
        }),
        Ok(None) => Ok(Snapshot::Deleted),
        Err(error) => Err(error.into()),
    }
}

pub fn validate_bundle(bundle: &VersionBundle) -> Result<(), VersionError> {
    let header = &bundle.header;
    header.validate()?;
    match (&bundle.payload, &header.content_hash) {
        (None, None) => Ok(()),
        (Some(bytes), Some(hash)) => {
            if &content_hash(bytes) != hash {
                return Err(VersionError::invalid(
                    "payload does not match its content hash",
                ));
            }
            validate_package_identity(&header.resource, bytes)
        }
        (None, Some(_)) => Err(VersionError::invalid("a content version needs its payload")),
        (Some(_), None) => Err(VersionError::invalid("a tombstone carries no payload")),
    }
}

fn validate_package_identity(resource: &ResourceRef, bytes: &[u8]) -> Result<(), VersionError> {
    let package_id = match resource.kind {
        ResourceKind::Memory => MemoryAggregateV1::decode(bytes)?.memory.id,
        ResourceKind::Space => SpaceDescriptorV1::decode(bytes)?.id,
        ResourceKind::Tag => TagDescriptorV1::decode(bytes)?.tag_key,
    };
    if package_id == resource.id {
        Ok(())
    } else {
        Err(VersionError::invalid(
            "payload describes a different resource",
        ))
    }
}
