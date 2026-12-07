use std::sync::Arc;

use sha2::{Digest, Sha256};

use super::commit::Prepared;
use super::context::WriteContext;
use super::files::{seal_portable, PortableFile};
use super::header::{successor_header, Content};
use super::now_ms;
use crate::aggregate::{MemoryAggregateV1, Package};
use crate::commands::spaces::protect::StagedObject;
use crate::vault::{open_memory, seal_memory, ObjectRef, SealedMemory, UnlockedSpace};
use crate::vault_session::{
    project_single_head, Lineage, MediaTable, ProjectedMemory, SessionError, SessionResult,
};

pub struct Draft {
    pub aggregate: MemoryAggregateV1,
    pub new_files: Vec<PortableFile>,
    pub kept_refs: Vec<ObjectRef>,
}

pub struct SealedVersion {
    pub prepared: Prepared,
    pub projected: ProjectedMemory,
    pub media: MediaTable,
}

pub async fn seal_version(
    ctx: &WriteContext<'_>,
    space: &Arc<UnlockedSpace>,
    draft: Draft,
    lineage: Option<&Lineage>,
) -> SessionResult<SealedVersion> {
    let Draft {
        mut aggregate,
        new_files,
        kept_refs,
    } = draft;
    let mut references = kept_refs;
    let mut objects: Vec<StagedObject> = Vec::new();
    for file in new_files {
        let content_hash = file.record.content_hash.clone();
        let (record, file_references, staged) =
            seal_portable(ctx.attachments(), space, file).await?;
        if let Some(slot) = aggregate
            .files
            .iter_mut()
            .find(|candidate| candidate.content_hash == content_hash)
        {
            *slot = record;
        }
        references.extend(file_references);
        objects.extend(staged);
    }
    seal_aggregate(ctx, space, aggregate, references, objects, lineage)
}

pub fn seal_aggregate(
    ctx: &WriteContext<'_>,
    space: &Arc<UnlockedSpace>,
    aggregate: MemoryAggregateV1,
    references: Vec<ObjectRef>,
    objects: Vec<StagedObject>,
    lineage: Option<&Lineage>,
) -> SessionResult<SealedVersion> {
    let content_hash = hex::encode(Sha256::digest(aggregate.encode()?));
    let memory_updated_at = aggregate.memory.updated_at;
    let header = successor_header(
        ctx.device,
        &aggregate.memory.id,
        lineage,
        Content::Live {
            content_hash,
            object_refs: references,
        },
        memory_updated_at,
        now_ms(),
    )?;
    let blob = seal_memory(
        space,
        &SealedMemory {
            header,
            aggregate: Some(aggregate),
        },
    )?;
    let reopened = open_memory(space, &blob.bytes)?;
    let (projected, media) = project_single_head(reopened);
    Ok(SealedVersion {
        prepared: Prepared {
            blobs: vec![blob.bytes],
            objects,
            private_spaces: Default::default(),
        },
        projected,
        media,
    })
}

pub fn seal_tombstone(
    ctx: &WriteContext<'_>,
    space: &UnlockedSpace,
    memory_id: &str,
    lineage: &Lineage,
) -> SessionResult<Vec<u8>> {
    let now = now_ms();
    let header = successor_header(
        ctx.device,
        memory_id,
        Some(lineage),
        Content::Tombstone,
        now,
        now,
    )?;
    let blob = seal_memory(
        space,
        &SealedMemory {
            header,
            aggregate: None,
        },
    )?;
    Ok(blob.bytes)
}

pub fn invalid(message: impl Into<String>) -> SessionError {
    SessionError::Invalid(message.into())
}
