pub mod blocks;
pub mod date_reader;
pub mod dates;
pub mod db;
pub mod grammar;
pub mod memory_search;
pub mod query_embeddings;
pub mod semantic_readiness;

#[cfg(test)]
mod scale_bench;
#[cfg(test)]
mod semantic_tests;

pub use db::{search_by_color, TextTerm};
