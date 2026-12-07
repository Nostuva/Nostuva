use serde::{Deserialize, Serialize};

use crate::sync::versions::VersionHeader;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Choice {
    #[serde(rename = "keep_mine")]
    Mine,
    #[serde(rename = "keep_theirs")]
    Theirs,
    #[serde(rename = "keep_both")]
    Both,
}

#[derive(Clone, Copy, Debug)]
pub struct Pick<'a> {
    pub conflict_id: &'a str,
    pub expected_local: &'a str,
    pub expected_remote: &'a str,
    pub choice: Choice,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConflictKind {
    BothChanged,
    LocalDeleted,
    RemoteDeleted,
    BothDeleted,
}

impl ConflictKind {
    pub fn between(local_deleted: bool, remote_deleted: bool) -> Self {
        match (local_deleted, remote_deleted) {
            (false, false) => Self::BothChanged,
            (true, false) => Self::LocalDeleted,
            (false, true) => Self::RemoteDeleted,
            (true, true) => Self::BothDeleted,
        }
    }

    pub fn of(local: &VersionHeader, remote: &VersionHeader) -> Self {
        Self::between(local.tombstone, remote.tombstone)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchMeta {
    pub version_id: String,
    pub device: String,
    pub deleted: bool,
    pub changed_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictEntry {
    pub conflict_id: String,
    pub protected: bool,
    pub locked: bool,
    pub label: String,
    pub space_id: Option<String>,
    pub memory_id: Option<String>,
    pub resource_kind: Option<String>,
    pub kind: Option<ConflictKind>,
    pub mine: Option<BranchMeta>,
    pub theirs: Option<BranchMeta>,
    pub detected_at: Option<i64>,
}

pub const PROTECTED_LABEL: &str = "Protected space";
pub const PLAIN_LABEL: &str = "Memory";

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContentSummary {
    pub kind: String,
    pub title: Option<String>,
    pub excerpt: Option<String>,
    pub tasks_total: usize,
    pub tasks_done: usize,
    pub counter_total: Option<i64>,
    pub attachments: usize,
    pub tags: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchPreview {
    pub meta: BranchMeta,
    pub summary: Option<ContentSummary>,
    pub missing_files: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictPreview {
    pub entry: ConflictEntry,
    pub mine: BranchPreview,
    pub theirs: BranchPreview,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Resolution {
    pub conflict_id: String,
    pub memory_id: String,
    pub resolution_version_id: String,
    pub copy_memory_id: Option<String>,
    pub deleted_memory: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Refresh {
    pub conflict_id: String,
    pub current: Vec<ConflictEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum Outcome {
    Resolved { resolution: Resolution },
    Stale { refresh: Refresh },
}

impl Outcome {
    pub fn resolution(&self) -> Option<&Resolution> {
        match self {
            Self::Resolved { resolution } => Some(resolution),
            Self::Stale { .. } => None,
        }
    }

    pub fn refresh(&self) -> Option<&Refresh> {
        match self {
            Self::Stale { refresh } => Some(refresh),
            Self::Resolved { .. } => None,
        }
    }
}
