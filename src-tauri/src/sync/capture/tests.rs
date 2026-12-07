use super::table_cases;
use super::*;
use crate::testing::{migrated_pool, open_pool};
use sqlx::SqlitePool;
use std::path::PathBuf;
use std::time::Duration;
use tempfile::TempDir;

pub(super) const BASE_WORLD: &str = "
    INSERT INTO memories (id, type) VALUES ('m1', 'note'), ('m2', 'note');
    INSERT INTO spaces (id, slug) VALUES ('s1', 's1');
    INSERT INTO attachments (id, content_hash, mime_type, byte_size, storage_relpath)
      VALUES ('a1', 'h1', 'text/plain', 1, 'a1');
";

pub(super) struct TwoConnections {
    _dir: TempDir,
    pub first: SqlitePool,
    pub second: SqlitePool,
}

impl TwoConnections {
    pub async fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let path: PathBuf = dir.path().join("capture.db");
        let first = migrated_pool(&path).await;
        let second = open_pool(&path).await;
        Self {
            _dir: dir,
            first,
            second,
        }
    }

    pub async fn with_base_world() -> Self {
        let db = Self::new().await;
        run(&db.first, BASE_WORLD).await;
        db.settle().await;
        db
    }

    pub async fn settle(&self) {
        run(
            &self.first,
            "UPDATE sync_resource_versions SET committed_revision = local_revision",
        )
        .await;
    }
}

pub(super) async fn run(pool: &SqlitePool, sql: &str) {
    sqlx::raw_sql(sql)
        .execute(pool)
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"));
}

pub(super) async fn dirty(pool: &SqlitePool) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT resource_kind || ':' || resource_id FROM sync_resource_versions
         WHERE is_dirty = 1 ORDER BY 1",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

pub(super) async fn tombstones(pool: &SqlitePool) -> Vec<String> {
    sqlx::query_scalar("SELECT resource_kind || ':' || resource_id FROM sync_tombstones ORDER BY 1")
        .fetch_all(pool)
        .await
        .unwrap()
}

async fn revision(pool: &SqlitePool, resource: &str) -> i64 {
    let (kind, id) = resource.split_once(':').unwrap();
    sqlx::query_scalar(
        "SELECT local_revision FROM sync_resource_versions WHERE resource_kind = $1 AND resource_id = $2",
    )
    .bind(kind)
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn guard_rows(pool: &SqlitePool) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM sync_receive_guard")
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn snapshot(pool: &SqlitePool) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT resource_kind || ':' || resource_id || ':' || local_revision || ':' || committed_revision
         FROM sync_resource_versions
         UNION ALL
         SELECT 'tombstone:' || resource_kind || ':' || resource_id FROM sync_tombstones
         ORDER BY 1",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

pub(super) fn strings(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| value.to_string()).collect()
}

