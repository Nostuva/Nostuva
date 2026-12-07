use super::node::{memory, space_ref, tag_ref, Node};
use crate::sync::versions::{commit_resource, Committed, VersionVector};

#[tokio::test]
async fn first_commit_creates_one_root_version_per_resource() {
    let node = Node::new("alpha").await;
    node.add_note("m1", "hello").await;
    node.add_note("m2", "world").await;

    let report = node.commit().await;

    assert_eq!(report.created.len(), 2);
    let root = node.head(&memory("m1")).await.unwrap();
    assert!(root.parents.is_empty());
    assert_eq!(root.dot, 1);
    assert_eq!(root.origin, node.id);
    assert_eq!(
        root.vector,
        VersionVector::from_entries([("alpha".to_string(), 1)]).unwrap()
    );
    assert!(!root.tombstone);
    assert_eq!(node.dirty().await, Vec::<String>::new());
}

#[tokio::test]
async fn each_edit_is_a_new_immutable_version_with_the_previous_head_as_parent() {
    let node = Node::with_note("alpha", "one").await;
    let m1 = memory("m1");
    let first = node.head_id(&m1).await;

    node.set_body("m1", "two").await;
    node.commit().await;
    let second = node.head(&m1).await.unwrap();

    assert_ne!(second.version_id, first);
    assert_eq!(second.parents, vec![first]);
    assert_eq!(second.dot, 2);
    assert_eq!(node.memory_versions().await, 2);
}

#[tokio::test]
async fn re_export_without_an_edit_creates_no_version() {
    let node = Node::with_note("alpha", "one").await;
    let m1 = memory("m1");
    let head = node.head_id(&m1).await;

    node.exec("UPDATE memories SET body = body WHERE id = 'm1'")
        .await;
    assert_eq!(node.dirty().await, vec!["memory:m1".to_string()]);
    let report = node.commit().await;

    assert!(report.created.is_empty());
    assert_eq!(report.unchanged, vec![m1.clone()]);
    assert_eq!(node.head_id(&m1).await, head);
    assert_eq!(node.memory_versions().await, 1);
    assert!(node.dirty().await.is_empty());
}

#[tokio::test]
async fn scheduler_delivery_bookkeeping_does_not_create_versions() {
    let node = Node::new("alpha").await;
    node.exec(super::node::TODO_GRAPH).await;
    node.commit().await;
    let todo = memory("todo-1");
    let head = node.head_id(&todo).await;

    node.exec("UPDATE schedule_occurrences SET status = 'fired', attempts = 5, last_error = 'x', os_alarm_id = 7 WHERE id = 'occ-pending'")
        .await;
    assert_eq!(node.dirty().await, vec!["memory:todo-1".to_string()]);
    node.commit().await;

    assert_eq!(node.head_id(&todo).await, head);
}

#[tokio::test]
async fn a_change_undone_before_the_commit_creates_no_version() {
    let node = Node::with_note("alpha", "one").await;
    node.set_body("m1", "two").await;
    node.set_body("m1", "one").await;

    let report = node.commit().await;

    assert!(report.created.is_empty());
    assert_eq!(node.memory_versions().await, 1);
}

#[tokio::test]
async fn deleting_a_memory_creates_one_tombstone_version_and_settles_the_marker() {
    let node = Node::with_note("alpha", "one").await;
    let m1 = memory("m1");
    let before = node.head_id(&m1).await;

    node.exec("DELETE FROM memories WHERE id = 'm1'").await;
    assert_eq!(node.count("sync_tombstones").await, 1);
    node.commit().await;

    let tombstone = node.head(&m1).await.unwrap();
    assert!(tombstone.tombstone);
    assert_eq!(tombstone.content_hash, None);
    assert_eq!(tombstone.parents, vec![before]);
    assert_eq!(node.count("sync_tombstones").await, 0);
    assert_eq!(node.memory_payloads().await, 1);

    node.commit().await;
    assert_eq!(node.memory_versions().await, 2);
}

#[tokio::test]
async fn a_memory_created_and_deleted_before_any_commit_leaves_no_version() {
    let node = Node::new("alpha").await;
    node.add_note("m1", "short lived").await;
    node.exec("DELETE FROM memories WHERE id = 'm1'").await;

    let report = node.commit().await;

    assert!(report.created.is_empty());
    assert_eq!(node.memory_versions().await, 0);
    assert_eq!(node.count("sync_tombstones").await, 0);
    assert!(node.dirty().await.is_empty());
}

#[tokio::test]
async fn spaces_and_tags_are_versioned_like_memories() {
    let node = Node::new("alpha").await;
    node.exec("INSERT INTO spaces (id, name, slug) VALUES ('s1', 'Reading', 'reading')")
        .await;
    node.exec("INSERT INTO tag_meta (tag_name, color, tag_key) VALUES ('book', '#ff0000', 'book')")
        .await;

    node.commit().await;

    assert!(node.head(&space_ref("s1")).await.is_some());
    assert!(node.head(&tag_ref("book")).await.is_some());
    node.exec("UPDATE tag_meta SET color = '#00ff00' WHERE tag_name = 'book'")
        .await;
    node.commit().await;
    assert_eq!(node.head(&tag_ref("book")).await.unwrap().dot, 2);
}

#[tokio::test]
async fn space_and_tag_versions_travel_between_devices() {
    let alpha = Node::new("alpha").await;
    alpha
        .exec("INSERT INTO spaces (id, name, slug) VALUES ('s1', 'Reading', 'reading')")
        .await;
    alpha
        .exec("INSERT INTO tag_meta (tag_name, color, tag_key) VALUES ('book', '#ff0000', 'book')")
        .await;
    alpha.commit().await;
    let beta = Node::new("beta").await;

    beta.pull_head(&alpha, &space_ref("s1")).await;
    beta.pull_head(&alpha, &tag_ref("book")).await;

    let name: String = sqlx::query_scalar("SELECT name FROM spaces WHERE id = 's1'")
        .fetch_one(&beta.pool)
        .await
        .unwrap();
    assert_eq!(name, "Reading");
    let color: String = sqlx::query_scalar("SELECT color FROM tag_meta WHERE tag_name = 'book'")
        .fetch_one(&beta.pool)
        .await
        .unwrap();
    assert_eq!(color, "#ff0000");
    assert!(beta.dirty().await.is_empty());
}
