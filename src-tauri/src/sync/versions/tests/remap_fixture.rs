use std::collections::HashSet;

use super::node::{memory, Node, TODO_GRAPH};
use crate::aggregate::{read_memory_aggregate, MemoryAggregateV1};
use crate::sync::versions::{remap_memory_ids, Received};

async fn read(node: &Node, id: &str) -> MemoryAggregateV1 {
    let mut conn = node.pool.acquire().await.unwrap();
    read_memory_aggregate(&mut conn, id).await.unwrap().unwrap()
}

fn counter_ids() -> impl FnMut() -> String {
    let mut next = 0;
    move || {
        next += 1;
        format!("fresh-{next:03}")
    }
}

fn graph_ids(aggregate: &MemoryAggregateV1) -> HashSet<String> {
    let mut ids = HashSet::new();
    ids.insert(aggregate.memory.id.clone());
    ids.extend(aggregate.task_items.iter().map(|t| t.id.clone()));
    ids.extend(aggregate.signals.iter().map(|s| s.id.clone()));
    ids.extend(aggregate.outgoing_links.iter().map(|l| l.id.clone()));
    ids.extend(aggregate.counter_entries.iter().map(|e| e.id.clone()));
    ids.extend(aggregate.reset_events.iter().map(|e| e.id.clone()));
    for schedule in &aggregate.schedules {
        ids.insert(schedule.id.clone());
        ids.extend(schedule.days.iter().map(|d| d.id.clone()));
        ids.extend(schedule.occurrences.iter().map(|o| o.id.clone()));
    }
    ids
}

#[tokio::test]
async fn keep_both_copy_remaps_occurrence_task_and_schedule_references() {
    let node = Node::new("alpha").await;
    node.exec(TODO_GRAPH).await;
    node.exec(
        "INSERT INTO attachments (id, content_hash, mime_type, byte_size, storage_relpath)
           VALUES ('a1', 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa',
                   'text/plain', 1, 'a1');
         INSERT INTO memory_attachments (memory_id, attachment_id) VALUES ('todo-1', 'a1');",
    )
    .await;
    node.commit().await;
    let original = read(&node, "todo-1").await;
    assert_eq!(
        original.schedules[0].occurrences.len(),
        1,
        "only the occurrence reset history references ships"
    );

    let copy = remap_memory_ids(&original, "todo-copy", counter_ids());

    assert_eq!(copy.memory.id, "todo-copy");
    assert!(graph_ids(&original).is_disjoint(&graph_ids(&copy)));
    let schedule = &copy.schedules[0];
    let occurrence = &schedule.occurrences[0];
    let event = &copy.reset_events[0];
    assert_eq!(event.occurrence_id.as_deref(), Some(occurrence.id.as_str()));
    assert_eq!(event.schedule_id.as_deref(), Some(schedule.id.as_str()));
    let copied_tasks: HashSet<&str> = copy.task_items.iter().map(|t| t.id.as_str()).collect();
    assert!(event
        .tasks
        .iter()
        .all(|t| copied_tasks.contains(t.task_item_id.as_str())));
    assert!(schedule
        .targets
        .iter()
        .filter_map(|t| t.task_item_id.as_deref())
        .all(|id| copied_tasks.contains(id)));
    assert_ne!(original.reset_events[0].occurrence_id, event.occurrence_id);

    {
        let mut conn = node.pool.acquire().await.unwrap();
        crate::aggregate::apply_memory_aggregate(&mut conn, &copy)
            .await
            .unwrap();
    }
    let violations: Vec<(String,)> =
        sqlx::query_as("SELECT \"table\" FROM pragma_foreign_key_check")
            .fetch_all(&node.pool)
            .await
            .unwrap();
    assert!(violations.is_empty(), "{violations:?}");
    assert_eq!(node.count("attachments").await, 1);
    let copied_event_occurrence: String = sqlx::query_scalar(
        "SELECT occurrence_id FROM todo_reset_events WHERE memory_id = 'todo-copy'",
    )
    .fetch_one(&node.pool)
    .await
    .unwrap();
    let occurrence_owner: String =
        sqlx::query_scalar("SELECT memory_id FROM schedule_occurrences WHERE id = $1")
            .bind(&copied_event_occurrence)
            .fetch_one(&node.pool)
            .await
            .unwrap();
    assert_eq!(occurrence_owner, "todo-copy");
    assert_eq!(read(&node, "todo-1").await, original);
}

#[tokio::test]
async fn the_remapped_copy_is_a_new_resource_that_syncs_alongside_the_original() {
    let alpha = Node::new("alpha").await;
    alpha.exec(TODO_GRAPH).await;
    alpha.commit().await;
    let copy = remap_memory_ids(&read(&alpha, "todo-1").await, "todo-copy", counter_ids());
    {
        let mut conn = alpha.pool.acquire().await.unwrap();
        crate::aggregate::apply_memory_aggregate(&mut conn, &copy)
            .await
            .unwrap();
    }
    assert_eq!(alpha.dirty().await, vec!["memory:todo-copy".to_string()]);
    alpha.commit().await;
    let copy_head = alpha.head(&memory("todo-copy")).await.unwrap();
    assert!(copy_head.parents.is_empty());

    let beta = Node::new("beta").await;
    assert_eq!(
        beta.pull_head(&alpha, &memory("todo-1")).await,
        Received::Inserted
    );
    assert_eq!(
        beta.pull_head(&alpha, &memory("todo-copy")).await,
        Received::Inserted
    );

    assert_eq!(read(&beta, "todo-copy").await, copy);
    let rows: Vec<(String,)> = sqlx::query_as("SELECT \"table\" FROM pragma_foreign_key_check")
        .fetch_all(&beta.pool)
        .await
        .unwrap();
    assert!(rows.is_empty());
    assert!(beta.dirty().await.is_empty());
}
