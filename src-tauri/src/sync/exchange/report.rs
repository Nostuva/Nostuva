use super::context::PullProgress;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rejection {
    pub what: String,
    pub reason: String,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct PullReport {
    pub inserted: u32,
    pub fast_forwarded: u32,
    pub already_known: u32,
    pub behind: u32,
    pub kept_sealed: u32,
    pub converged: u32,
    pub conflicts: u32,
    pub deleted_memories: Vec<String>,
    pub files_stored: u32,
    pub descriptors_stored: u32,
    pub blobs_stored: u32,
    pub objects_stored: u32,
    pub acked: u32,
    pub requested_versions: u32,
    pub ancestry_pages: u32,
    pub ancestry_headers: u32,
    pub ancestry_payloads: u32,
    pub requested_files: u32,
    pub requested_blobs: u32,
    pub requested_objects: u32,
    pub resumed_bytes: u64,
    pub disk_full: bool,
    pub stream_interrupted: bool,
    pub rejected: Vec<Rejection>,
    pub descriptor_mismatches: Vec<String>,
    pub plain_held_back: bool,
}

impl PullReport {
    pub fn is_complete(&self) -> bool {
        self.rejected.is_empty() && self.descriptor_mismatches.is_empty()
    }

    pub fn progress(&self) -> PullProgress {
        let total = self.requested_versions + self.requested_blobs + self.requested_objects;
        let settled = self.inserted
            + self.fast_forwarded
            + self.already_known
            + self.behind
            + self.converged
            + self.conflicts
            + self.blobs_stored
            + self.objects_stored
            + self.rejected.len() as u32;
        PullProgress {
            done: settled.min(total),
            total,
        }
    }

    pub fn changed_local_data(&self) -> bool {
        self.inserted
            + self.fast_forwarded
            + self.converged
            + self.conflicts
            + self.files_stored
            + self.descriptors_stored
            + self.blobs_stored
            + self.objects_stored
            > 0
    }

    pub fn reject(&mut self, what: impl Into<String>, reason: impl ToString) {
        self.rejected.push(Rejection {
            what: what.into(),
            reason: reason.to_string(),
        });
    }
}