const FULL_MEMORY: &str = "
    INSERT INTO attachments (id, content_hash, mime_type, byte_size, storage_relpath)
      VALUES ('a2', 'h2', 'text/plain', 1, 'a2');
    INSERT INTO memories (id, type) VALUES ('full', 'note'), ('peer', 'note');
    INSERT INTO memory_attachments (memory_id, attachment_id) VALUES ('full', 'a2');
    INSERT INTO attachment_thumbs (attachment_id, mime_type, byte_size, storage_relpath)
      VALUES ('a2', 'image/webp', 1, 't2');
    INSERT INTO memory_tags (memory_id, tag_name, tag_key) VALUES ('full', 'tag', 'tag');
    INSERT INTO space_memories (space_id, memory_id) VALUES ('s1', 'full');
    INSERT INTO space_memory_layouts (space_id, memory_id) VALUES ('s1', 'full');
    INSERT INTO todo_meta (memory_id) VALUES ('full');
    INSERT INTO memory_task_items (id, memory_id, position, text) VALUES ('task-full', 'full', 0, 'x');
    INSERT INTO counter_meta (memory_id, kind, start_date) VALUES ('full', 'increase_manual', '2026-10-15');
    INSERT INTO counter_entries (id, memory_id, entry_date) VALUES ('entry-full', 'full', '2026-10-15');
    INSERT INTO voice_meta (memory_id, attachment_id, sample_rate, source) VALUES ('full', 'a2', 48000, 'microphone');
    INSERT INTO memory_signals (id, memory_id, signal_type, producer, data_json)
      VALUES ('sig-full', 'full', 't', 'p', '{}');
    INSERT INTO memory_schedules (id, memory_id, kind, mode, channel)
      VALUES ('sch-full', 'full', 'reminder', 'once', 'c');
    INSERT INTO schedule_days (id, schedule_id, weekday) VALUES ('day-full', 'sch-full', 1);
    INSERT INTO schedule_targets (schedule_id, target_scope) VALUES ('sch-full', 'memory');
    INSERT INTO schedule_occurrences (id, schedule_id, memory_id, kind, fire_at)
      VALUES ('occ-full', 'sch-full', 'full', 'reminder', 1);
    INSERT INTO todo_reset_events (id, memory_id, target_scope, source, reset_at, occurrence_id)
      VALUES ('ev-full', 'full', 'memory', 'manual', 1, 'occ-full');
    INSERT INTO todo_reset_event_tasks (event_id, task_item_id, memory_id, previous_state)
      VALUES ('ev-full', 'task-full', 'full', 'completed');
    INSERT INTO memory_links (id, source_memory_id, target_memory_id) VALUES ('link-full', 'full', 'peer');
    INSERT INTO memory_links (id, source_memory_id, target_memory_id) VALUES ('link-in', 'peer', 'full');
";

#[tokio::test]
async fn every_synced_table_of_the_inventory_has_a_capture_case() {
    table_cases::assert_cases_cover_the_inventory();
}

#[tokio::test]
#[ignore = "pre-release: exhaustive insert, update and delete matrix over every synced table on two real SQLite connections"]
async fn every_synced_table_marks_its_owner_on_insert_update_and_delete_across_two_connections() {
    for case in table_cases::all() {
        case.run().await;
    }
}

#[tokio::test]
async fn an_unowned_attachment_row_is_marked_once_a_deferred_link_arrives() {
    let db = TwoConnections::with_base_world().await;
    let mut tx = db.second.begin().await.unwrap();
    sqlx::raw_sql(
        "PRAGMA defer_foreign_keys = ON;
         INSERT INTO memory_attachments (memory_id, attachment_id) VALUES ('m1', 'late');
         INSERT INTO attachments (id, content_hash, mime_type, byte_size, storage_relpath)
           VALUES ('late', 'h-late', 'text/plain', 1, 'late');",
    )
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(dirty(&db.first).await, strings(&["memory:m1"]));
    assert_eq!(revision(&db.first, "memory:m1").await, 3);
}

#[tokio::test]
async fn moving_a_child_between_owners_marks_the_old_and_the_new_owner() {
    let db = TwoConnections::with_base_world().await;
    run(
        &db.first,
        "INSERT INTO memory_tags (memory_id, tag_name, tag_key) VALUES ('m1', 'tag', 'tag');
         INSERT INTO memory_schedules (id, memory_id, kind, mode, channel) VALUES ('s-a', 'm1', 'reminder', 'once', 'c');
         INSERT INTO memory_schedules (id, memory_id, kind, mode, channel) VALUES ('s-b', 'm2', 'reminder', 'once', 'c');
         INSERT INTO schedule_days (id, schedule_id, weekday) VALUES ('d1', 's-a', 1);
         INSERT INTO memories (id, type) VALUES ('m3', 'note');
         INSERT INTO memory_links (id, source_memory_id, target_memory_id) VALUES ('l1', 'm1', 'm3');",
    )
    .await;

    db.settle().await;
    run(
        &db.second,
        "UPDATE memory_tags SET memory_id = 'm2' WHERE memory_id = 'm1'",
    )
    .await;
    assert_eq!(dirty(&db.first).await, strings(&["memory:m1", "memory:m2"]));

    db.settle().await;
    run(
        &db.second,
        "UPDATE schedule_days SET schedule_id = 's-b' WHERE id = 'd1'",
    )
    .await;
    assert_eq!(dirty(&db.first).await, strings(&["memory:m1", "memory:m2"]));

    db.settle().await;
    run(
        &db.second,
        "UPDATE memory_links SET source_memory_id = 'm2' WHERE id = 'l1'",
    )
    .await;
    assert_eq!(dirty(&db.first).await, strings(&["memory:m1", "memory:m2"]));
}

