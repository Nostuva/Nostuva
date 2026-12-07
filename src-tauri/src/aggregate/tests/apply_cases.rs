use sqlx::sqlite::SqliteConnectOptions;
use sqlx::SqlitePool;

use super::fixture::{hash_of, Library, SPACE_ID};
use super::roundtrip::dump_synced_columns;
use crate::aggregate::{
    apply_memory_aggregate, apply_space_descriptor, read_memory_aggregate, read_space_descriptor,
    AggregateError, Package, SpaceDescriptorV1,
};

async fn scalar(pool: &SqlitePool, sql: &str) -> String {
    sqlx::query_scalar(&format!("SELECT CAST(({sql}) AS TEXT)"))
        .fetch_one(pool)
        .await
        .unwrap()
}

#[test]
fn applying_into_a_populated_database_leaves_other_rows_alone() {
    tauri::async_runtime::block_on(async {
        let source = Library::full().await;
        let target = Library::empty().await;
        target
            .exec("INSERT INTO memories (id, type, title) VALUES ('local-only', 'note', 'Mine')")
            .await;
        target.exec("INSERT INTO memory_tags (memory_id, tag_name, tag_key, added_by) VALUES ('local-only', 'keep', 'keep', 'user')").await;
        target.exec("INSERT INTO memory_links (id, source_memory_id, target_memory_id) VALUES ('l-in', 'local-only', 'local-only')").await;
        source.copy_descriptors_to(&target).await;
        let local_before = target.read("local-only").await.unwrap();

        source.copy_all_memories_to(&target).await;

        assert_eq!(target.read("local-only").await.unwrap(), local_before);
        for id in ["note-1", "todo-1"] {
            assert_eq!(
                target.read(id).await.unwrap().encode().unwrap(),
                source.read(id).await.unwrap().encode().unwrap()
            );
        }
    });
}

#[test]
fn incoming_links_from_other_memories_survive_an_apply() {
    tauri::async_runtime::block_on(async {
        let source = Library::full().await;
        let target = Library::empty().await;
        source.copy_descriptors_to(&target).await;
        source.copy_all_memories_to(&target).await;

        let mut changed = source.read("note-1").await.unwrap();
        changed.outgoing_links.clear();
        target.apply(&changed).await;

        assert_eq!(
            scalar(
                &target.pool,
                "SELECT count(*) FROM memory_links WHERE target_memory_id = 'note-1'"
            )
            .await,
            "1"
        );
        assert_eq!(
            scalar(
                &target.pool,
                "SELECT count(*) FROM memory_links WHERE source_memory_id = 'note-1'"
            )
            .await,
            "0"
        );
    });
}

#[test]
fn a_smaller_aggregate_removes_the_children_it_no_longer_has() {
    tauri::async_runtime::block_on(async {
        let source = Library::full().await;
        let target = Library::empty().await;
        source.copy_descriptors_to(&target).await;
        source.copy_all_memories_to(&target).await;

        let mut shrunk = source.read("todo-1").await.unwrap();
        shrunk.task_items.retain(|t| t.id == "task-a");
        shrunk.reset_events.clear();
        shrunk.schedules.retain(|s| s.id == "sched-once");
        shrunk.todo = None;
        target.apply(&shrunk).await;

        assert_eq!(target.read("todo-1").await.unwrap(), {
            let mut expected = shrunk.clone();
            expected.canonicalize();
            expected
        });
        assert_eq!(
            scalar(&target.pool, "SELECT count(*) FROM schedule_occurrences").await,
            "0"
        );
        assert_eq!(
            scalar(&target.pool, "SELECT count(*) FROM todo_reset_event_tasks").await,
            "0"
        );
    });
}

#[test]
fn local_embeddings_and_delivery_state_survive_an_apply() {
    tauri::async_runtime::block_on(async {
        let source = Library::full().await;
        let target = Library::empty().await;
        source.copy_descriptors_to(&target).await;
        source.copy_all_memories_to(&target).await;
        target
            .exec("INSERT INTO memory_signals (id, memory_id, signal_type, producer, data_json, model_id, dimension) VALUES ('sig-local-embedding', 'note-1', 'embedding', 'm', '{\"embedding\":[1],\"modality\":\"image\"}', 'm', 1)")
            .await;
        target
            .exec("UPDATE schedule_occurrences SET status = 'pending', attempts = 4, last_error = 'offline' WHERE id = 'occ-fired'")
            .await;

        for id in ["note-1", "todo-1"] {
            target.apply(&source.read(id).await.unwrap()).await;
        }

        assert_eq!(
            scalar(
                &target.pool,
                "SELECT count(*) FROM memory_signals WHERE id = 'sig-local-embedding'"
            )
            .await,
            "1"
        );
        assert_eq!(
            scalar(&target.pool, "SELECT status || attempts || last_error FROM schedule_occurrences WHERE id = 'occ-fired'").await,
            "pending4offline"
        );
    });
}

