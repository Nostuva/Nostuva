use crate::sync::versions::{DeviceId, VersionVector};
use crate::vault::{ObjectRef, SealedHeaderV1, HEADER_FORMAT};
use crate::vault_session::{Lineage, ProjectedMemory, SessionError, SessionResult};

pub enum Content {
    Live {
        content_hash: String,
        object_refs: Vec<ObjectRef>,
    },
    Tombstone,
}

pub fn successor_header(
    device: &DeviceId,
    memory_id: &str,
    lineage: Option<&Lineage>,
    content: Content,
    memory_updated_at: i64,
    now: i64,
) -> SessionResult<SealedHeaderV1> {
    let (parents, merged) = match lineage {
        Some(lineage) => {
            let mut parents: Vec<String> = lineage
                .versions
                .iter()
                .map(|(version_id, _)| version_id.clone())
                .collect();
            parents.sort();
            let merged = lineage
                .versions
                .iter()
                .fold(VersionVector::default(), |all, (_, vector)| {
                    all.merged(vector)
                });
            (parents, merged)
        }
        None => (Vec::new(), VersionVector::default()),
    };
    let (vector, _) = merged.advanced(device);
    let (tombstone, content_hash, object_refs) = match content {
        Content::Live {
            content_hash,
            object_refs,
        } => (false, Some(content_hash), object_refs),
        Content::Tombstone => (true, None, Vec::new()),
    };
    let mut version_id = [0u8; 16];
    rand::fill(&mut version_id);
    Ok(SealedHeaderV1 {
        format: HEADER_FORMAT,
        memory_id: memory_id.to_string(),
        version_id: hex::encode(version_id),
        origin_device: device.as_str().to_string(),
        parents,
        vector,
        version_created_at: now,
        memory_updated_at,
        tombstone,
        content_hash,
        object_refs,
    })
}

pub fn require_lineage(memory: Option<&ProjectedMemory>) -> SessionResult<&Lineage> {
    memory
        .map(|memory| &memory.lineage)
        .ok_or(SessionError::NotFound("memory"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::versions::floor;

    #[test]
    fn a_sealed_version_after_a_restore_counts_above_the_floor() {
        let device = DeviceId::parse("sealed-restored").unwrap();
        floor::raise(device.as_str(), 7);
        let header =
            successor_header(&device, "m1", None, Content::Tombstone, 0, 0).unwrap();
        assert_eq!(header.vector.counter(device.as_str()), 8);
    }
}