#[tokio::test]
async fn an_incoming_link_does_not_make_its_target_dirty() {
    let db = TwoConnections::with_base_world().await;
    run(
        &db.first,
        "INSERT INTO memory_links (id, source_memory_id, target_memory_id) VALUES ('l1', 'm1', 'm2')",
    )
    .await;
    assert_eq!(dirty(&db.second).await, strings(&["memory:m1"]));
}

#[tokio::test]
async fn deleting_a_link_target_marks_the_source_that_owned_the_edge() {
    let db = TwoConnections::with_base_world().await;
    run(
        &db.first,
        "INSERT INTO memory_links (id, source_memory_id, target_memory_id) VALUES ('l1', 'm1', 'm2')",
    )
    .await;
    db.settle().await;
    run(&db.second, "DELETE FROM memories WHERE id = 'm2'").await;
    assert_eq!(dirty(&db.first).await, strings(&["memory:m1", "memory:m2"]));
    assert_eq!(tombstones(&db.first).await, strings(&["memory:m2"]));
}

#[tokio::test]
async fn hard_deleting_a_memory_marks_it_and_leaves_a_tombstone_after_the_cascade() {
    let db = TwoConnections::with_base_world().await;
    run(&db.first, FULL_MEMORY).await;
    db.settle().await;

    run(&db.second, "DELETE FROM memories WHERE id = 'full'").await;

    assert_eq!(
        dirty(&db.first).await,
        strings(&["memory:full", "memory:peer"])
    );
    assert_eq!(tombstones(&db.first).await, strings(&["memory:full"]));
    let leftovers: i64 = sqlx::query_scalar(
        "SELECT (SELECT COUNT(*) FROM memory_schedules) + (SELECT COUNT(*) FROM memory_links)
              + (SELECT COUNT(*) FROM todo_reset_events) + (SELECT COUNT(*) FROM memory_attachments)",
    )
    .fetch_one(&db.first)
    .await
    .unwrap();
    assert_eq!(leftovers, 0);
}

#[tokio::test]
async fn deleting_a_space_marks_its_members_and_tombstones_the_space() {
    let db = TwoConnections::with_base_world().await;
    run(&db.first, FULL_MEMORY).await;
    run(
        &db.first,
        "INSERT INTO space_locked_tags (space_id, tag_name, tag_key) VALUES ('s1', 'tag', 'tag');",
    )
    .await;
    db.settle().await;

    run(&db.second, "DELETE FROM spaces WHERE id = 's1'").await;

    assert_eq!(
        dirty(&db.first).await,
        strings(&["memory:full", "space:s1"])
    );
    assert_eq!(tombstones(&db.first).await, strings(&["space:s1"]));
}

#[tokio::test]
async fn deleting_a_shared_attachment_marks_every_memory_voice_note_and_space_that_uses_it() {
    let db = TwoConnections::with_base_world().await;
    run(
        &db.first,
        "INSERT INTO memory_attachments (memory_id, attachment_id) VALUES ('m1', 'a1');
         INSERT INTO voice_meta (memory_id, attachment_id, sample_rate, source) VALUES ('m2', 'a1', 1, 'microphone');
         UPDATE spaces SET image_attachment_id = 'a1' WHERE id = 's1';",
    )
    .await;
    db.settle().await;

    run(&db.second, "DELETE FROM attachments WHERE id = 'a1'").await;

    assert_eq!(
        dirty(&db.first).await,
        strings(&["memory:m1", "memory:m2", "space:s1"])
    );
    let voice_attachment: Option<String> =
        sqlx::query_scalar("SELECT attachment_id FROM voice_meta WHERE memory_id = 'm2'")
            .fetch_one(&db.first)
            .await
            .unwrap();
    assert_eq!(voice_attachment, None);
}