#[test]
fn received_occurrences_arrive_inert() {
    tauri::async_runtime::block_on(async {
        let source = Library::full().await;
        let target = Library::empty().await;
        source.copy_descriptors_to(&target).await;
        source.copy_all_memories_to(&target).await;

        assert_eq!(
            scalar(
                &target.pool,
                "SELECT group_concat(status) FROM schedule_occurrences"
            )
            .await,
            "cancelled"
        );
        assert_eq!(
            scalar(
                &target.pool,
                "SELECT count(*) FROM schedule_occurrences WHERE status = 'pending'"
            )
            .await,
            "0"
        );
    });
}

#[test]
fn an_attachment_already_present_under_another_id_is_reused() {
    tauri::async_runtime::block_on(async {
        let source = Library::full().await;
        let target = Library::empty().await;
        let hash = hash_of("image bytes");
        target
            .exec(&format!(
                "INSERT INTO attachments (id, content_hash, mime_type, byte_size, storage_relpath)
                 VALUES ('local-att', '{hash}', 'image/png', 2048, 'x/y.png')"
            ))
            .await;
        source.copy_descriptors_to(&target).await;

        let report = target.apply(&source.read("image-1").await.unwrap()).await;

        assert_eq!(
            scalar(
                &target.pool,
                "SELECT attachment_id FROM memory_attachments WHERE memory_id = 'image-1'"
            )
            .await,
            "local-att"
        );
        assert_eq!(
            scalar(
                &target.pool,
                &format!("SELECT count(*) FROM attachments WHERE content_hash = '{hash}'")
            )
            .await,
            "1"
        );
        assert!(report.missing_file_hashes.is_empty());
        assert_eq!(
            target.read("image-1").await.unwrap().files[0].content_hash,
            hash
        );
    });
}

#[test]
fn new_files_get_derived_paths_and_are_reported_as_missing() {
    tauri::async_runtime::block_on(async {
        let source = Library::full().await;
        let target = Library::empty().await;
        source.copy_descriptors_to(&target).await;

        let report = target.apply(&source.read("image-1").await.unwrap()).await;

        let hash = hash_of("image bytes");
        assert_eq!(report.missing_file_hashes, vec![hash.clone()]);
        assert_eq!(
            scalar(
                &target.pool,
                &format!("SELECT storage_relpath FROM attachments WHERE content_hash = '{hash}'")
            )
            .await,
            format!("{}/{}/{hash}.png", &hash[0..2], &hash[2..4])
        );
        assert_eq!(
            scalar(
                &target.pool,
                &format!("SELECT t.storage_relpath FROM attachment_thumbs t JOIN attachments a ON a.id = t.attachment_id WHERE a.content_hash = '{hash}'")
            )
            .await,
            format!("thumbs/{}/{}/{hash}_thumb.webp", &hash[0..2], &hash[2..4])
        );
    });
}

#[test]
fn unresolved_links_and_spaces_are_reported_and_a_second_apply_completes_them() {
    tauri::async_runtime::block_on(async {
        let source = Library::full().await;
        let target = Library::empty().await;

        let first = target.apply(&source.read("note-1").await.unwrap()).await;
        assert_eq!(first.unresolved_space_ids, vec![SPACE_ID.to_string()]);
        let mut targets = first.unresolved_link_targets.clone();
        targets.sort();
        assert_eq!(targets, vec!["image-1".to_string(), "link-1".to_string()]);
        assert_eq!(
            scalar(&target.pool, "SELECT count(*) FROM memory_links").await,
            "0"
        );

        source.copy_descriptors_to(&target).await;
        for id in ["link-1", "image-1"] {
            target.apply(&source.read(id).await.unwrap()).await;
        }
        let second = target.apply(&source.read("note-1").await.unwrap()).await;
        assert!(second.unresolved_space_ids.is_empty());
        assert!(second.unresolved_link_targets.is_empty());
        assert_eq!(
            scalar(
                &target.pool,
                "SELECT count(*) FROM memory_links WHERE source_memory_id = 'note-1'"
            )
            .await,
            "2"
        );
    });
}

