use super::fixture::{Shared, PLAIN_MEMORY, SHARED_MEMORY};
use crate::commands::search::exclude_content_locked;
use crate::search::blocks::{Block, HasName, TypeName};
use crate::search::memory_search::{search_memories, SemanticQuery};
use crate::structs::SearchResultItem;
use crate::testing::{insert_embedding, insert_signal};
use crate::vectors::{Modality, VectorIndex};

const MODEL: &str = "test:model";

#[tokio::test]
async fn protecting_a_twin_preserves_the_plain_memory_signals_and_search() {
    let (_dir, world, _seeded, _file, plain_attachment) = Shared::before_protecting().await;
    insert_signal(
        &world.pool,
        SHARED_MEMORY,
        "ocr",
        "test",
        serde_json::json!({ "text": "zebracrossing secret ledger" }),
    )
    .await;
    insert_embedding(&world.pool, SHARED_MEMORY, MODEL, &[1.0, 0.0, 0.0, 0.0]).await;
    world
        .execute("INSERT INTO enrichment_jobs (id, memory_id, job_type, priority) VALUES ('job1', 'unprotected-1', 'color', 1)")
        .await;
    insert_signal(
        &world.pool,
        PLAIN_MEMORY,
        "ocr",
        "test",
        serde_json::json!({ "text": "zebracrossing plain note" }),
    )
    .await;
    assert_eq!(
        world
            .count("SELECT COUNT(*) FROM memories_fts WHERE memories_fts MATCH 'zebracrossing'")
            .await,
        2
    );
    let _ = plain_attachment;

    crate::commands::spaces::protect::protect_space(
        &world.pool,
        &world.dirs,
        world.protect_request(crate::commands::spaces::protect::tests::fixture::PLAIN_SPACE_ID),
    )
    .await
    .unwrap();

    assert_eq!(
        world
            .count("SELECT COUNT(*) FROM memory_signals WHERE memory_id = 'unprotected-1'")
            .await,
        2
    );
    assert_eq!(
        world
            .count("SELECT COUNT(*) FROM enrichment_jobs WHERE memory_id = 'unprotected-1'")
            .await,
        1
    );
    assert_eq!(
        world
            .count("SELECT COUNT(*) FROM memories_fts WHERE memories_fts MATCH 'zebracrossing'")
            .await,
        2,
        "both plain memories remain searchable"
    );
}

#[tokio::test]
async fn semantic_and_similar_results_leave_out_a_memory_that_shows_a_held_attachment() {
    let shared = Shared::legacy_held().await;
    let pool = &shared.world.pool;
    let index = VectorIndex::new();
    index
        .upsert(MODEL, Modality::Image, SHARED_MEMORY, &[1.0, 0.0, 0.0, 0.0])
        .unwrap();
    index
        .upsert(MODEL, Modality::Image, PLAIN_MEMORY, &[0.99, 0.1, 0.0, 0.0])
        .unwrap();
    let query = [1.0, 0.0, 0.0, 0.0];

    let hits = search_memories(
        pool,
        &index,
        &[Block::word("anything")],
        Some(SemanticQuery {
            model_key: MODEL,
            embedding: &query,
        }),
        None,
        None,
    )
    .await
    .unwrap()
    .memories;
    let ids: Vec<&str> = hits.iter().map(|hit| hit.id.as_str()).collect();
    assert_eq!(ids, [PLAIN_MEMORY]);

    let results = vec![item(SHARED_MEMORY), item(PLAIN_MEMORY)];
    let kept = exclude_content_locked(pool, results).await.unwrap();
    assert_eq!(
        kept.iter()
            .map(|hit| hit.memory_id.as_str())
            .collect::<Vec<_>>(),
        [PLAIN_MEMORY]
    );
}

async fn held_world_hits(blocks: &[Block]) -> Vec<String> {
    let shared = Shared::legacy_held().await;
    let pool = &shared.world.pool;
    sqlx::query("UPDATE memories SET title = 'harbor' WHERE id IN (?, ?)")
        .bind(SHARED_MEMORY)
        .bind(PLAIN_MEMORY)
        .execute(pool)
        .await
        .unwrap();
    let index = VectorIndex::new();
    search_memories(pool, &index, blocks, None, None, None)
        .await
        .unwrap()
        .memories
        .into_iter()
        .map(|hit| hit.id)
        .collect()
}

#[tokio::test]
async fn a_memory_that_shows_a_held_attachment_stays_out_of_text_results() {
    assert_eq!(
        held_world_hits(&[Block::word("harbor")]).await,
        [PLAIN_MEMORY]
    );
}

#[tokio::test]
async fn a_memory_that_shows_a_held_attachment_stays_out_of_filter_only_results() {
    let filters = [
        vec![Block::tag("anything").negate()],
        vec![Block::type_filter(TypeName::Image)],
        vec![Block::has(HasName::Tasks).negate()],
        Vec::new(),
    ];
    for blocks in filters {
        let ids = held_world_hits(&blocks).await;
        assert!(!ids.contains(&SHARED_MEMORY.to_string()), "{blocks:?}");
        assert!(ids.contains(&PLAIN_MEMORY.to_string()), "{blocks:?}");
    }
}

#[tokio::test]
async fn block_status_does_not_count_a_held_memory() {
    let shared = Shared::legacy_held().await;
    let pool = &shared.world.pool;
    sqlx::query(
        "INSERT INTO memory_tags (memory_id, tag_name, tag_key) VALUES (?, 'Secret', 'secret')",
    )
    .bind(SHARED_MEMORY)
    .execute(pool)
    .await
    .unwrap();
    let outcome = search_memories(
        pool,
        &VectorIndex::new(),
        &[Block::tag("secret")],
        None,
        None,
        None,
    )
    .await
    .unwrap();
    assert!(outcome.memories.is_empty());
    assert!(!outcome.blocks[0].matches);
    let mut negated = Block::tag("secret");
    negated.negated = true;
    let outcome = search_memories(pool, &VectorIndex::new(), &[negated], None, None, None)
        .await
        .unwrap();
    assert!(!outcome.blocks[0].matches);
}

fn item(memory_id: &str) -> SearchResultItem {
    SearchResultItem {
        memory_id: memory_id.to_string(),
        score: 1.0,
        match_sources: Vec::new(),
    }
}