#[tokio::test]
async fn deleting_an_occurrence_marks_the_memory_and_clears_the_reset_event_reference() {
    let db = TwoConnections::with_base_world().await;
    run(&db.first, FULL_MEMORY).await;
    db.settle().await;

    run(
        &db.second,
        "DELETE FROM schedule_occurrences WHERE id = 'occ-full'",
    )
    .await;

    assert_eq!(dirty(&db.first).await, strings(&["memory:full"]));
    let reference: Option<String> =
        sqlx::query_scalar("SELECT occurrence_id FROM todo_reset_events WHERE id = 'ev-full'")
            .fetch_one(&db.first)
            .await
            .unwrap();
    assert_eq!(reference, None);
}

#[tokio::test]
async fn trashing_a_memory_marks_it_without_a_tombstone() {
    let db = TwoConnections::with_base_world().await;
    run(
        &db.first,
        "UPDATE memories SET deleted_at = 1 WHERE id = 'm1'",
    )
    .await;
    assert_eq!(dirty(&db.second).await, strings(&["memory:m1"]));
    assert!(tombstones(&db.second).await.is_empty());
}

#[tokio::test]
async fn recreating_a_hard_deleted_resource_clears_its_tombstone() {
    let db = TwoConnections::with_base_world().await;
    run(&db.first, "DELETE FROM memories WHERE id = 'm1'").await;
    assert_eq!(tombstones(&db.second).await, strings(&["memory:m1"]));

    run(
        &db.second,
        "INSERT INTO memories (id, type) VALUES ('m1', 'note')",
    )
    .await;
    assert!(tombstones(&db.first).await.is_empty());
    assert!(dirty(&db.first).await.contains(&"memory:m1".to_string()));
}

#[tokio::test]
async fn respelling_a_tag_marks_its_key_and_leaves_its_users_alone() {
    let db = TwoConnections::with_base_world().await;
    run(
        &db.first,
        "INSERT INTO tag_meta (tag_name, tag_key) VALUES ('old', 'old');
         INSERT INTO memory_tags (memory_id, tag_name, tag_key) VALUES ('m1', 'old', 'old');
         INSERT INTO space_locked_tags (space_id, tag_name, tag_key) VALUES ('s1', 'old', 'old');",
    )
    .await;
    db.settle().await;
    run(
        &db.second,
        "UPDATE tag_meta SET tag_name = 'OLD' WHERE tag_key = 'old'",
    )
    .await;
    assert_eq!(dirty(&db.first).await, strings(&["tag:old"]));
    assert!(tombstones(&db.first).await.is_empty());
    let spellings: Vec<String> = sqlx::query_scalar(
        "SELECT tag_name FROM memory_tags UNION ALL SELECT tag_name FROM space_locked_tags",
    )
    .fetch_all(&db.first)
    .await
    .unwrap();
    assert_eq!(spellings, vec!["OLD", "OLD"]);
}

#[tokio::test]
async fn using_a_tag_creates_its_record_so_the_spelling_travels() {
    let db = TwoConnections::with_base_world().await;
    run(
        &db.first,
        "INSERT INTO memory_tags (memory_id, tag_name, tag_key) VALUES ('m1', 'iOS', 'ios')",
    )
    .await;
    assert_eq!(dirty(&db.second).await, strings(&["memory:m1", "tag:ios"]));
    let record: (String, String) =
        sqlx::query_as("SELECT tag_key, tag_name FROM tag_meta WHERE tag_key = 'ios'")
            .fetch_one(&db.second)
            .await
            .unwrap();
    assert_eq!(record, ("ios".to_string(), "iOS".to_string()));
}

