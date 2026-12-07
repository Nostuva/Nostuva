use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::aggregate::{MemoryAggregateV1, MemoryRecord, Package};
use crate::sync::versions::VersionVector;
use crate::vault::{
    KdfParams, ObjectId, ObjectRef, ObjectRole, SealedHeaderV1, SealedMemory, SpaceId, SpaceKey,
    UnlockedSpace,
};

pub const PASSWORD: &str = "synthetic password for tests only";
pub const SENTINEL: &str = "SENTINEL-needle-4f2c9a";
pub const MEMORY_ID: &str = "memory-id-b08-7731";
pub const VERSION_ID: &str = "0123456789abcdef0123456789abcdef";
pub const PARENT_ID: &str = "fedcba9876543210fedcba9876543210";
pub const DEVICE: &str = "device-sentinel-a";
pub const VERSION_CREATED_AT: i64 = 1_760_123_456_789;
pub const MEMORY_UPDATED_AT: i64 = 1_760_123_400_123;

pub fn cheap_kdf() -> KdfParams {
    KdfParams::new(19_456, 1, 4).unwrap()
}

pub fn space_with_key(key_byte: u8, space_byte: u8) -> UnlockedSpace {
    UnlockedSpace::new(
        SpaceId::from_bytes([space_byte; 16]),
        1,
        SpaceKey::from_bytes(Zeroizing::new([key_byte; 32])),
    )
}

pub fn space() -> UnlockedSpace {
    space_with_key(0x11, 0x22)
}

pub fn aggregate(memory_id: &str, title: &str, body: &str) -> MemoryAggregateV1 {
    MemoryAggregateV1 {
        memory: MemoryRecord {
            id: memory_id.to_string(),
            kind: "note".to_string(),
            title: Some(title.to_string()),
            body: Some(body.to_string()),
            description: None,
            source_url: None,
            source_kind: None,
            payload_json: None,
            is_pinned: false,
            created_at: 1_760_000_000_001,
            updated_at: MEMORY_UPDATED_AT,
            deleted_at: None,
            date_at: 1_760_000_000_001,
            date_source: crate::aggregate::DateSource::Saved,
        },
        tags: vec![],
        removed_tags: vec![],
        files: vec![],
        attachments: vec![],
        pdf_annotations: Vec::new(),
        voice: None,
        signals: vec![],
        todo: None,
        task_items: vec![],
        counter: None,
        counter_entries: vec![],
        schedules: vec![],
        reset_events: vec![],
        outgoing_links: vec![],
        space_memberships: vec![],
        space_removals: vec![],
        space_layouts: vec![],
    }
}

pub fn live_header(aggregate: &MemoryAggregateV1) -> SealedHeaderV1 {
    SealedHeaderV1 {
        format: 1,
        memory_id: aggregate.memory.id.clone(),
        version_id: VERSION_ID.to_string(),
        origin_device: DEVICE.to_string(),
        parents: vec![PARENT_ID.to_string()],
        vector: VersionVector::from_entries([(DEVICE.to_string(), 3), ("device-b".to_string(), 1)])
            .unwrap(),
        version_created_at: VERSION_CREATED_AT,
        memory_updated_at: MEMORY_UPDATED_AT,
        tombstone: false,
        content_hash: Some(hex::encode(Sha256::digest(aggregate.encode().unwrap()))),
        object_refs: vec![],
    }
}

pub fn live_memory(title: &str, body: &str) -> SealedMemory {
    let aggregate = aggregate(MEMORY_ID, title, body);
    SealedMemory {
        header: live_header(&aggregate),
        aggregate: Some(aggregate),
    }
}

pub fn sentinel_memory() -> SealedMemory {
    live_memory(SENTINEL, &format!("body with {SENTINEL} inside"))
}

pub fn tombstone_memory() -> SealedMemory {
    let mut header = live_header(&aggregate(MEMORY_ID, "", ""));
    header.tombstone = true;
    header.content_hash = None;
    SealedMemory {
        header,
        aggregate: None,
    }
}

pub fn object_ref(object_id: ObjectId, role: ObjectRole) -> ObjectRef {
    ObjectRef {
        object_id,
        role,
        content_hash: hex::encode(Sha256::digest(b"plaintext")),
        plaintext_len: 9,
        ciphertext_len: 4177,
        ciphertext_sha256: hex::encode(Sha256::digest(b"ciphertext")),
    }
}

pub fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty()
        && haystack
            .windows(needle.len())
            .any(|window| window == needle)
}

pub fn pattern(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i * 31 % 251) as u8).collect()
}
