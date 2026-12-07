use super::pool::{add_tag, pool_entries, remove_tag, TagPlacement, TagPoolEntry};
use crate::enrichment::persist::{
    clear_auto_tags_by_source_prefix, store_auto_tags, AutoTagRecord,
};
use crate::testing::{add_tag as insert_user_tag, insert_memory, migrated_pool, soft_delete};
use sqlx::SqlitePool;

async fn pool_with(memories: &[&str]) -> (tempfile::TempDir, SqlitePool) {
    let dir = tempfile::tempdir().unwrap();
    let pool = migrated_pool(&dir.path().join("memories.db")).await;
    for id in memories {
        insert_memory(&pool, id, Some(id), None).await;
    }
    (dir, pool)
}

fn auto(name: &str) -> AutoTagRecord {
    AutoTagRecord {
        tag_name: name.to_string(),
        confidence: Some(0.5),
        source: "vlm_object".to_string(),
    }
}

async fn rows_of(pool: &SqlitePool, memory_id: &str) -> Vec<(String, String, Option<f64>)> {
    sqlx::query_as(
        "SELECT tag_key, added_by, confidence FROM memory_tags WHERE memory_id = $1 ORDER BY tag_key",
    )
    .bind(memory_id)
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn removed_keys(pool: &SqlitePool, memory_id: &str) -> Vec<String> {
    sqlx::query_scalar("SELECT tag_key FROM memory_removed_tags WHERE memory_id = $1")
        .bind(memory_id)
        .fetch_all(pool)
        .await
        .unwrap()
}

fn entry(name: &str, key: &str, added_by: &str, count: i64) -> TagPoolEntry {
    TagPoolEntry {
        name: name.to_string(),
        key: key.to_string(),
        added_by: added_by.to_string(),
        count,
    }
}

#[tokio::test]
async fn the_pool_lists_user_tags_before_automatic_ones_whatever_their_counts() {
    let (_dir, pool) = pool_with(&["a", "b", "c"]).await;
    for memory in ["a", "b", "c"] {
        store_auto_tags(&pool, memory, &[auto("coast")])
            .await
            .unwrap();
    }
    insert_user_tag(&pool, "a", "cabin").await;

    let entries = pool_entries(&pool, "", 10).await.unwrap();

    assert_eq!(
        entries,
        vec![
            entry("cabin", "cabin", "user", 1),
            entry("coast", "coast", "auto", 3)
        ]
    );
}

#[tokio::test]
async fn the_pool_has_one_entry_per_key_and_the_user_spelling_wins() {
    let (_dir, pool) = pool_with(&["a", "b", "c"]).await;
    insert_user_tag(&pool, "a", "Coast").await;
    store_auto_tags(&pool, "b", &[auto("coast")]).await.unwrap();
    store_auto_tags(&pool, "c", &[auto("COAST")]).await.unwrap();

    let entries = pool_entries(&pool, "", 10).await.unwrap();

    assert_eq!(entries, vec![entry("Coast", "coast", "user", 3)]);
}

#[tokio::test]
async fn the_pool_filters_by_key_prefix_skips_trash_and_honours_the_limit() {
    let (_dir, pool) = pool_with(&["a", "b", "gone"]).await;
    insert_user_tag(&pool, "a", "Sailing").await;
    insert_user_tag(&pool, "a", "Sandcastle").await;
    insert_user_tag(&pool, "b", "Sunset").await;
    insert_user_tag(&pool, "gone", "Sailboat").await;
    soft_delete(&pool, "gone").await;

    let sa = pool_entries(&pool, "SA", 10).await.unwrap();
    let names: Vec<&str> = sa.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["Sailing", "Sandcastle"]);
    assert_eq!(pool_entries(&pool, "", 2).await.unwrap().len(), 2);
    assert!(pool_entries(&pool, "zzz", 10).await.unwrap().is_empty());
}

#[tokio::test]
async fn a_removed_automatic_tag_is_not_re_added_by_store_auto_tags() {
    let (_dir, pool) = pool_with(&["m"]).await;
    store_auto_tags(&pool, "m", &[auto("coast"), auto("harbour")])
        .await
        .unwrap();

    remove_tag(&pool, "m", "Coast", TagPlacement::Row).await.unwrap();
    clear_auto_tags_by_source_prefix(&pool, "m", "vlm_")
        .await
        .unwrap();
    store_auto_tags(&pool, "m", &[auto("coast"), auto("harbour"), auto("dusk")])
        .await
        .unwrap();

    let keys: Vec<String> = rows_of(&pool, "m")
        .await
        .into_iter()
        .map(|row| row.0)
        .collect();
    assert_eq!(keys, ["dusk", "harbour"]);
    assert_eq!(removed_keys(&pool, "m").await, ["coast"]);
}

