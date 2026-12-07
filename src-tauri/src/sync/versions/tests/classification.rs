use super::node::{memory, Node};
use crate::sync::versions::{open_conflicts, ConflictReason, Received};

#[tokio::test]
async fn absent_resource_is_inserted_and_does_not_echo_back() {
    let origin = Node::with_note("alpha", "first").await;
    let receiver = Node::new("beta").await;
    let m1 = memory("m1");

    let received = receiver.pull_head(&origin, &m1).await;

    assert_eq!(received, Received::Inserted);
    assert_eq!(receiver.body("m1").await.as_deref(), Some("first"));
    assert_eq!(receiver.head_id(&m1).await, origin.head_id(&m1).await);
    assert_eq!(receiver.dirty().await, Vec::<String>::new());
    assert!(receiver.commit().await.created.is_empty());
}

#[tokio::test]
async fn descendant_fast_forwards_without_merging_fields() {
    let origin = Node::with_note("alpha", "first").await;
    let receiver = Node::new("beta").await;
    let m1 = memory("m1");
    receiver.pull_head(&origin, &m1).await;

    origin.set_body("m1", "second").await;
    origin.commit().await;
    let received = receiver.pull_head(&origin, &m1).await;

    assert_eq!(received, Received::FastForwarded);
    assert_eq!(receiver.body("m1").await.as_deref(), Some("second"));
    assert_eq!(receiver.head_id(&m1).await, origin.head_id(&m1).await);
    assert!(open_conflicts(&mut receiver.pool.acquire().await.unwrap())
        .await
        .unwrap()
        .is_empty());
    assert!(receiver.dirty().await.is_empty());
}

#[tokio::test]
async fn ancestor_arriving_late_changes_nothing() {
    let origin = Node::with_note("alpha", "first").await;
    let receiver = Node::new("beta").await;
    let m1 = memory("m1");
    let first = origin.bundle(&m1).await;
    origin.set_body("m1", "second").await;
    origin.commit().await;
    receiver.pull_head(&origin, &m1).await;

    let received = receiver.receive(&origin.id, &first).await.unwrap();

    assert_eq!(received, Received::RemoteIsBehind);
    assert_eq!(receiver.body("m1").await.as_deref(), Some("second"));
    assert_eq!(receiver.head_id(&m1).await, origin.head_id(&m1).await);
}

#[tokio::test]
async fn a_version_delivered_twice_is_already_known_and_leaves_local_edits_alone() {
    let origin = Node::with_note("alpha", "first").await;
    let receiver = Node::new("beta").await;
    let m1 = memory("m1");
    let first = origin.bundle(&m1).await;
    receiver.receive(&origin.id, &first).await.unwrap();
    receiver.set_body("m1", "receiver edit").await;
    receiver.commit().await;

    let received = receiver.receive(&origin.id, &first).await.unwrap();

    assert_eq!(received, Received::AlreadyKnown);
    assert_eq!(receiver.body("m1").await.as_deref(), Some("receiver edit"));
}

#[tokio::test]
async fn concurrent_edits_are_stored_as_a_conflict_and_never_overwrite() {
    let alpha = Node::with_note("alpha", "base").await;
    let beta = Node::new("beta").await;
    let m1 = memory("m1");
    beta.pull_head(&alpha, &m1).await;

    alpha.set_body("m1", "alpha edit").await;
    beta.set_body("m1", "beta edit").await;
    alpha.commit().await;
    beta.commit().await;
    let alpha_head = alpha.head(&m1).await.unwrap();
    let beta_head = beta.head(&m1).await.unwrap();
    assert_ne!(alpha_head.version_id, beta_head.version_id);

    let received = beta.pull_head(&alpha, &m1).await;
    let Received::Conflict { conflict_id } = received else {
        panic!("expected a conflict, got {received:?}");
    };

    assert_eq!(beta.body("m1").await.as_deref(), Some("beta edit"));
    assert_eq!(beta.head_id(&m1).await, beta_head.version_id);
    let mut conn = beta.pool.acquire().await.unwrap();
    let stored = open_conflicts(&mut conn).await.unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].conflict_id, conflict_id);
    assert_eq!(stored[0].local_version_id, beta_head.version_id);
    assert_eq!(stored[0].remote_version_id, alpha_head.version_id);
    assert_eq!(stored[0].reason, ConflictReason::BothChanged);
    assert_eq!(stored[0].peer, alpha.id);
    let remote_payload = crate::sync::versions::load_payload(&mut conn, &alpha_head.version_id)
        .await
        .unwrap();
    assert_eq!(remote_payload, alpha.bundle(&m1).await.payload);
}