#[tokio::test]
async fn replace_into_a_child_table_marks_the_owner() {
    let db = TwoConnections::with_base_world().await;
    run(
        &db.first,
        "INSERT INTO memory_tags (memory_id, tag_name, tag_key, added_by) VALUES ('m1', 'auto', 'auto', 'auto');",
    )
    .await;
    db.settle().await;
    run(
        &db.second,
        "INSERT OR REPLACE INTO memory_tags (memory_id, tag_name, tag_key, added_by, confidence) VALUES ('m1', 'auto', 'auto', 'auto', 0.5)",
    )
    .await;
    assert_eq!(dirty(&db.first).await, strings(&["memory:m1"]));
}

#[tokio::test]
async fn rolled_back_transactions_leave_no_mark_and_no_tombstone() {
    let db = TwoConnections::with_base_world().await;
    run(&db.first, FULL_MEMORY).await;
    db.settle().await;
    let before = snapshot(&db.first).await;

    let mut tx = db.second.begin().await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO memories (id, type) VALUES ('new', 'note');
         UPDATE memories SET title = 'changed' WHERE id = 'full';
         DELETE FROM memory_tags WHERE memory_id = 'full';
         DELETE FROM attachments WHERE id = 'a2';
         DELETE FROM spaces WHERE id = 's1';
         DELETE FROM memories WHERE id = 'full';",
    )
    .execute(&mut *tx)
    .await
    .unwrap();
    let marked_inside: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM sync_resource_versions WHERE is_dirty = 1")
            .fetch_one(&mut *tx)
            .await
            .unwrap();
    assert!(marked_inside >= 3);
    tx.rollback().await.unwrap();

    assert_eq!(snapshot(&db.first).await, before);
    assert!(dirty(&db.first).await.is_empty());
    assert!(tombstones(&db.first).await.is_empty());
}

#[tokio::test]
async fn uncommitted_marks_are_invisible_to_the_other_connection_until_commit() {
    let db = TwoConnections::with_base_world().await;
    let mut tx = db.second.begin().await.unwrap();
    sqlx::query("UPDATE memories SET title = 't' WHERE id = 'm1'")
        .execute(&mut *tx)
        .await
        .unwrap();
    assert!(dirty(&db.first).await.is_empty());
    tx.commit().await.unwrap();
    assert_eq!(dirty(&db.first).await, strings(&["memory:m1"]));
}

#[tokio::test]
async fn a_failed_statement_in_a_committed_transaction_leaves_no_partial_marks() {
    let db = TwoConnections::with_base_world().await;
    run(
        &db.first,
        "INSERT INTO memory_task_items (id, memory_id, position, text) VALUES ('t1', 'm1', 0, 'x'), ('t2', 'm2', 1, 'y')",
    )
    .await;
    db.settle().await;

    let mut tx = db.second.begin().await.unwrap();
    let failed = sqlx::query(
        "UPDATE memory_task_items SET state = CASE id WHEN 't1' THEN 'completed' ELSE 'bogus' END",
    )
    .execute(&mut *tx)
    .await;
    assert!(failed.is_err());
    tx.commit().await.unwrap();

    assert!(dirty(&db.first).await.is_empty());
}

#[tokio::test]
async fn a_rolled_back_savepoint_drops_only_its_own_marks() {
    let db = TwoConnections::with_base_world().await;
    let mut tx = db.second.begin().await.unwrap();
    sqlx::raw_sql(
        "UPDATE memories SET title = 'kept' WHERE id = 'm1';
         SAVEPOINT inner_work;
         UPDATE memories SET title = 'dropped' WHERE id = 'm2';
         ROLLBACK TO inner_work;
         RELEASE inner_work;",
    )
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(dirty(&db.first).await, strings(&["memory:m1"]));
}