#[tokio::test]
async fn removing_a_user_tag_records_nothing_so_the_model_may_suggest_it_later() {
    let (_dir, pool) = pool_with(&["m"]).await;
    insert_user_tag(&pool, "m", "Coast").await;

    remove_tag(&pool, "m", "coast", TagPlacement::Row).await.unwrap();
    store_auto_tags(&pool, "m", &[auto("coast")]).await.unwrap();

    assert!(removed_keys(&pool, "m").await.is_empty());
    assert_eq!(
        rows_of(&pool, "m").await,
        vec![("coast".to_string(), "auto".to_string(), Some(0.5))]
    );
}

#[tokio::test]
async fn adding_a_removed_tag_by_hand_forgets_the_removal() {
    let (_dir, pool) = pool_with(&["m"]).await;
    store_auto_tags(&pool, "m", &[auto("coast")]).await.unwrap();
    remove_tag(&pool, "m", "coast", TagPlacement::Row).await.unwrap();

    add_tag(&pool, "m", "Coast", TagPlacement::Row).await.unwrap();

    assert!(removed_keys(&pool, "m").await.is_empty());
    assert_eq!(
        rows_of(&pool, "m").await,
        vec![("coast".to_string(), "user".to_string(), None)]
    );
}

#[tokio::test]
async fn adding_an_automatic_tag_by_hand_adopts_it_as_a_user_tag_with_a_spelling_record() {
    let (_dir, pool) = pool_with(&["m"]).await;
    store_auto_tags(&pool, "m", &[auto("coast")]).await.unwrap();

    add_tag(&pool, "m", "Coast", TagPlacement::Row).await.unwrap();

    let (name, source): (String, Option<String>) =
        sqlx::query_as("SELECT tag_name, source FROM memory_tags WHERE memory_id = 'm'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!((name.as_str(), source), ("Coast", None));
    let spelling: String =
        sqlx::query_scalar("SELECT tag_name FROM tag_meta WHERE tag_key = 'coast'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(spelling, "Coast");
}

#[tokio::test]
async fn the_model_never_overwrites_a_user_tag_and_automatic_tags_leave_no_tag_record() {
    let (_dir, pool) = pool_with(&["m"]).await;
    insert_user_tag(&pool, "m", "Coast").await;

    store_auto_tags(&pool, "m", &[auto("coast"), auto("Harbour")])
        .await
        .unwrap();

    assert_eq!(
        rows_of(&pool, "m").await,
        vec![
            ("coast".to_string(), "user".to_string(), None),
            ("harbour".to_string(), "auto".to_string(), Some(0.5)),
        ]
    );
    let records: Vec<String> = sqlx::query_scalar(
        "SELECT tag_key FROM tag_meta WHERE tag_key IN ('coast', 'harbour') ORDER BY tag_key",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(records, ["coast"]);
}

#[tokio::test]
async fn an_automatic_tag_updates_in_place_and_keeps_the_first_spelling() {
    let (_dir, pool) = pool_with(&["m"]).await;
    store_auto_tags(&pool, "m", &[auto("Harbour")])
        .await
        .unwrap();

    let stronger = AutoTagRecord {
        confidence: Some(0.9),
        ..auto("harbour")
    };
    store_auto_tags(&pool, "m", &[stronger]).await.unwrap();

    let (name, confidence): (String, f64) =
        sqlx::query_as("SELECT tag_name, confidence FROM memory_tags WHERE memory_id = 'm'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!((name.as_str(), confidence), ("Harbour", f64::from(0.9_f32)));
}

#[tokio::test]
async fn deleting_the_last_chip_drops_only_a_tag_that_was_not_added_in_the_row() {
    let (_dir, pool) = pool_with(&["m"]).await;
    add_tag(&pool, "m", "Coast", TagPlacement::Chip).await.unwrap();
    add_tag(&pool, "m", "Lisbon", TagPlacement::Chip).await.unwrap();
    add_tag(&pool, "m", "lisbon", TagPlacement::Row).await.unwrap();
    add_tag(&pool, "m", "visa", TagPlacement::Row).await.unwrap();
    add_tag(&pool, "m", "visa", TagPlacement::Chip).await.unwrap();

    let coast_was_explicit = remove_tag(&pool, "m", "coast", TagPlacement::Chip).await.unwrap();
    let lisbon_was_explicit = remove_tag(&pool, "m", "Lisbon", TagPlacement::Chip).await.unwrap();
    remove_tag(&pool, "m", "visa", TagPlacement::Chip).await.unwrap();

    assert!(!coast_was_explicit);
    assert!(lisbon_was_explicit);
    let explicit: Vec<(String, bool)> =
        sqlx::query_as("SELECT tag_key, explicit FROM memory_tags WHERE memory_id = 'm' ORDER BY tag_key")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(explicit, vec![("lisbon".into(), true), ("visa".into(), true)]);
    assert!(remove_tag(&pool, "m", "visa", TagPlacement::Row).await.unwrap());
    assert_eq!(rows_of(&pool, "m").await.len(), 1);
}