#[tokio::test]
async fn identical_concurrent_edits_converge_without_a_conflict() {
    let alpha = Node::with_note("alpha", "base").await;
    let beta = Node::new("beta").await;
    let m1 = memory("m1");
    beta.pull_head(&alpha, &m1).await;
    alpha.set_body("m1", "same").await;
    beta.set_body("m1", "same").await;
    alpha.commit().await;
    beta.commit().await;

    let received = beta.pull_head(&alpha, &m1).await;

    let Received::Converged { merge_version_id } = received else {
        panic!("expected convergence, got {received:?}");
    };
    assert_eq!(beta.head_id(&m1).await, merge_version_id);
    let merged = beta.head(&m1).await.unwrap();
    assert_eq!(merged.parents.len(), 2);
    assert!(open_conflicts(&mut beta.pool.acquire().await.unwrap())
        .await
        .unwrap()
        .is_empty());

    let back = alpha.pull_head(&beta, &m1).await;
    assert_eq!(back, Received::FastForwarded);
    assert_eq!(alpha.head_id(&m1).await, merge_version_id);
}

#[tokio::test]
async fn edit_against_hard_delete_conflicts_on_both_sides_and_keeps_the_survivor_deleted() {
    let alpha = Node::with_note("alpha", "base").await;
    let beta = Node::new("beta").await;
    let m1 = memory("m1");
    beta.pull_head(&alpha, &m1).await;

    alpha.set_body("m1", "edited").await;
    beta.exec("DELETE FROM memories WHERE id = 'm1'").await;
    alpha.commit().await;
    beta.commit().await;
    let deletion = beta.head(&m1).await.unwrap();
    assert!(deletion.tombstone);

    let at_alpha = alpha.pull_head(&beta, &m1).await;
    let at_beta = beta.pull_head(&alpha, &m1).await;

    assert!(matches!(at_alpha, Received::Conflict { .. }));
    assert!(matches!(at_beta, Received::Conflict { .. }));
    assert_eq!(alpha.body("m1").await.as_deref(), Some("edited"));
    assert_eq!(beta.body("m1").await, None);
    let alpha_conflicts = open_conflicts(&mut alpha.pool.acquire().await.unwrap())
        .await
        .unwrap();
    let beta_conflicts = open_conflicts(&mut beta.pool.acquire().await.unwrap())
        .await
        .unwrap();
    assert_eq!(alpha_conflicts[0].reason, ConflictReason::RemoteDeleted);
    assert_eq!(beta_conflicts[0].reason, ConflictReason::LocalDeleted);
}

#[tokio::test]
async fn edit_against_trash_is_a_content_conflict() {
    let alpha = Node::with_note("alpha", "base").await;
    let beta = Node::new("beta").await;
    let m1 = memory("m1");
    beta.pull_head(&alpha, &m1).await;
    alpha.set_body("m1", "edited").await;
    beta.exec("UPDATE memories SET deleted_at = 1700000099000 WHERE id = 'm1'")
        .await;
    alpha.commit().await;
    beta.commit().await;

    let received = alpha.pull_head(&beta, &m1).await;

    assert!(matches!(received, Received::Conflict { .. }));
    assert_eq!(alpha.body("m1").await.as_deref(), Some("edited"));
}

