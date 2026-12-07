use std::collections::BTreeSet;

use super::fixture::*;
use crate::sync::exchange::tests::fixture::{pull_between, settle, Peer};
use crate::sync::resolution::{preview_plain, Choice, Pick};

async fn todo_pair() -> (Peer, Peer) {
    let a = Peer::new("device-a").await;
    let b = Peer::new("device-b").await;
    a.exec(TODO_GRAPH).await;
    settle(&a, &b).await;
    assert!(b.count("SELECT COUNT(*) FROM schedule_occurrences").await >= 1);
    a.exec("UPDATE memory_task_items SET text = 'Buy oat milk' WHERE id = 'task-a'")
        .await;
    b.exec("UPDATE memory_task_items SET state = 'completed' WHERE id = 'task-a'")
        .await;
    exchange_both_ways(&a, &b).await;
    (a, b)
}

async fn ids(peer: &Peer, sql: &str) -> BTreeSet<String> {
    sqlx::query_scalar::<_, String>(sql)
        .fetch_all(peer.pool())
        .await
        .unwrap()
        .into_iter()
        .collect()
}

#[tokio::test]
async fn keep_both_gives_the_copy_fresh_ids_and_remaps_every_reference() {
    let (_a, b) = todo_pair().await;
    let found = only_conflict(&b).await;

    let resolution = resolved(&b, &found, Choice::Both).await;
    let copy = resolution.copy_memory_id.unwrap();

    let tasks_of = |id: &str| format!("SELECT id FROM memory_task_items WHERE memory_id = '{id}'");
    let original_tasks = ids(&b, &tasks_of("todo-1")).await;
    let copy_tasks = ids(&b, &tasks_of(&copy)).await;
    assert_eq!(copy_tasks.len(), 2);
    assert!(original_tasks.is_disjoint(&copy_tasks));

    let schedules_of =
        |id: &str| format!("SELECT id FROM memory_schedules WHERE memory_id = '{id}'");
    let original_schedules = ids(&b, &schedules_of("todo-1")).await;
    let copy_schedules = ids(&b, &schedules_of(&copy)).await;
    assert_eq!(copy_schedules.len(), 1);
    assert!(original_schedules.is_disjoint(&copy_schedules));

    let occurrences_of =
        |id: &str| format!("SELECT id FROM schedule_occurrences WHERE memory_id = '{id}'");
    let copy_occurrences = ids(&b, &occurrences_of(&copy)).await;
    assert_eq!(
        copy_occurrences.len(),
        ids(&b, &occurrences_of("todo-1")).await.len()
    );
    assert!(!copy_occurrences.is_empty());
    assert!(ids(&b, &occurrences_of("todo-1"))
        .await
        .is_disjoint(&copy_occurrences));

    let targets = ids(
        &b,
        &format!(
            "SELECT task_item_id FROM schedule_targets
             WHERE schedule_id IN (SELECT id FROM memory_schedules WHERE memory_id = '{copy}')"
        ),
    )
    .await;
    assert_eq!(targets.len(), 1);
    assert!(targets.is_subset(&copy_tasks));

    let reset = ids(
        &b,
        &format!("SELECT id FROM todo_reset_events WHERE memory_id = '{copy}'"),
    )
    .await;
    assert_eq!(reset.len(), 1);
    assert!(reset.is_disjoint(
        &ids(
            &b,
            "SELECT id FROM todo_reset_events WHERE memory_id = 'todo-1'"
        )
        .await
    ));
    let reset_schedule = ids(
        &b,
        &format!("SELECT schedule_id FROM todo_reset_events WHERE memory_id = '{copy}'"),
    )
    .await;
    let reset_occurrence = ids(
        &b,
        &format!("SELECT occurrence_id FROM todo_reset_events WHERE memory_id = '{copy}'"),
    )
    .await;
    assert!(reset_schedule.is_subset(&copy_schedules));
    assert!(reset_occurrence.is_subset(&copy_occurrences));
    let reset_tasks = ids(
        &b,
        &format!("SELECT task_item_id FROM todo_reset_event_tasks WHERE memory_id = '{copy}'"),
    )
    .await;
    assert!(reset_tasks.is_subset(&copy_tasks));

    let copy_text: String = sqlx::query_scalar(&format!(
        "SELECT text FROM memory_task_items WHERE memory_id = '{copy}' AND position = 0"
    ))
    .fetch_one(b.pool())
    .await
    .unwrap();
    let original_state: String =
        sqlx::query_scalar("SELECT state FROM memory_task_items WHERE id = 'task-a'")
            .fetch_one(b.pool())
            .await
            .unwrap();
    assert_eq!(copy_text, "Buy oat milk");
    assert_eq!(original_state, "completed");
}

