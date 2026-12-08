use sqlx::SqlitePool;
use tempfile::TempDir;

use super::*;
use crate::testing;

async fn library() -> (TempDir, SqlitePool) {
    let root = tempfile::tempdir().unwrap();
    let pool = testing::migrated_pool_with_history(&root.path().join("live.db")).await;
    (root, pool)
}

async fn run(pool: &SqlitePool, sql: &str) {
    sqlx::raw_sql(sql).execute(pool).await.unwrap();
}

async fn merge(pool: &SqlitePool, keep: &str, other: &str) -> Result<Vec<String>, String> {
    combine_into(pool, keep, other, 42).await
}

async fn ids(pool: &SqlitePool, sql: &str) -> Vec<String> {
    sqlx::query_scalar(sql).fetch_all(pool).await.unwrap()
}

async fn pairs(pool: &SqlitePool) -> Vec<(&'static str, String, String)> {
    review(pool)
        .await
        .unwrap()
        .memories
        .into_iter()
        .map(|pair| (pair.kind, pair.keep.id, pair.other.id))
        .collect()
}

async fn after_first_merge(pool: &SqlitePool) {
    run(
        pool,
        "INSERT INTO sync_device_merges (device_pub, snapshot, merged_at, review_state)
         VALUES (x'07', 'taken', 1, 'pending')",
    )
    .await;
}

/// Two libraries merged: each had the same photo, note, link and a "Trips" Space.
async fn merged_libraries(pool: &SqlitePool) {
    run(
        pool,
        "INSERT INTO attachments (id, content_hash, mime_type, byte_size, storage_relpath)
           VALUES ('photo', 'hash-photo', 'image/jpeg', 3, 'ab/photo'),
                  ('other-photo', 'hash-other', 'image/jpeg', 3, 'ab/other');
         INSERT INTO memories (id, type, title, body, source_url, created_at) VALUES
           ('photo-here', 'image', 'Pier', NULL, NULL, 1),
           ('photo-there', 'image', 'Pier at dusk', NULL, NULL, 2),
           ('photo-else', 'image', 'Harbour', NULL, NULL, 3),
           ('note-here', 'note', 'Groceries', 'eggs, rice', NULL, 1),
           ('note-there', 'note', 'Groceries', 'eggs, rice', NULL, 2),
           ('note-edited', 'note', 'Groceries', 'eggs, rice, tea', NULL, 3),
           ('link-here', 'link', NULL, NULL, 'https://example.org/a', 1),
           ('link-there', 'link', NULL, NULL, 'https://example.org/a', 2),
           ('link-trashed', 'link', NULL, NULL, 'https://example.org/a', 3);
         UPDATE memories SET deleted_at = 9 WHERE id = 'link-trashed';
         INSERT INTO memory_attachments (memory_id, attachment_id) VALUES
           ('photo-here', 'photo'), ('photo-there', 'photo'), ('photo-else', 'other-photo');
         INSERT INTO spaces (id, name, slug, created_at) VALUES
           ('trips-here', 'Trips', 'trips', 1),
           ('trips-there', 'Trips', 'trips-abcdef', 2),
           ('work', 'Work', 'work', 3);
         INSERT INTO space_memories (space_id, memory_id) VALUES
           ('trips-there', 'photo-there'), ('trips-there', 'note-there');",
    )
    .await;
}

#[tokio::test]
async fn lists_the_same_file_note_link_and_space_name_once_each() {
    let (_root, pool) = library().await;
    merged_libraries(&pool).await;
    after_first_merge(&pool).await;

    let review = review(&pool).await.unwrap();
    let pairs: Vec<_> = review
        .memories
        .iter()
        .map(|pair| (pair.kind, pair.keep.id.as_str(), pair.other.id.as_str()))
        .collect();
    assert_eq!(
        pairs,
        vec![
            ("link", "link-here", "link-there"),
            ("note", "note-here", "note-there"),
            ("file", "photo-here", "photo-there"),
        ]
    );
    assert_eq!(review.spaces.len(), 1);
    assert_eq!(review.spaces[0].keep.id, "trips-here");
    assert_eq!(review.spaces[0].other.slug, "trips-abcdef");
    assert_eq!(review.spaces[0].other.memory_count, 2);
}

