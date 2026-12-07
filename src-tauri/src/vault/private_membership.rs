use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::aggregate::{MemoryAggregateV1, SpaceRemovalRecord};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrivateMembership {
    pub removed: BTreeSet<String>,
    pub restored: BTreeSet<String>,
    pub manual: BTreeSet<String>,
    pub meaning: BTreeSet<String>,
    pub kept: BTreeMap<String, BTreeSet<String>>,
    pub plain_removals: BTreeMap<String, BTreeMap<String, i64>>,
}

impl PrivateMembership {
    pub fn merge(&mut self, other: &Self) {
        self.removed.extend(other.removed.iter().cloned());
        self.restored.extend(other.restored.iter().cloned());
        self.manual.extend(other.manual.iter().cloned());
        self.meaning.extend(other.meaning.iter().cloned());
        for (id, hashes) in &other.kept {
            self.kept
                .entry(id.clone())
                .or_default()
                .extend(hashes.iter().cloned());
        }
        for (id, removals) in &other.plain_removals {
            let held = self.plain_removals.entry(id.clone()).or_default();
            for (space, removed_at) in removals {
                let value = held.entry(space.clone()).or_insert(*removed_at);
                *value = (*value).max(*removed_at);
            }
        }
    }

    pub fn covers(&self, other: &Self) -> bool {
        let mut merged = self.clone();
        merged.merge(other);
        merged == *self
    }

    pub fn blocks(&self, id: &str) -> bool {
        self.removed.contains(id) && !self.restored.contains(id)
    }

    pub fn remember_plain_removals(&mut self, aggregate: &MemoryAggregateV1) {
        if aggregate.space_removals.is_empty() {
            return;
        }
        let removals = self
            .plain_removals
            .entry(aggregate.memory.id.clone())
            .or_default();
        for row in &aggregate.space_removals {
            let at = removals
                .entry(row.space_id.clone())
                .or_insert(row.removed_at);
            *at = (*at).max(row.removed_at);
        }
    }

    pub fn removals_for(&self, id: &str) -> Vec<SpaceRemovalRecord> {
        self.plain_removals
            .get(id)
            .into_iter()
            .flatten()
            .map(|(space_id, removed_at)| SpaceRemovalRecord {
                space_id: space_id.clone(),
                removed_at: *removed_at,
            })
            .collect()
    }
}
