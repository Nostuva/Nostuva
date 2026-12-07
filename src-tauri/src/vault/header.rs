use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::error::VaultError;
use super::ids::ObjectId;
use crate::aggregate::is_content_hash;
use crate::sync::versions::{is_version_id, VersionVector, MAX_PARENTS};

pub const HEADER_FORMAT: u32 = 1;
pub const MAX_OBJECT_REFS: usize = 4096;
pub const MAX_ENCODED_HEADER_BYTES: usize = 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObjectRole {
    Original,
    Thumbnail,
}

impl ObjectRole {
    pub(super) fn tag(self) -> u8 {
        match self {
            ObjectRole::Original => 1,
            ObjectRole::Thumbnail => 2,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObjectRef {
    pub object_id: ObjectId,
    pub role: ObjectRole,
    pub content_hash: String,
    pub plaintext_len: u64,
    pub ciphertext_len: u64,
    pub ciphertext_sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SealedHeaderV1 {
    pub format: u32,
    pub memory_id: String,
    pub version_id: String,
    pub origin_device: String,
    pub parents: Vec<String>,
    pub vector: VersionVector,
    pub version_created_at: i64,
    pub memory_updated_at: i64,
    pub tombstone: bool,
    pub content_hash: Option<String>,
    pub object_refs: Vec<ObjectRef>,
}

impl SealedHeaderV1 {
    pub fn encode(&self) -> Result<Vec<u8>, VaultError> {
        let mut canonical = self.clone();
        canonical
            .object_refs
            .sort_by_key(|reference| reference.object_id);
        canonical.validate()?;
        let bytes =
            serde_json::to_vec(&canonical).map_err(|e| VaultError::header(e.to_string()))?;
        if bytes.len() > MAX_ENCODED_HEADER_BYTES {
            return Err(VaultError::TooLarge {
                bytes: bytes.len() as u64,
                limit: MAX_ENCODED_HEADER_BYTES as u64,
            });
        }
        Ok(bytes)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, VaultError> {
        if bytes.len() > MAX_ENCODED_HEADER_BYTES {
            return Err(VaultError::TooLarge {
                bytes: bytes.len() as u64,
                limit: MAX_ENCODED_HEADER_BYTES as u64,
            });
        }
        let header: Self =
            serde_json::from_slice(bytes).map_err(|e| VaultError::header(e.to_string()))?;
        header.validate()?;
        if header.encode()? != bytes {
            return Err(VaultError::header("not in canonical form"));
        }
        Ok(header)
    }

    pub fn dot(&self) -> i64 {
        self.vector.counter(&self.origin_device)
    }

    fn validate(&self) -> Result<(), VaultError> {
        if self.format != HEADER_FORMAT {
            return Err(VaultError::UnsupportedFormat {
                found: self.format,
                supported: HEADER_FORMAT,
            });
        }
        if self.memory_id.is_empty() {
            return Err(VaultError::header("memory id is empty"));
        }
        if !is_version_id(&self.version_id) {
            return Err(VaultError::header(
                "version id is not 32 lowercase hex digits",
            ));
        }
        self.validate_parents()?;
        self.validate_vector()?;
        match (&self.content_hash, self.tombstone) {
            (None, true) => {}
            (Some(hash), false) if is_content_hash(hash) => {}
            _ => {
                return Err(VaultError::header(
                    "a tombstone has no content hash and any other version has exactly one",
                ))
            }
        }
        self.validate_object_refs()
    }

    fn validate_parents(&self) -> Result<(), VaultError> {
        let ordered = self.parents.windows(2).all(|pair| pair[0] < pair[1]);
        let well_formed = self.parents.iter().all(|parent| is_version_id(parent));
        if self.parents.len() > MAX_PARENTS
            || !ordered
            || !well_formed
            || self.parents.contains(&self.version_id)
        {
            return Err(VaultError::header(
                "parents must be distinct version ids in order",
            ));
        }
        Ok(())
    }

    fn validate_vector(&self) -> Result<(), VaultError> {
        VersionVector::from_entries(
            self.vector
                .entries()
                .map(|(device, counter)| (device.to_string(), counter)),
        )
        .map_err(|error| VaultError::header(error.to_string()))?;
        crate::sync::versions::DeviceId::parse(&self.origin_device)
            .map_err(|error| VaultError::header(error.to_string()))?;
        if self.dot() < 1 {
            return Err(VaultError::header("the origin has no entry in the vector"));
        }
        Ok(())
    }

    fn validate_object_refs(&self) -> Result<(), VaultError> {
        if self.object_refs.len() > MAX_OBJECT_REFS {
            return Err(VaultError::header("too many object references"));
        }
        let ids: BTreeSet<ObjectId> = self.object_refs.iter().map(|r| r.object_id).collect();
        if ids.len() != self.object_refs.len() {
            return Err(VaultError::header("duplicate object reference"));
        }
        for reference in &self.object_refs {
            if !is_content_hash(&reference.content_hash)
                || !is_content_hash(&reference.ciphertext_sha256)
            {
                return Err(VaultError::header("object digest is not sha-256 hex"));
            }
        }
        if self.tombstone && !self.object_refs.is_empty() {
            return Err(VaultError::header("a tombstone references no objects"));
        }
        Ok(())
    }
}