#[tokio::test]
async fn delete_against_delete_converges() {
    let alpha = Node::with_note("alpha", "base").await;
    let beta = Node::new("beta").await;
    let m1 = memory("m1");
    beta.pull_head(&alpha, &m1).await;
    alpha.exec("DELETE FROM memories WHERE id = 'm1'").await;
    beta.exec("DELETE FROM memories WHERE id = 'm1'").await;
    alpha.commit().await;
    beta.commit().await;

    let received = alpha.pull_head(&beta, &m1).await;

    assert!(matches!(received, Received::Converged { .. }));
    assert!(alpha.head(&m1).await.unwrap().tombstone);
    assert!(open_conflicts(&mut alpha.pool.acquire().await.unwrap())
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn one_sided_hard_delete_applies_and_settles_the_tombstone() {
    let alpha = Node::with_note("alpha", "base").await;
    let beta = Node::new("beta").await;
    let m1 = memory("m1");
    beta.pull_head(&alpha, &m1).await;
    alpha.exec("DELETE FROM memories WHERE id = 'm1'").await;
    alpha.commit().await;

    let received = beta.pull_head(&alpha, &m1).await;

    assert_eq!(received, Received::FastForwarded);
    assert_eq!(beta.body("m1").await, None);
    assert_eq!(alpha.count("sync_tombstones").await, 0);
    beta.commit().await;
    assert_eq!(beta.count("sync_tombstones").await, 0);
    assert!(beta.head(&m1).await.unwrap().tombstone);
}

#[tokio::test]
async fn recreating_a_deleted_id_descends_the_tombstone() {
    let alpha = Node::with_note("alpha", "base").await;
    let beta = Node::new("beta").await;
    let m1 = memory("m1");
    beta.pull_head(&alpha, &m1).await;
    alpha.exec("DELETE FROM memories WHERE id = 'm1'").await;
    alpha.commit().await;
    beta.pull_head(&alpha, &m1).await;

    beta.add_note("m1", "again").await;
    beta.commit().await;
    let received = alpha.pull_head(&beta, &m1).await;

    assert_eq!(received, Received::FastForwarded);
    assert_eq!(alpha.body("m1").await.as_deref(), Some("again"));
}

#[tokio::test]
async fn same_id_created_on_both_sides_without_history_conflicts() {
    let alpha = Node::with_note("alpha", "from alpha").await;
    let beta = Node::with_note("beta", "from beta").await;
    let m1 = memory("m1");

    let received = beta.pull_head(&alpha, &m1).await;

    assert!(matches!(received, Received::Conflict { .. }));
    assert_eq!(beta.body("m1").await.as_deref(), Some("from beta"));
}

#[tokio::test]
async fn same_id_created_on_both_sides_with_equal_content_converges() {
    let alpha = Node::with_note("alpha", "same").await;
    let beta = Node::with_note("beta", "same").await;

    let received = beta.pull_head(&alpha, &memory("m1")).await;

    assert!(matches!(received, Received::Converged { .. }));
}

#[tokio::test]
async fn edits_to_different_children_conflict_even_when_the_parent_row_is_untouched() {
    let alpha = Node::new("alpha").await;
    alpha.exec(super::node::TODO_GRAPH).await;
    alpha.commit().await;
    let beta = Node::new("beta").await;
    let todo = memory("todo-1");
    beta.pull_head(&alpha, &todo).await;

    alpha
        .exec("UPDATE memory_task_items SET text = 'alpha task' WHERE id = 'task-a'")
        .await;
    beta.exec("UPDATE memory_schedules SET custom_title = 'beta title' WHERE id = 'sched-reset'")
        .await;
    alpha.commit().await;
    beta.commit().await;

    let received = beta.pull_head(&alpha, &todo).await;

    assert!(matches!(received, Received::Conflict { .. }));
}

#[tokio::test]
async fn equal_vectors_from_a_restored_device_identity_are_concurrent() {
    let original = Node::with_note("alpha", "base").await;
    let restored = Node::with_note("alpha", "base but restored elsewhere").await;
    let m1 = memory("m1");
    let forked = restored.bundle(&m1).await;
    assert_eq!(
        forked.header.vector,
        original.head(&m1).await.unwrap().vector
    );

    let received = original.receive(&restored.id, &forked).await.unwrap();

    assert!(matches!(received, Received::Conflict { .. }));
}

#[tokio::test]
async fn the_system_tags_every_fresh_device_seeds_converge_on_first_contact() {
    let alpha = Node::new("alpha").await;
    let beta = Node::new("beta").await;
    let seeded: Vec<String> = sqlx::query_scalar("SELECT tag_name FROM tag_meta ORDER BY tag_name")
        .fetch_all(&alpha.pool)
        .await
        .unwrap();
    assert!(!seeded.is_empty());

    for name in &seeded {
        let tag = super::node::tag_ref(name);
        let received = beta.pull_head(&alpha, &tag).await;
        assert!(
            matches!(received, Received::Converged { .. }),
            "{name}: {received:?}"
        );
    }
    assert!(open_conflicts(&mut beta.pool.acquire().await.unwrap())
        .await
        .unwrap()
        .is_empty());
}