#[tokio::test]
async fn each_copy_names_the_device_that_first_saved_it() {
    let (_root, pool) = library().await;
    merged_libraries(&pool).await;
    after_first_merge(&pool).await;
    run(
        &pool,
        "INSERT INTO sync_versions (version_id, resource_kind, resource_id, origin_device, dot,
                                   vector_json, tombstone, content_hash, created_at) VALUES
           (printf('%032d', 1), 'memory', 'link-there', 'aa', 1, '{}', 0, printf('%064d', 1), 5),
           (printf('%032d', 2), 'memory', 'link-there', 'bb', 1, '{}', 0, printf('%064d', 2), 0),
           (printf('%032d', 3), 'space', 'trips-here', 'cc', 1, '{}', 0, printf('%064d', 3), 1);
         INSERT INTO sync_version_parents (version_id, parent_version_id)
           VALUES (printf('%032d', 2), printf('%032d', 1));",
    )
    .await;

    let review = review(&pool).await.unwrap();
    let link = &review.memories[0];
    assert_eq!(link.keep.origin_device, None);
    assert_eq!(link.other.origin_device.as_deref(), Some("aa"));
    assert_eq!(review.spaces[0].keep.origin_device.as_deref(), Some("cc"));
    assert_eq!(review.spaces[0].other.origin_device, None);
}

#[tokio::test]
async fn nothing_is_listed_without_a_first_merge_to_review() {
    let (_root, pool) = library().await;
    merged_libraries(&pool).await;
    let review = review(&pool).await.unwrap();
    assert!(!review.pending);
    assert!(review.memories.is_empty());
}

