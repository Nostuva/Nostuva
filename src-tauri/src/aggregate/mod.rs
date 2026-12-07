mod apply;
mod codec;
mod columns;
mod error;
mod model;
mod package;
mod read;
#[cfg(test)]
mod tests;

pub use apply::{
    apply_memory_aggregate, apply_outgoing_links, apply_space_descriptor, apply_tag_descriptor,
    ApplyReport,
};
pub use codec::{Package, MAX_ENCODED_BYTES, PACKAGE_FORMAT};
pub use columns::{
    column_names, unclassified_columns, Carrier, ColumnClass, ColumnRule, TableRule,
    UnclassifiedColumn, SCHEMA_RULES,
};
pub use error::AggregateError;
pub use model::*;
pub use package::{is_content_hash, EMBEDDING_SIGNAL_TYPE, MAX_ITEMS_PER_LIST};
pub use read::{
    read_file_by_attachment_id, read_memory_aggregate, read_space_descriptor, read_tag_descriptor,
};
