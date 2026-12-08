pub(crate) mod automatic;
mod conflicts;
mod error;
pub mod floor;
pub(crate) mod history;
mod local;
mod model;
mod payload;
mod peers;
mod prune;
mod receive;
mod remap;
mod resolve;
mod spelling;
mod store;
#[cfg(test)]
mod tests;
mod vector;

pub use conflicts::{conflict, ensure_current, open_conflicts, Conflict, ConflictReason};
pub use error::VersionError;
pub use local::{
    commit_dirty, commit_resource, settle_tombstones, settle_tombstones_on, CommitReport, Committed,
};
pub use model::{is_version_id, new_version_id, VersionBundle, VersionHeader, MAX_PARENTS};
pub use payload::{content_hash, snapshot, Snapshot};
pub use peers::{peer_heads, record_peer_acknowledged, record_peer_holds, versions_to_send};
pub use prune::prune_payloads;
pub use receive::{accept_remote, Received};
pub use remap::remap_memory_ids;
pub use resolve::record_resolution;
pub use store::{load_bundle, load_header, load_payload, local_head};
pub use vector::{Causality, DeviceId, VersionVector, MAX_VECTOR_ENTRIES};

pub(crate) use payload::validate_bundle;
