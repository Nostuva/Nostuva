use serde::{Deserialize, Serialize};

use super::wire::WireVersion;

pub const PROTOCOL_VERSION: u16 = 2;
pub const CHUNK_BYTES: usize = 256 * 1024;
pub const MAX_META_BYTES: usize = 512 * 1024;
pub const MAX_FRAME_BYTES: usize = CHUNK_BYTES + MAX_META_BYTES + 4;
pub const MANIFEST_PAGE_ENTRIES: u32 = 256;
pub const MANIFEST_PAGE_BYTES: usize = 256 * 1024;
pub const MAX_NEED_ITEMS: usize = 256;
pub const MAX_ACK_ENTRIES: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ManifestScope {
    Plain,
    Vault,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Formats {
    pub aggregate: u32,
    pub sealed_blob: u8,
    pub sealed_header: u32,
    pub sealed_object: u8,
    pub sealed_profile: u32,
}

impl Formats {
    pub fn current() -> Self {
        Self {
            aggregate: crate::aggregate::PACKAGE_FORMAT,
            sealed_blob: crate::vault::BLOB_FORMAT,
            sealed_header: crate::vault::HEADER_FORMAT,
            sealed_object: crate::vault::OBJECT_FORMAT,
            sealed_profile: crate::vault::PROFILE_FORMAT,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceProfile {
    pub name: String,
    pub platform: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HelloFrame {
    pub protocol: u16,
    pub device_id: String,
    pub formats: Formats,
    pub chunk_bytes: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<DeviceProfile>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub space_dashboard_visibility: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub automatic_spaces: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub protected_automatic_spaces: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub requires_private_membership: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum BlobKey {
    Version(String),
    Sealed(String),
    Object(String),
    File(String),
    Thumbnail(String),
}

impl BlobKey {
    pub fn is_well_formed(&self) -> bool {
        match self {
            Self::Version(id) => crate::sync::versions::is_version_id(id),
            Self::Sealed(id) | Self::Object(id) => is_opaque_id(id),
            Self::File(hash) | Self::Thumbnail(hash) => crate::aggregate::is_content_hash(hash),
        }
    }
}

pub fn is_opaque_id(text: &str) -> bool {
    text.len() == 32 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "entry", rename_all = "snake_case")]
pub enum ManifestEntry {
    Head {
        version: WireVersion,
        payload_len: u64,
    },
    Space {
        space_id: String,
        descriptor: String,
        epoch: u32,
    },
    Blob {
        space_id: String,
        blob_id: String,
        len: u32,
    },
    Object {
        space_id: String,
        object_id: String,
        len: u64,
        sha256: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AckEntry {
    pub key: BlobKey,
    pub sha256: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AncestryRequest {
    pub resource_id: String,
    pub roots: Vec<String>,
    pub known_ids: Vec<String>,
    pub continuation: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "entry", rename_all = "snake_case")]
pub enum AncestorEntry {
    Header { version: WireVersion },
    Unavailable { version_id: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "frame", rename_all = "snake_case")]
pub enum Frame {
    Hello(HelloFrame),
    ManifestRequest {
        scope: ManifestScope,
        after: Option<String>,
        limit: u32,
    },
    ManifestPage {
        scope: ManifestScope,
        entries: Vec<ManifestEntry>,
        next: Option<String>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        requires_private_membership: bool,
    },
    NeedVersions {
        version_ids: Vec<String>,
    },
    NeedAncestry(AncestryRequest),
    AncestryPage {
        entries: Vec<AncestorEntry>,
        continuation: Option<String>,
        limited: bool,
    },
    CancelAncestry {
        continuation: String,
    },
    AncestryCancelled,
    VersionEnvelope {
        version: WireVersion,
        payload_len: u64,
    },
    VersionUnavailable {
        version_id: String,
    },
    NeedBlobs {
        items: Vec<BlobKey>,
    },
    NeedBlobFrom {
        key: BlobKey,
        from_chunk: u32,
        prefix_sha256: String,
    },
    BlobStart {
        key: BlobKey,
        len: u64,
        sha256: String,
        #[serde(default)]
        from_chunk: u32,
    },
    BlobUnavailable {
        key: BlobKey,
    },
    BlobChunk {
        key: BlobKey,
        index: u32,
        last: bool,
    },
    ApplyAck {
        entries: Vec<AckEntry>,
    },
    AckRecorded {
        recorded: u32,
        refused: u32,
    },
    Bye,
    Fault {
        code: String,
        message: String,
    },
}

impl Frame {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Hello(_) => "hello",
            Self::ManifestRequest { .. } => "manifest request",
            Self::ManifestPage { .. } => "manifest page",
            Self::NeedVersions { .. } => "need versions",
            Self::NeedAncestry(_) => "need ancestry",
            Self::AncestryPage { .. } => "ancestry page",
            Self::CancelAncestry { .. } => "cancel ancestry",
            Self::AncestryCancelled => "ancestry cancelled",
            Self::VersionEnvelope { .. } => "version envelope",
            Self::VersionUnavailable { .. } => "version unavailable",
            Self::NeedBlobs { .. } => "need blobs",
            Self::NeedBlobFrom { .. } => "need blob from chunk",
            Self::BlobStart { .. } => "blob start",
            Self::BlobUnavailable { .. } => "blob unavailable",
            Self::BlobChunk { .. } => "blob chunk",
            Self::ApplyAck { .. } => "apply ack",
            Self::AckRecorded { .. } => "ack recorded",
            Self::Bye => "bye",
            Self::Fault { .. } => "fault",
        }
    }

    pub fn carries_data(&self) -> bool {
        matches!(self, Self::BlobChunk { .. })
    }
}