#[tokio::test]
async fn every_revision_bump_in_a_transaction_commits_with_the_content_write() {
    let db = TwoConnections::with_base_world().await;
    let before = revision(&db.first, "memory:m1").await;
    let mut tx = db.second.begin().await.unwrap();
    for position in 0..3 {
        sqlx::query("INSERT INTO memory_task_items (id, memory_id, position, text) VALUES ($1, 'm1', $2, 'x')")
            .bind(format!("task-{position}"))
            .bind(position)
            .execute(&mut *tx)
            .await
            .unwrap();
    }
    tx.commit().await.unwrap();
    assert_eq!(revision(&db.first, "memory:m1").await, before + 3);
}

#[tokio::test]
async fn receive_transaction_applies_an_incoming_memory_without_marking_it() {
    let db = TwoConnections::with_base_world().await;
    let incoming = ResourceRef::new(ResourceKind::Memory, "incoming");

    let mut receive = ReceiveTransaction::begin(&db.first, &[incoming.clone()])
        .await
        .unwrap();
    sqlx::raw_sql(
        "INSERT INTO memories (id, type, title) VALUES ('incoming', 'note', 'remote');
         INSERT INTO memory_tags (memory_id, tag_name, tag_key) VALUES ('incoming', 'tag', 'tag');
         INSERT INTO memory_task_items (id, memory_id, position, text) VALUES ('rt', 'incoming', 0, 'x');
         UPDATE memories SET title = 'remote 2' WHERE id = 'incoming';",
    )
    .execute(receive.connection())
    .await
    .unwrap();
    assert_eq!(guard_rows(&db.second).await, 0);
    receive.commit().await.unwrap();

    assert_eq!(guard_rows(&db.second).await, 0);
    assert!(!dirty(&db.second)
        .await
        .contains(&"memory:incoming".to_string()));
    run(
        &db.second,
        "UPDATE memories SET title = 'local edit' WHERE id = 'incoming'",
    )
    .await;
    assert!(dirty(&db.first)
        .await
        .contains(&"memory:incoming".to_string()));
}

#[tokio::test]
async fn receive_suppression_covers_only_the_resources_it_names() {
    let db = TwoConnections::with_base_world().await;
    db.settle().await;

    let mut receive =
        ReceiveTransaction::begin(&db.first, &[ResourceRef::new(ResourceKind::Memory, "m1")])
            .await
            .unwrap();
    sqlx::raw_sql(
        "UPDATE memories SET title = 'remote' WHERE id = 'm1';
         UPDATE memories SET title = 'also written' WHERE id = 'm2';
         INSERT INTO memory_links (id, source_memory_id, target_memory_id) VALUES ('l', 'm2', 'm1');",
    )
    .execute(receive.connection())
    .await
    .unwrap();
    receive.commit().await.unwrap();

    assert_eq!(dirty(&db.second).await, strings(&["memory:m2"]));
}

#[tokio::test]
async fn a_hard_delete_received_for_a_guarded_memory_is_tombstoned_without_a_local_mark() {
    let db = TwoConnections::with_base_world().await;
    run(&db.first, FULL_MEMORY).await;
    db.settle().await;

    let mut receive = ReceiveTransaction::begin(
        &db.first,
        &[
            ResourceRef::new(ResourceKind::Memory, "full"),
            ResourceRef::new(ResourceKind::Memory, "peer"),
        ],
    )
    .await
    .unwrap();
    sqlx::query("DELETE FROM memories WHERE id = 'full'")
        .execute(receive.connection())
        .await
        .unwrap();
    receive.commit().await.unwrap();

    assert!(dirty(&db.second).await.is_empty());
    assert_eq!(tombstones(&db.second).await, strings(&["memory:full"]));
}