#[tokio::test]
async fn merging_keeps_one_memory_with_both_tags_and_spaces_as_synced_writes() {
    let (_root, pool) = library().await;
    merged_libraries(&pool).await;
    after_first_merge(&pool).await;
    testing::add_tag(&pool, "photo-here", "sea").await;
    testing::add_tag(&pool, "photo-there", "sea").await;
    testing::add_tag(&pool, "photo-there", "family").await;
    run(
        &pool,
        "UPDATE sync_resource_versions SET committed_revision = local_revision",
    )
    .await;

    let gained = merge(&pool, "photo-here", "photo-there").await.unwrap();

    assert_eq!(gained, vec!["family".to_string()]);
    let tags: Vec<String> = sqlx::query_scalar(
        "SELECT tag_key FROM memory_tags WHERE memory_id = 'photo-here' ORDER BY tag_key",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(tags, vec!["family", "sea"]);
    let spaces: Vec<String> =
        sqlx::query_scalar("SELECT space_id FROM space_memories WHERE memory_id = 'photo-here'")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(spaces, vec!["trips-there"]);
    let trashed: Option<i64> =
        sqlx::query_scalar("SELECT deleted_at FROM memories WHERE id = 'photo-there'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(trashed, Some(42));
    let dirty: Vec<String> = sqlx::query_scalar(
        "SELECT resource_id FROM sync_resource_versions
          WHERE resource_kind = 'memory' AND is_dirty ORDER BY resource_id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(dirty, vec!["photo-here", "photo-there"]);

    let left = review(&pool).await.unwrap();
    assert!(left.memories.iter().all(|pair| pair.kind != "file"));
}

#[tokio::test]
async fn merging_spaces_moves_the_memories_and_deletes_the_other() {
    let (_root, pool) = library().await;
    merged_libraries(&pool).await;
    after_first_merge(&pool).await;

    merge_spaces(&pool, "trips-here", "trips-there")
        .await
        .unwrap();

    let members: Vec<String> = sqlx::query_scalar(
        "SELECT memory_id FROM space_memories WHERE space_id = 'trips-here' ORDER BY memory_id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(members, vec!["note-there", "photo-there"]);
    let gone: i64 = sqlx::query_scalar("SELECT count(*) FROM spaces WHERE id = 'trips-there'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(gone, 0);
}

#[tokio::test]
async fn the_review_closes_once_nothing_is_left() {
    let (_root, pool) = library().await;
    merged_libraries(&pool).await;
    after_first_merge(&pool).await;
    for (keep, other) in [
        ("photo-here", "photo-there"),
        ("note-here", "note-there"),
        ("link-here", "link-there"),
    ] {
        merge(&pool, keep, other).await.unwrap();
    }
    merge_spaces(&pool, "trips-here", "trips-there")
        .await
        .unwrap();

    assert!(!review(&pool).await.unwrap().pending);
    assert!(!pending(&pool).await.unwrap());
}

#[tokio::test]
async fn a_trashed_memory_cannot_be_merged() {
    let (_root, pool) = library().await;
    merged_libraries(&pool).await;
    assert!(combine_into(&pool, "link-here", "link-trashed", 42)
        .await
        .is_err());
}

#[tokio::test]
async fn notes_match_on_their_text_and_are_labelled_by_it() {
    let (_root, pool) = library().await;
    after_first_merge(&pool).await;
    run(
        &pool,
        r#"INSERT INTO memories (id, type, body, created_at) VALUES
           ('doc-here', 'note', '{"type":"doc","content":[{"type":"paragraph","attrs":{"id":"a1"},"content":[{"type":"text","text":"Call the plumber"}]}]}', 1),
           ('doc-there', 'note', '{"type":"doc","content":[{"type":"paragraph","attrs":{"id":"b2"},"content":[{"type":"text","text":"Call the plumber"}]}]}', 2);
         INSERT INTO attachments (id, content_hash, mime_type, byte_size, original_name, storage_relpath)
           VALUES ('scan', 'hash-scan', 'image/png', 3, 'receipt.png', 'ab/scan');
         INSERT INTO memories (id, type, created_at) VALUES ('scan-here', 'image', 1), ('scan-there', 'image', 2);
         INSERT INTO memory_attachments (memory_id, attachment_id) VALUES ('scan-here', 'scan'), ('scan-there', 'scan');"#,
    )
    .await;

    let review = review(&pool).await.unwrap();
    let labels: Vec<_> = review
        .memories
        .iter()
        .map(|pair| (pair.kind, pair.keep.label.as_str(), pair.other.id.as_str()))
        .collect();
    assert_eq!(
        labels,
        vec![
            ("note", "Call the plumber", "doc-there"),
            ("file", "receipt.png", "scan-there")
        ]
    );
}

#[tokio::test]
async fn links_and_notes_sharing_a_file_are_not_the_same_file() {
    let (_root, pool) = library().await;
    after_first_merge(&pool).await;
    run(
        &pool,
        "INSERT INTO attachments (id, content_hash, mime_type, byte_size, storage_relpath)
           VALUES ('icon', 'hash-icon', 'image/png', 3, 'ab/icon'),
                  ('pic', 'hash-pic', 'image/jpeg', 3, 'ab/pic');
         INSERT INTO memories (id, type, title, body, source_url, created_at) VALUES
           ('l1', 'link', NULL, NULL, 'https://site.org/one', 1),
           ('l2', 'link', NULL, NULL, 'https://site.org/two', 2),
           ('photo', 'image', NULL, NULL, NULL, 1),
           ('note', 'note', 'Trip', 'what we saw', NULL, 2);
         INSERT INTO memory_attachments (memory_id, attachment_id, position) VALUES
           ('l1', 'icon', 3), ('l2', 'icon', 3), ('photo', 'pic', 0), ('note', 'pic', 0);",
    )
    .await;

    assert!(pairs(&pool).await.is_empty());
}

#[tokio::test]
async fn notes_with_the_same_words_but_other_ticks_or_files_differ() {
    let (_root, pool) = library().await;
    after_first_merge(&pool).await;
    run(
        &pool,
        "INSERT INTO attachments (id, content_hash, mime_type, byte_size, storage_relpath)
           VALUES ('a', 'hash-a', 'image/jpeg', 3, 'ab/a'), ('b', 'hash-b', 'image/jpeg', 3, 'ab/b');
         INSERT INTO memories (id, type, title, body, created_at) VALUES
           ('list-1', 'note', 'Groceries', 'eggs rice', 1),
           ('list-2', 'note', 'Groceries', 'eggs rice', 2),
           ('list-3', 'note', 'Groceries', 'eggs rice', 3),
           ('photo-1', 'note', 'Beach', 'the pier', 1),
           ('photo-2', 'note', 'Beach', 'the pier', 2);
         INSERT INTO memory_task_items (id, memory_id, position, text, state) VALUES
           ('t1', 'list-1', 0, 'eggs', 'completed'), ('t2', 'list-1', 1, 'rice', 'pending'),
           ('t3', 'list-2', 0, 'eggs', 'pending'), ('t4', 'list-2', 1, 'rice', 'pending'),
           ('t5', 'list-3', 0, 'eggs', 'completed'), ('t6', 'list-3', 1, 'rice', 'pending');
         INSERT INTO memory_attachments (memory_id, attachment_id) VALUES
           ('photo-1', 'a'), ('photo-2', 'b');",
    )
    .await;

    assert_eq!(
        pairs(&pool).await,
        vec![("note", "list-1".to_string(), "list-3".to_string())]
    );
}

#[tokio::test]
async fn merging_adopts_the_persons_tag_and_leaves_a_removed_one_out() {
    let (_root, pool) = library().await;
    merged_libraries(&pool).await;
    run(
        &pool,
        "INSERT INTO memory_tags (memory_id, tag_name, tag_key, added_by, confidence) VALUES
           ('photo-here', 'sea', 'sea', 'auto', 0.6),
           ('photo-there', 'sea', 'sea', 'user', NULL),
           ('photo-there', 'boat', 'boat', 'auto', 0.7);
         INSERT INTO memory_removed_tags (memory_id, tag_key) VALUES ('photo-here', 'boat');",
    )
    .await;

    let gained = merge(&pool, "photo-here", "photo-there").await.unwrap();

    assert!(gained.is_empty());
    let tags: Vec<(String, String)> = sqlx::query_as(
        "SELECT tag_key, added_by FROM memory_tags WHERE memory_id = 'photo-here' ORDER BY tag_key",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(tags, vec![("sea".to_string(), "user".to_string())]);
}

#[tokio::test]
async fn merging_keeps_the_pin_and_fills_an_empty_title_and_description() {
    let (_root, pool) = library().await;
    run(
        &pool,
        "INSERT INTO memories (id, type, title, description, is_pinned, source_url, created_at) VALUES
           ('old', 'link', '', NULL, 0, 'https://example.org/a', 1),
           ('new', 'link', 'Recipe', 'From Ana', 1, 'https://example.org/a', 2);",
    )
    .await;

    merge(&pool, "old", "new").await.unwrap();

    let kept: (String, String, i64) =
        sqlx::query_as("SELECT title, description, is_pinned FROM memories WHERE id = 'old'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(kept, ("Recipe".into(), "From Ana".into(), 1));
}

#[tokio::test]
async fn merging_spaces_appends_positions_and_carries_layouts_and_locked_tags() {
    let (_root, pool) = library().await;
    merged_libraries(&pool).await;
    run(
        &pool,
        "UPDATE space_memories SET position = 0 WHERE memory_id = 'photo-there';
         UPDATE space_memories SET position = 1 WHERE memory_id = 'note-there';
         INSERT INTO space_memories (space_id, memory_id, position) VALUES
           ('trips-here', 'photo-else', 0), ('trips-here', 'link-here', 1);
         INSERT INTO space_memory_layouts (space_id, memory_id, x, y) VALUES ('trips-there', 'note-there', 4, 5);
         INSERT INTO space_locked_tags (space_id, tag_name, tag_key) VALUES ('trips-there', 'Sea', 'sea');",
    )
    .await;

    merge_spaces(&pool, "trips-here", "trips-there")
        .await
        .unwrap();

    let order = ids(
        &pool,
        "SELECT memory_id FROM space_memories WHERE space_id = 'trips-here' ORDER BY position",
    )
    .await;
    assert_eq!(
        order,
        vec!["photo-else", "link-here", "photo-there", "note-there"]
    );
    let layout = ids(
        &pool,
        "SELECT memory_id FROM space_memory_layouts WHERE space_id = 'trips-here'",
    )
    .await;
    assert_eq!(layout, vec!["note-there"]);
    let locked = ids(
        &pool,
        "SELECT tag_key FROM space_locked_tags WHERE space_id = 'trips-here'",
    )
    .await;
    assert_eq!(locked, vec!["sea"]);
}