#[test]
fn a_task_id_owned_by_another_memory_is_refused_and_rolls_back() {
    tauri::async_runtime::block_on(async {
        let source = Library::full().await;
        let target = Library::empty().await;
        source.copy_descriptors_to(&target).await;
        target.apply(&source.read("todo-1").await.unwrap()).await;

        let mut thief = source.read("note-1").await.unwrap();
        thief.task_items = source.read("todo-1").await.unwrap().task_items;
        let mut tx = target.pool.begin().await.unwrap();
        let result = apply_memory_aggregate(&mut tx, &thief).await;
        assert!(matches!(result, Err(AggregateError::Invalid(_))));
        tx.rollback().await.unwrap();

        assert_eq!(
            scalar(
                &target.pool,
                "SELECT count(*) FROM memories WHERE id = 'note-1'"
            )
            .await,
            "0"
        );
        assert_eq!(
            scalar(
                &target.pool,
                "SELECT memory_id FROM memory_task_items WHERE id = 'task-a'"
            )
            .await,
            "todo-1"
        );
    });
}

#[test]
fn apply_refuses_to_run_without_foreign_key_enforcement() {
    tauri::async_runtime::block_on(async {
        let source = Library::full().await;
        let work = tempfile::tempdir().unwrap();
        let options = SqliteConnectOptions::new()
            .filename(work.path().join("fk-off.db"))
            .create_if_missing(true)
            .foreign_keys(false);
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await
            .unwrap();
        crate::testing::apply_migrations(&pool).await;
        let mut conn = pool.acquire().await.unwrap();
        assert!(matches!(
            apply_memory_aggregate(&mut conn, &source.read("note-1").await.unwrap()).await,
            Err(AggregateError::ForeignKeysDisabled)
        ));
    });
}

#[test]
fn a_space_slug_used_by_another_local_space_is_reported() {
    tauri::async_runtime::block_on(async {
        let source = Library::full().await;
        let target = Library::empty().await;
        target
            .exec("INSERT INTO spaces (id, name, slug) VALUES ('other', 'Other', 'reading')")
            .await;
        let descriptor: SpaceDescriptorV1 = {
            let mut conn = source.pool.acquire().await.unwrap();
            read_space_descriptor(&mut conn, SPACE_ID)
                .await
                .unwrap()
                .unwrap()
        };
        let mut conn = target.pool.acquire().await.unwrap();
        match apply_space_descriptor(&mut conn, &descriptor).await {
            Err(AggregateError::SlugTaken { local_space_id, .. }) => {
                assert_eq!(local_space_id, "other")
            }
            other => panic!("{other:?}"),
        }
    });
}

#[test]
fn a_changed_descriptor_updates_the_space_and_keeps_its_lock_state_columns() {
    tauri::async_runtime::block_on(async {
        let source = Library::full().await;
        let target = Library::empty().await;
        source.copy_descriptors_to(&target).await;
        let mut descriptor = {
            let mut conn = source.pool.acquire().await.unwrap();
            read_space_descriptor(&mut conn, SPACE_ID)
                .await
                .unwrap()
                .unwrap()
        };
        descriptor.name = Some("Renamed".into());
        descriptor.locked_tags.clear();
        descriptor.image = None;
        let mut conn = target.pool.acquire().await.unwrap();
        apply_space_descriptor(&mut conn, &descriptor)
            .await
            .unwrap();
        drop(conn);

        let mut conn = target.pool.acquire().await.unwrap();
        assert_eq!(
            read_space_descriptor(&mut conn, SPACE_ID)
                .await
                .unwrap()
                .unwrap()
                .encode()
                .unwrap(),
            descriptor.encode().unwrap()
        );
        drop(conn);
    });
}

#[test]
fn full_dumps_match_after_a_populated_apply() {
    tauri::async_runtime::block_on(async {
        let source = Library::full().await;
        let target = Library::empty().await;
        target
            .exec("INSERT OR REPLACE INTO tag_meta (tag_name, color, tag_key) VALUES ('book', '#000000', 'book')")
            .await;
        source.copy_descriptors_to(&target).await;
        source.copy_all_memories_to(&target).await;
        assert_eq!(
            dump_synced_columns(&target.pool).await,
            dump_synced_columns(&source.pool).await
        );
    });
}
