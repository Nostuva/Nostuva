mod error;
mod labels;
mod model;
mod plain;
mod summary;

pub use error::{ResolutionError, ResolutionResult};
pub use labels::{device_label, THIS_DEVICE, UNKNOWN_DEVICE};
pub use model::*;
pub use plain::{list_plain, open_conflict_entries_for, preview_plain, resolve_plain};
pub use summary::summarize;

#[cfg(test)]
mod tests;