#[tokio::test]
async fn the_copy_reaches_the_other_device_as_a_new_memory_with_its_own_history() {
    let (a, b) = todo_pair().await;
    let found = only_conflict(&b).await;
    let resolution = resolved(&b, &found, Choice::Both).await;
    let copy = resolution.copy_memory_id.unwrap();

    let report = pull_between(&a, &b).await.unwrap();

    assert_eq!(report.inserted, 1);
    assert_eq!(a.open_conflicts().await, 0);
    assert_eq!(
        ids(
            &a,
            &format!("SELECT id FROM memory_task_items WHERE memory_id = '{copy}'")
        )
        .await,
        ids(
            &b,
            &format!("SELECT id FROM memory_task_items WHERE memory_id = '{copy}'")
        )
        .await
    );
    assert_eq!(
        a.aggregate_bytes(&copy).await,
        b.aggregate_bytes(&copy).await
    );
    assert_eq!(
        a.aggregate_bytes("todo-1").await,
        b.aggregate_bytes("todo-1").await
    );
}

#[tokio::test]
async fn the_preview_shows_a_summary_of_each_branch_and_the_devices() {
    let (_a, b) = todo_pair().await;
    let found = only_conflict(&b).await;

    let preview = preview_plain(b.pool(), &b.id, &found.conflict_id)
        .await
        .unwrap();

    assert_eq!(preview.entry.memory_id.as_deref(), Some("todo-1"));
    assert!(!preview.entry.protected);
    assert_eq!(preview.mine.meta.device, "This device");
    assert_eq!(preview.theirs.meta.device, "Another device");
    let mine = preview.mine.summary.unwrap();
    let theirs = preview.theirs.summary.unwrap();
    assert_eq!(mine.tasks_total, 2);
    assert_eq!(mine.tasks_done, 2);
    assert_eq!(theirs.tasks_done, 1);
    assert_eq!(theirs.title.as_deref(), Some("Chores"));
}

#[tokio::test]
async fn a_space_or_tag_conflict_cannot_be_kept_as_two_copies() {
    let (a, b) = shared_pair().await;
    a.exec("INSERT INTO tag_meta (tag_name, color, tag_key) VALUES ('tag-x', '#111111', 'tag-x')")
        .await;
    settle(&a, &b).await;
    a.exec("UPDATE tag_meta SET color = '#aaaaaa' WHERE tag_name = 'tag-x'")
        .await;
    b.exec("UPDATE tag_meta SET color = '#bbbbbb' WHERE tag_name = 'tag-x'")
        .await;
    exchange_both_ways(&a, &b).await;
    let found = only_conflict(&b).await;

    let refused = crate::sync::resolution::resolve_plain(
        b.pool(),
        &b.id,
        Pick {
            conflict_id: &found.conflict_id,
            expected_local: &found.local_version_id,
            expected_remote: &found.remote_version_id,
            choice: Choice::Both,
        },
    )
    .await;
    assert!(refused.is_err());

    resolved(&b, &found, Choice::Theirs).await;
    let color: String = sqlx::query_scalar("SELECT color FROM tag_meta WHERE tag_name = 'tag-x'")
        .fetch_one(b.pool())
        .await
        .unwrap();
    assert_eq!(color, "#aaaaaa");
}
