use super::memory_search::{search_memories, SemanticQuery};
use crate::media::embeddings::EMBEDDING_MODEL_KEY;
use crate::search::date_reader::LocalDates;
use crate::search::grammar::parse_search_text_with;
use crate::testing::{insert_memory, migrated_pool};
use crate::vectors::{Modality, VectorIndex};
use serde::Deserialize;
use sqlx::SqlitePool;
use std::collections::{HashMap, HashSet};

#[derive(Deserialize)]
struct Document {
    id: String,
    title: Option<String>,
    body: Option<String>,
    modality: String,
    embedding: Vec<f32>,
}

#[derive(Deserialize)]
struct RecordedEmbeddings {
    documents: Vec<Document>,
    queries: HashMap<String, Vec<f32>>,
    title_only: Document,
}

struct Fixture {
    _directory: tempfile::TempDir,
    pool: SqlitePool,
    index: VectorIndex,
    recorded: RecordedEmbeddings,
}

impl Fixture {
    async fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let pool = migrated_pool(&directory.path().join("memories.db")).await;
        let index = VectorIndex::new();
        let recorded: RecordedEmbeddings =
            serde_json::from_str(include_str!("semantic_fixture.json")).unwrap();
        for document in &recorded.documents {
            insert_memory(
                &pool,
                &document.id,
                document.title.as_deref(),
                document.body.as_deref(),
            )
            .await;
            let modality = if document.modality == "image" {
                Modality::Image
            } else {
                Modality::Text
            };
            index
                .upsert(
                    EMBEDDING_MODEL_KEY,
                    modality,
                    &document.id,
                    &document.embedding,
                )
                .unwrap();
        }
        Self {
            _directory: directory,
            pool,
            index,
            recorded,
        }
    }

    async fn find(&self, query: &str) -> HashSet<String> {
        let blocks = parse_search_text_with(query, &LocalDates)
            .blocks
            .into_iter()
            .map(|parsed| parsed.block)
            .collect::<Vec<_>>();
        search_memories(
            &self.pool,
            &self.index,
            &blocks,
            Some(SemanticQuery {
                model_key: EMBEDDING_MODEL_KEY,
                embedding: &self.recorded.queries[query],
            }),
            None,
            None,
        )
        .await
        .unwrap()
        .memories
        .into_iter()
        .map(|memory| memory.id)
        .collect()
    }
}

const BLUE_IMAGE: &str = "0891d7cd7c97444d9350f579bb78ca60";
const DUNE_PHOTO: &str = "1ecdfdd6a2c090069f08c9ecc6401c00";
const KITTEN_NOTE: &str = "84907b1af5cfb63ccefc7dc9b0d24625";
const TRUCK_NOTE: &str = "ac770337ba683829c786d2a9124330dd";
const HARBOR_NOTES: [&str; 3] = [
    "9646061da851a4f1653d2af5bc65fcc8",
    "f837729ca167bdb4e09035ec8adaa436",
    "fbe2fa20c4193d3f9964092314d5c50d",
];

#[tokio::test]
async fn held_out_words_do_not_admit_title_only_hubs_or_unrelated_notes() {
    let fixture = Fixture::new().await;
    for (query, allowed) in [
        ("blue", vec![BLUE_IMAGE]),
        ("engine", vec![TRUCK_NOTE]),
        ("pet", vec![KITTEN_NOTE]),
        ("sky", vec![BLUE_IMAGE, DUNE_PHOTO]),
        ("desert", vec![]),
    ] {
        let expected = allowed.into_iter().map(str::to_string).collect();
        assert_eq!(fixture.find(query).await, expected, "{query}");
    }
}

#[tokio::test]
async fn semantic_only_synonyms_keep_related_notes_and_photos() {
    let fixture = Fixture::new().await;
    for (query, expected) in [
        ("cat", vec![KITTEN_NOTE]),
        ("cat napping", vec![KITTEN_NOTE]),
        ("kitten", vec![KITTEN_NOTE]),
        ("vehicle", vec![TRUCK_NOTE]),
        ("lorry", vec![TRUCK_NOTE]),
        ("port", HARBOR_NOTES.to_vec()),
        ("boat", HARBOR_NOTES.to_vec()),
        ("shore", HARBOR_NOTES.to_vec()),
        ("beach", vec![DUNE_PHOTO]),
    ] {
        let found = fixture.find(query).await;
        for id in expected {
            assert!(found.contains(id), "{query} must find {id}: {found:?}");
        }
        assert!(fixture
            .recorded
            .documents
            .iter()
            .filter(|document| document.body.is_none() && document.modality == "text")
            .all(|document| !found.contains(&document.id)));
    }
}

#[tokio::test]
async fn harbor_rejects_empty_hubs_without_banning_meaningful_title_only_notes() {
    let fixture = Fixture::new().await;
    let title_only = &fixture.recorded.title_only;
    insert_memory(
        &fixture.pool,
        &title_only.id,
        title_only.title.as_deref(),
        None,
    )
    .await;
    fixture
        .index
        .upsert(
            EMBEDDING_MODEL_KEY,
            Modality::Text,
            &title_only.id,
            &title_only.embedding,
        )
        .unwrap();
    for query in ["harbor", "port", "boat"] {
        assert_eq!(
            fixture.find(query).await,
            HARBOR_NOTES
                .into_iter()
                .map(str::to_string)
                .chain([title_only.id.clone()])
                .collect(),
            "{query}"
        );
    }
}
