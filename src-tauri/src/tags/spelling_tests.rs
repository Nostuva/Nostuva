use crate::testing::{add_tag, insert_memory};
use sqlx::SqlitePool;
use std::collections::BTreeMap;

async fn tags_by_memory(pool: &SqlitePool) -> BTreeMap<String, Vec<String>> {
    let rows: Vec<(String, String)> =
        sqlx::query_as("SELECT memory_id, tag_name FROM memory_tags ORDER BY memory_id, tag_name")
            .fetch_all(pool)
            .await
            .unwrap();
    let mut by_memory: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (memory, tag) in rows {
        by_memory.entry(memory).or_default().push(tag);
    }
    by_memory
}

fn strings(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| value.to_string()).collect()
}

#[tokio::test]
async fn the_schema_rejects_a_second_spelling_on_one_memory() {
    let dir = tempfile::tempdir().unwrap();
    let pool = crate::testing::migrated_pool(&dir.path().join("memories.db")).await;
    insert_memory(&pool, "m", Some("m"), None).await;
    add_tag(&pool, "m", "Future").await;

    let duplicate = sqlx::query(
        "INSERT INTO memory_tags (memory_id, tag_name, tag_key) VALUES ('m', 'future', 'future')",
    )
    .execute(&pool)
    .await;

    assert!(duplicate.is_err());
    let ignored = sqlx::query(
        "INSERT OR IGNORE INTO memory_tags (memory_id, tag_name, tag_key) VALUES ('m', 'FUTURE', 'future')",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(ignored.rows_affected(), 0);
    let tags: Vec<String> = sqlx::query_scalar("SELECT tag_name FROM memory_tags")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(tags, strings(&["Future"]));
}

#[tokio::test]
async fn the_schema_gives_a_later_variant_the_existing_spelling() {
    let dir = tempfile::tempdir().unwrap();
    let pool = crate::testing::migrated_pool(&dir.path().join("memories.db")).await;
    insert_memory(&pool, "a", Some("a"), None).await;
    insert_memory(&pool, "b", Some("b"), None).await;
    insert_memory(&pool, "c", Some("c"), None).await;
    add_tag(&pool, "a", "future").await;

    add_tag(&pool, "b", "Future").await;
    add_tag(&pool, "c", "Todo").await;

    let tags = tags_by_memory(&pool).await;
    assert_eq!(tags["a"], strings(&["future"]));
    assert_eq!(tags["b"], strings(&["future"]));
    assert_eq!(tags["c"], strings(&["todo"]));
}

#[tokio::test]
async fn a_new_tag_keeps_the_case_it_was_typed_in() {
    let dir = tempfile::tempdir().unwrap();
    let pool = crate::testing::migrated_pool(&dir.path().join("memories.db")).await;
    insert_memory(&pool, "a", Some("a"), None).await;

    add_tag(&pool, "a", "Brand New").await;

    assert_eq!(tags_by_memory(&pool).await["a"], strings(&["Brand New"]));
}
