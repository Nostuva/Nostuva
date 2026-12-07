use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::index::{Hit, IgnoredBlock, SearchIndex, VaultQuery};
use crate::aggregate::{MemoryAggregateV1, TagDescriptorV1};
use crate::sync::versions::VersionVector;
use crate::vault::{ObjectId, ObjectRef, ObjectRole};

#[derive(Debug, Clone)]
pub struct ProjectedSpace {
    pub id: String,
    pub automatic: bool,
    pub slug: String,
    pub name: Option<String>,
    pub icon: Option<String>,
    pub image_media_id: Option<String>,
    pub backdrop: Option<String>,
    pub locked_tags: Vec<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone)]
pub struct MediaEntry {
    pub mime_type: String,
    pub plaintext_len: u64,
    pub object_id: ObjectId,
    pub role: ObjectRole,
}

pub type MediaTable = HashMap<String, MediaEntry>;

#[derive(Debug, Clone)]
pub struct Lineage {
    pub versions: Vec<(String, VersionVector)>,
    pub object_refs: Vec<ObjectRef>,
}

pub struct VaultSearch<'a> {
    pub hits: Vec<(&'a ProjectedMemory, f32)>,
    pub ignored: Vec<IgnoredBlock>,
}

#[derive(Debug, Clone)]
pub struct ProjectedMemory {
    pub aggregate: MemoryAggregateV1,
    pub media_ids: BTreeMap<String, String>,
    pub thumbnail_ids: BTreeMap<String, String>,
    pub conflicted: bool,
    pub lineage: Lineage,
}

pub struct ProjectionInput {
    pub seen_blobs: BTreeSet<String>,
    pub seen_conflicts: BTreeSet<String>,
    pub space: ProjectedSpace,
    pub tags: Vec<TagDescriptorV1>,
    pub memories: Vec<ProjectedMemory>,
    pub unreadable_blobs: usize,
}

pub struct Projection {
    pub(crate) seen_blobs: BTreeSet<String>,
    pub(crate) seen_conflicts: BTreeSet<String>,
    pub space: ProjectedSpace,
    pub tags: Vec<TagDescriptorV1>,
    pub unreadable_blobs: usize,
    memories: BTreeMap<String, ProjectedMemory>,
    trashed: BTreeMap<String, ProjectedMemory>,
    trashed_order: Vec<String>,
    order: Vec<String>,
    rank: HashMap<String, usize>,
    index: SearchIndex,
}

impl Projection {
    pub fn build(input: ProjectionInput) -> Self {
        let (mut trashed, mut memories): (Vec<ProjectedMemory>, Vec<ProjectedMemory>) = input
            .memories
            .into_iter()
            .partition(|memory| memory.aggregate.memory.deleted_at.is_some());
        trashed.sort_by(|a, b| {
            let (a, b) = (&a.aggregate.memory, &b.aggregate.memory);
            (b.deleted_at, &b.id).cmp(&(a.deleted_at, &a.id))
        });
        let trashed_order: Vec<String> = trashed
            .iter()
            .map(|memory| memory.aggregate.memory.id.clone())
            .collect();
        memories.sort_by(|a, b| {
            let (a, b) = (&a.aggregate.memory, &b.aggregate.memory);
            (b.created_at, &b.id).cmp(&(a.created_at, &a.id))
        });
        let index = SearchIndex::build(memories.iter().map(|memory| &memory.aggregate));
        let order: Vec<String> = memories
            .iter()
            .map(|memory| memory.aggregate.memory.id.clone())
            .collect();
        let rank = order
            .iter()
            .enumerate()
            .map(|(position, id)| (id.clone(), position))
            .collect();
        Self {
            seen_blobs: input.seen_blobs,
            seen_conflicts: input.seen_conflicts,
            space: input.space,
            tags: input.tags,
            unreadable_blobs: input.unreadable_blobs,
            memories: memories
                .into_iter()
                .map(|memory| (memory.aggregate.memory.id.clone(), memory))
                .collect(),
            trashed: trashed
                .into_iter()
                .map(|memory| (memory.aggregate.memory.id.clone(), memory))
                .collect(),
            trashed_order,
            order,
            rank,
            index,
        }
    }

    pub fn changed(&self, upserts: Vec<ProjectedMemory>, removed: &[String]) -> Self {
        let mut memories = self.memories.clone();
        memories.extend(self.trashed.clone());
        for id in removed {
            memories.remove(id);
        }
        for memory in upserts {
            memories.insert(memory.aggregate.memory.id.clone(), memory);
        }
        Self::build(ProjectionInput {
            seen_blobs: self.seen_blobs.clone(),
            seen_conflicts: self.seen_conflicts.clone(),
            space: self.space.clone(),
            tags: self.tags.clone(),
            memories: memories.into_values().collect(),
            unreadable_blobs: self.unreadable_blobs,
        })
    }

    pub fn list(&self) -> impl Iterator<Item = &ProjectedMemory> {
        self.order.iter().filter_map(|id| self.memories.get(id))
    }

    pub fn get(&self, memory_id: &str) -> Option<&ProjectedMemory> {
        self.memories.get(memory_id)
    }

    pub fn len(&self) -> usize {
        self.memories.len()
    }

    pub fn trashed(&self) -> impl Iterator<Item = &ProjectedMemory> {
        self.trashed_order
            .iter()
            .filter_map(|id| self.trashed.get(id))
    }

    pub fn including_trashed(&self) -> impl Iterator<Item = &ProjectedMemory> {
        self.list().chain(self.trashed())
    }

    pub fn find_including_trashed(&self, memory_id: &str) -> Option<&ProjectedMemory> {
        self.memories
            .get(memory_id)
            .or_else(|| self.trashed.get(memory_id))
    }

    pub fn get_trashed(&self, memory_id: &str) -> Option<&ProjectedMemory> {
        self.trashed.get(memory_id)
    }

    pub fn trashed_len(&self) -> usize {
        self.trashed.len()
    }

    #[cfg(test)]
    pub fn search(&self, text: &str) -> Vec<(&ProjectedMemory, f32)> {
        self.search_text(text).hits
    }

    pub fn search_text(&self, text: &str) -> VaultSearch<'_> {
        let query = VaultQuery::parse(text);
        let mut hits = self.index.search(&query);
        hits.sort_by(|a: &Hit, b: &Hit| {
            b.score
                .total_cmp(&a.score)
                .then_with(|| self.rank_of(&a.memory_id).cmp(&self.rank_of(&b.memory_id)))
        });
        VaultSearch {
            hits: hits
                .into_iter()
                .filter_map(|hit| Some((self.memories.get(&hit.memory_id)?, hit.score)))
                .collect(),
            ignored: query.ignored,
        }
    }

    fn rank_of(&self, memory_id: &str) -> usize {
        self.rank.get(memory_id).copied().unwrap_or(usize::MAX)
    }
}
