use super::node::{memory, Node};
use crate::sync::capture::dirty_resources;
use crate::sync::versions::{commit_resource, open_conflicts, prune_payloads, Received};

#[tokio::test]
async fn versions_heads_conflicts_and_peer_state_survive_a_restart() {
    let alpha = Node::with_note("alpha", "base").await;
    let mut beta = Node::new("beta").await;
    let m1 = memory("m1");
    beta.pull_head(&alpha, &m1).await;
    alpha.set_body("m1", "alpha edit").await;
    beta.set_body("m1", "beta edit").await;
    alpha.commit().await;
    beta.commit().await;
    beta.pull_head(&alpha, &m1).await;
    let head_before = beta.head_id(&m1).await;
    let conflicts_before = open_conflicts(&mut beta.pool.acquire().await.unwrap())
        .await
        .unwrap();
    let versions_before = beta.memory_versions().await;

    beta.restart().await;

    assert_eq!(beta.head_id(&m1).await, head_before);
    assert_eq!(
        open_conflicts(&mut beta.pool.acquire().await.unwrap())
            .await
            .unwrap(),
        conflicts_before
    );
    assert_eq!(beta.memory_versions().await, versions_before);
    assert_eq!(beta.pull_head(&alpha, &m1).await, Received::AlreadyKnown);
    assert_eq!(beta.count("sync_conflicts").await, 1);

    beta.set_body("m1", "after restart").await;
    beta.commit().await;
    assert_eq!(beta.head(&m1).await.unwrap().dot, 2);
}

#[tokio::test]
async fn an_uncommitted_edit_is_still_dirty_after_a_restart_and_versions_afterwards() {
    let mut node = Node::with_note("alpha", "one").await;
    node.set_body("m1", "two").await;

    node.restart().await;

    assert_eq!(node.dirty().await, vec!["memory:m1".to_string()]);
    assert_eq!(node.commit().await.created.len(), 1);
    assert_eq!(node.head(&memory("m1")).await.unwrap().dot, 2);
}

#[tokio::test]
async fn a_rolled_back_commit_leaves_no_version_and_the_resource_dirty() {
    let node = Node::with_note("alpha", "one").await;
    node.set_body("m1", "two").await;

    let mut tx = node.pool.begin_with("BEGIN IMMEDIATE").await.unwrap();
    commit_resource(&mut tx, &node.id, &memory("m1"))
        .await
        .unwrap();
    tx.rollback().await.unwrap();

    assert_eq!(node.memory_versions().await, 1);
    assert_eq!(dirty_resources(&node.pool).await.unwrap().len(), 1);
    node.commit().await;
    assert_eq!(node.memory_versions().await, 2);
    assert!(node.dirty().await.is_empty());
}

#[tokio::test]
async fn duplicate_delivery_is_idempotent_across_restarts() {
    let alpha = Node::with_note("alpha", "first").await;
    let mut beta = Node::new("beta").await;
    let m1 = memory("m1");
    let bundle = alpha.bundle(&m1).await;

    assert_eq!(
        beta.receive(&alpha.id, &bundle).await.unwrap(),
        Received::Inserted
    );
    assert_eq!(
        beta.receive(&alpha.id, &bundle).await.unwrap(),
        Received::AlreadyKnown
    );
    beta.restart().await;
    assert_eq!(
        beta.receive(&alpha.id, &bundle).await.unwrap(),
        Received::AlreadyKnown
    );

    assert_eq!(beta.memory_versions().await, 1);
    assert_eq!(beta.count("sync_peer_heads").await, 1);
    assert!(beta.dirty().await.is_empty());
}

#[tokio::test]
async fn a_failed_receive_rolls_back_every_record_of_the_version() {
    let alpha = Node::with_note("alpha", "first").await;
    let beta = Node::new("beta").await;
    let m1 = memory("m1");
    let bundle = alpha.bundle(&m1).await;

    let mut tx = crate::sync::capture::ReceiveTransaction::begin(&beta.pool, &[m1.clone()])
        .await
        .unwrap();
    crate::sync::versions::accept_remote(tx.connection(), &beta.id, &alpha.id, &bundle)
        .await
        .unwrap();
    drop(tx);

    assert_eq!(beta.memory_versions().await, 0);
    assert!(beta.head(&m1).await.is_none());
    assert_eq!(beta.count("sync_peer_heads").await, 0);
    assert_eq!(
        beta.receive(&alpha.id, &bundle).await.unwrap(),
        Received::Inserted
    );
}

#[tokio::test]
async fn pruning_keeps_payloads_of_heads_and_open_conflicts_only() {
    let alpha = Node::with_note("alpha", "base").await;
    let beta = Node::new("beta").await;
    let m1 = memory("m1");
    beta.pull_head(&alpha, &m1).await;
    alpha.set_body("m1", "alpha edit").await;
    beta.set_body("m1", "beta edit one").await;
    alpha.commit().await;
    beta.commit().await;
    beta.set_body("m1", "beta edit two").await;
    beta.commit().await;
    beta.pull_head(&alpha, &m1).await;
    assert_eq!(beta.memory_payloads().await, 4);

    let removed = prune_payloads(&mut beta.pool.acquire().await.unwrap())
        .await
        .unwrap();

    assert_eq!(removed, 2);
    let live = open_conflicts(&mut beta.pool.acquire().await.unwrap())
        .await
        .unwrap();
    assert_eq!(live.len(), 1);
    assert!(beta.bundle(&m1).await.payload.is_some());
    assert!(beta
        .bundle_of(&live[0].remote_version_id)
        .await
        .payload
        .is_some());
    assert_eq!(beta.memory_payloads().await, 2);
    assert_eq!(beta.memory_versions().await, 4);
}

#[tokio::test]
async fn version_history_cannot_be_rewritten() {
    let node = Node::with_note("alpha", "one").await;
    node.set_body("m1", "two").await;
    node.commit().await;

    for statement in [
        "UPDATE sync_versions SET tombstone = 1",
        "UPDATE sync_versions SET resource_id = 'other'",
        "DELETE FROM sync_versions",
        "UPDATE sync_version_parents SET parent_version_id = version_id",
        "DELETE FROM sync_version_parents",
    ] {
        let outcome = sqlx::raw_sql(statement).execute(&node.pool).await;
        assert!(outcome.is_err(), "{statement} must be refused");
    }
    assert_eq!(node.memory_versions().await, 2);
    assert_eq!(node.count("sync_version_parents").await, 1);
}
