use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::error::VersionError;
use super::vector::{Causality, DeviceId, VersionVector};
use crate::sync::capture::ResourceRef;

pub const MAX_PARENTS: usize = 16;
pub const VERSION_ID_LEN: usize = 32;

pub fn new_version_id() -> String {
    Uuid::new_v4().simple().to_string()
}

pub fn is_version_id(text: &str) -> bool {
    text.len() == VERSION_ID_LEN && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VersionHeader {
    pub version_id: String,
    pub resource: ResourceRef,
    pub origin: DeviceId,
    pub dot: i64,
    pub vector: VersionVector,
    pub parents: Vec<String>,
    pub tombstone: bool,
    pub content_hash: Option<String>,
    pub created_at: i64,
}

impl VersionHeader {
    pub fn successor(
        device: &DeviceId,
        resource: &ResourceRef,
        parents: &[&VersionHeader],
        content_hash: Option<String>,
    ) -> Self {
        let inherited = parents
            .iter()
            .fold(VersionVector::default(), |merged, parent| {
                merged.merged(&parent.vector)
            });
        let (vector, dot) = inherited.advanced(device);
        let mut parent_ids: Vec<String> = parents.iter().map(|p| p.version_id.clone()).collect();
        parent_ids.sort();
        Self {
            version_id: new_version_id(),
            resource: resource.clone(),
            origin: device.clone(),
            dot,
            vector,
            parents: parent_ids,
            tombstone: content_hash.is_none(),
            content_hash,
            created_at: 0,
        }
    }

    pub fn includes_content(&self, other: &Self) -> bool {
        self.resource == other.resource
            && match self.vector.compare(&other.vector) {
                Causality::Dominates => true,
                Causality::Equal => self.content_hash == other.content_hash,
                _ => false,
            }
    }

    pub fn satisfies_advertised(&self, other: &Self) -> bool {
        self.includes_content(other)
            && (self.vector != other.vector || self.version_id <= other.version_id)
    }

    pub(super) fn joined_with(&self, other: &Self) -> Result<Self, VersionError> {
        if self.resource != other.resource {
            return Err(VersionError::invalid("a join must name one resource"));
        }
        match self.vector.compare(&other.vector) {
            Causality::Equal => {
                return Ok(
                    if self.content_hash == other.content_hash && other.version_id < self.version_id
                    {
                        other.clone()
                    } else {
                        self.clone()
                    },
                );
            }
            Causality::Dominates => return Ok(self.clone()),
            Causality::Dominated if self.content_hash == other.content_hash => {
                return Ok(other.clone())
            }
            Causality::Dominated => {
                return Err(VersionError::invalid(
                    "cannot adopt older content as an automatic join",
                ))
            }
            Causality::Concurrent => {}
        }
        let vector = self.vector.merged(&other.vector);
        let (origin, dot) = vector
            .entries()
            .next()
            .map(|(id, value)| (DeviceId::parse(id), value))
            .ok_or_else(|| VersionError::invalid("a join needs causal events"))?;
        let origin = origin?;
        let mut parents = vec![self.version_id.clone(), other.version_id.clone()];
        parents.sort();
        let parent_json = serde_json::to_string(&parents)
            .map_err(|error| VersionError::invalid(error.to_string()))?;
        let vector_json = vector.to_json();
        let dot_text = dot.to_string();
        let mut digest = Sha256::new();
        digest.update(b"nostuva:sync:zero-event-join:v1\0");
        for part in [
            self.resource.kind.as_str(),
            &self.resource.id,
            parent_json.as_str(),
            vector_json.as_str(),
            self.content_hash.as_deref().unwrap_or(""),
            origin.as_str(),
            dot_text.as_str(),
        ] {
            digest.update((part.len() as u64).to_be_bytes());
            digest.update(part.as_bytes());
        }
        let header = Self {
            version_id: hex::encode(&digest.finalize()[..16]),
            resource: self.resource.clone(),
            origin,
            dot,
            vector,
            parents,
            tombstone: self.tombstone,
            content_hash: self.content_hash.clone(),
            created_at: 0,
        };
        header.validate()?;
        Ok(header)
    }

    pub fn same_version_as(&self, other: &Self) -> bool {
        Self {
            created_at: other.created_at,
            ..self.clone()
        } == *other
    }

    pub fn validate(&self) -> Result<(), VersionError> {
        if !is_version_id(&self.version_id) {
            return Err(VersionError::invalid(
                "version id is not 32 lowercase hex digits",
            ));
        }
        if self.resource.id.is_empty() {
            return Err(VersionError::invalid("resource id is empty"));
        }
        if self.parents.len() > MAX_PARENTS {
            return Err(VersionError::invalid(format!(
                "{} parents, limit is {MAX_PARENTS}",
                self.parents.len()
            )));
        }
        if !self.parents.iter().all(|parent| is_version_id(parent))
            || self.parents.contains(&self.version_id)
            || self.parents.windows(2).any(|pair| pair[0] >= pair[1])
        {
            return Err(VersionError::invalid(
                "parents must be distinct version ids in order",
            ));
        }
        if self.dot < 1 || self.vector.counter(self.origin.as_str()) != self.dot {
            return Err(VersionError::invalid(
                "the dot must be the origin's vector entry",
            ));
        }
        match (&self.content_hash, self.tombstone) {
            (None, true) => Ok(()),
            (Some(hash), false) if crate::aggregate::is_content_hash(hash) => Ok(()),
            _ => Err(VersionError::invalid(
                "a tombstone has no content hash and any other version has exactly one",
            )),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VersionBundle {
    pub header: VersionHeader,
    pub payload: Option<Vec<u8>>,
}
