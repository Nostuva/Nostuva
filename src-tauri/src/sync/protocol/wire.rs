use serde::{Deserialize, Serialize};

use crate::sync::capture::{ResourceKind, ResourceRef};
use crate::sync::versions::{DeviceId, VersionError, VersionHeader, VersionVector};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WireVersion {
    pub version_id: String,
    pub resource_kind: String,
    pub resource_id: String,
    pub origin: String,
    pub dot: i64,
    pub vector: Vec<(String, i64)>,
    pub parents: Vec<String>,
    pub tombstone: bool,
    pub content_hash: Option<String>,
    pub created_at: i64,
}

fn parse_kind(text: &str) -> Result<ResourceKind, VersionError> {
    match text {
        "memory" => Ok(ResourceKind::Memory),
        "space" => Ok(ResourceKind::Space),
        "tag" => Ok(ResourceKind::Tag),
        other => Err(VersionError::invalid(format!("resource kind {other:?}"))),
    }
}

impl WireVersion {
    pub fn from_header(header: &VersionHeader) -> Self {
        Self {
            version_id: header.version_id.clone(),
            resource_kind: header.resource.kind.as_str().to_string(),
            resource_id: header.resource.id.clone(),
            origin: header.origin.as_str().to_string(),
            dot: header.dot,
            vector: header
                .vector
                .entries()
                .map(|(device, counter)| (device.to_string(), counter))
                .collect(),
            parents: header.parents.clone(),
            tombstone: header.tombstone,
            content_hash: header.content_hash.clone(),
            created_at: header.created_at,
        }
    }

    pub fn into_header(self) -> Result<VersionHeader, VersionError> {
        let header = VersionHeader {
            version_id: self.version_id,
            resource: ResourceRef::new(parse_kind(&self.resource_kind)?, self.resource_id),
            origin: DeviceId::parse(&self.origin)?,
            dot: self.dot,
            vector: VersionVector::from_entries(self.vector)?,
            parents: self.parents,
            tombstone: self.tombstone,
            content_hash: self.content_hash,
            created_at: self.created_at,
        };
        header.validate()?;
        Ok(header)
    }
}