#[tokio::test]
async fn a_rolled_back_receive_leaves_no_guard_rows_and_no_suppressed_edits() {
    let db = TwoConnections::with_base_world().await;
    db.settle().await;

    let mut receive =
        ReceiveTransaction::begin(&db.first, &[ResourceRef::new(ResourceKind::Memory, "m1")])
            .await
            .unwrap();
    sqlx::query("UPDATE memories SET title = 'remote' WHERE id = 'm1'")
        .execute(receive.connection())
        .await
        .unwrap();
    drop(receive);

    assert_eq!(guard_rows(&db.second).await, 0);
    run(
        &db.second,
        "UPDATE memories SET title = 'local' WHERE id = 'm1'",
    )
    .await;
    assert_eq!(dirty(&db.first).await, strings(&["memory:m1"]));
}

#[tokio::test]
async fn a_local_edit_on_another_connection_waits_for_the_receive_and_is_still_captured() {
    let db = TwoConnections::with_base_world().await;
    db.settle().await;

    let mut receive =
        ReceiveTransaction::begin(&db.first, &[ResourceRef::new(ResourceKind::Memory, "m1")])
            .await
            .unwrap();
    sqlx::query("UPDATE memories SET body = 'remote' WHERE id = 'm1'")
        .execute(receive.connection())
        .await
        .unwrap();

    let other = db.second.clone();
    let local_edit = tokio::spawn(async move {
        sqlx::query("UPDATE memories SET title = 'local' WHERE id = 'm1'")
            .execute(&other)
            .await
            .unwrap();
    });
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!local_edit.is_finished());

    receive.commit().await.unwrap();
    local_edit.await.unwrap();

    assert_eq!(dirty(&db.first).await, strings(&["memory:m1"]));
    assert_eq!(guard_rows(&db.first).await, 0);
}

#[tokio::test]
async fn committing_a_snapshot_revision_clears_the_mark_only_if_nothing_changed_since() {
    let db = TwoConnections::with_base_world().await;
    let memory = ResourceRef::new(ResourceKind::Memory, "m1");
    run(
        &db.first,
        "UPDATE memories SET title = 'first' WHERE id = 'm1'",
    )
    .await;
    let snapshot_revision = revision(&db.first, "memory:m1").await;

    run(
        &db.second,
        "UPDATE memories SET title = 'edit during snapshot' WHERE id = 'm1'",
    )
    .await;

    let mut conn = db.first.acquire().await.unwrap();
    assert!(mark_committed(&mut conn, &memory, snapshot_revision)
        .await
        .unwrap());
    drop(conn);
    let still_dirty = dirty_resources(&db.first).await.unwrap();
    assert_eq!(still_dirty.len(), 1);
    let m1 = still_dirty.iter().find(|d| d.resource == memory).unwrap();
    assert_eq!(m1.committed_revision, snapshot_revision);
    assert_eq!(m1.local_revision, snapshot_revision + 1);

    let mut conn = db.first.acquire().await.unwrap();
    assert!(mark_committed(&mut conn, &memory, snapshot_revision + 1)
        .await
        .unwrap());
    assert!(!mark_committed(&mut conn, &memory, snapshot_revision + 1)
        .await
        .unwrap());
    assert!(!mark_committed(&mut conn, &memory, snapshot_revision + 5)
        .await
        .unwrap());
    drop(conn);
    assert!(!dirty(&db.first).await.contains(&"memory:m1".to_string()));
}

#[tokio::test]
async fn dirty_resources_report_deletions_in_change_order() {
    let db = TwoConnections::with_base_world().await;
    db.settle().await;
    run(&db.first, "UPDATE memories SET title = 'x' WHERE id = 'm1'").await;
    tokio::time::sleep(Duration::from_millis(5)).await;
    run(&db.first, "DELETE FROM memories WHERE id = 'm2'").await;

    let listed = dirty_resources(&db.second).await.unwrap();
    let summary: Vec<(String, bool)> = listed
        .iter()
        .map(|d| (d.resource.id.clone(), d.deleted))
        .collect();
    assert_eq!(
        summary,
        vec![("m1".to_string(), false), ("m2".to_string(), true)]
    );
}
