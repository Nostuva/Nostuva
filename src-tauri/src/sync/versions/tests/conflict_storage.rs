use super::node::{apply_bundle, memory, Node};
use crate::sync::capture::ReceiveTransaction;
use crate::sync::versions::{
    conflict, ensure_current, open_conflicts, record_resolution, Received, VersionError,
};

async fn conflicting_pair() -> (Node, Node, String) {
    let alpha = Node::with_note("alpha", "base").await;
    let beta = Node::new("beta").await;
    let m1 = memory("m1");
    beta.pull_head(&alpha, &m1).await;
    alpha.set_body("m1", "alpha edit").await;
    beta.set_body("m1", "beta edit").await;
    alpha.commit().await;
    beta.commit().await;
    let Received::Conflict { conflict_id } = beta.pull_head(&alpha, &m1).await else {
        panic!("expected a conflict");
    };
    (alpha, beta, conflict_id)
}

#[tokio::test]
async fn a_local_edit_while_the_conflict_is_open_moves_the_local_branch_forward() {
    let (alpha, beta, conflict_id) = conflicting_pair().await;
    let m1 = memory("m1");
    let shown_local = beta.head_id(&m1).await;
    let remote = alpha.head_id(&m1).await;

    beta.set_body("m1", "beta edited again").await;
    beta.commit().await;

    let mut conn = beta.pool.acquire().await.unwrap();
    let refreshed = conflict(&mut conn, &conflict_id).await.unwrap().unwrap();
    assert_eq!(refreshed.local_version_id, beta.head_id(&m1).await);
    assert_eq!(refreshed.remote_version_id, remote);
    assert_eq!(open_conflicts(&mut conn).await.unwrap().len(), 1);
    assert!(matches!(
        ensure_current(&mut conn, &conflict_id, &shown_local, &remote).await,
        Err(VersionError::StaleConflict { .. })
    ));
}

#[tokio::test]
async fn a_stale_choice_is_rejected_without_changing_anything() {
    let (alpha, beta, conflict_id) = conflicting_pair().await;
    let m1 = memory("m1");
    let shown_local = beta.head_id(&m1).await;
    let remote = alpha.head_id(&m1).await;
    beta.set_body("m1", "later edit").await;

    let mut conn = beta.pool.acquire().await.unwrap();
    let outcome = record_resolution(
        &mut conn,
        &beta.id,
        &conflict_id,
        &shown_local,
        &remote,
        None,
    )
    .await;
    drop(conn);

    assert!(matches!(outcome, Err(VersionError::StaleConflict { .. })));
    assert_eq!(beta.body("m1").await.as_deref(), Some("later edit"));
    assert_eq!(
        open_conflicts(&mut beta.pool.acquire().await.unwrap())
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(!beta.head(&m1).await.unwrap().tombstone);
}

#[tokio::test]
async fn the_remote_branch_advancing_updates_the_same_conflict() {
    let (alpha, beta, conflict_id) = conflicting_pair().await;
    let m1 = memory("m1");
    alpha.set_body("m1", "alpha edit two").await;
    alpha.commit().await;

    let received = beta.pull_head(&alpha, &m1).await;

    assert_eq!(
        received,
        Received::Conflict {
            conflict_id: conflict_id.clone()
        }
    );
    let mut conn = beta.pool.acquire().await.unwrap();
    let stored = open_conflicts(&mut conn).await.unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].remote_version_id, alpha.head_id(&m1).await);
}

#[tokio::test]
async fn an_older_version_of_the_known_remote_branch_does_not_open_another_conflict() {
    let alpha = Node::with_note("alpha", "base").await;
    let beta = Node::new("beta").await;
    let m1 = memory("m1");
    beta.pull_head(&alpha, &m1).await;
    alpha.set_body("m1", "alpha edit one").await;
    alpha.commit().await;
    let older = alpha.bundle(&m1).await;
    alpha.set_body("m1", "alpha edit two").await;
    alpha.commit().await;
    beta.set_body("m1", "beta edit").await;
    beta.commit().await;
    let Received::Conflict { conflict_id } = beta.pull_head(&alpha, &m1).await else {
        panic!("expected a conflict");
    };

    let received = beta.receive(&alpha.id, &older).await.unwrap();

    assert_eq!(received, Received::Conflict { conflict_id });
    let mut conn = beta.pool.acquire().await.unwrap();
    let stored = open_conflicts(&mut conn).await.unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].remote_version_id, alpha.head_id(&m1).await);
}

#[tokio::test]
async fn a_second_peer_with_its_own_branch_opens_a_second_conflict_that_outlives_the_first() {
    let alpha = Node::with_note("alpha", "base").await;
    let beta = Node::new("beta").await;
    let gamma = Node::new("gamma").await;
    let m1 = memory("m1");
    beta.pull_head(&alpha, &m1).await;
    gamma.pull_head(&alpha, &m1).await;
    for (node, body) in [
        (&alpha, "alpha edit"),
        (&beta, "beta edit"),
        (&gamma, "gamma edit"),
    ] {
        node.set_body("m1", body).await;
        node.commit().await;
    }
    let Received::Conflict { conflict_id: first } = beta.pull_head(&alpha, &m1).await else {
        panic!("expected a conflict with alpha");
    };
    let Received::Conflict {
        conflict_id: second,
    } = beta.pull_head(&gamma, &m1).await
    else {
        panic!("expected a conflict with gamma");
    };
    assert_ne!(first, second);
    assert_eq!(
        open_conflicts(&mut beta.pool.acquire().await.unwrap())
            .await
            .unwrap()
            .len(),
        2
    );

    let local = beta.head_id(&m1).await;
    let alpha_branch = alpha.head_id(&m1).await;
    let payload = beta.bundle(&m1).await.payload;
    let mut conn = beta.pool.acquire().await.unwrap();
    let resolution = record_resolution(
        &mut conn,
        &beta.id,
        &first,
        &local,
        &alpha_branch,
        payload.as_deref(),
    )
    .await
    .unwrap();

    let remaining = open_conflicts(&mut conn).await.unwrap();
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].conflict_id, second);
    assert_eq!(remaining[0].local_version_id, resolution);
}

#[tokio::test]
async fn keeping_mine_resolves_the_conflict_and_propagates_to_a_third_peer() {
    let (alpha, beta, conflict_id) = conflicting_pair().await;
    let m1 = memory("m1");
    let gamma = Node::new("gamma").await;
    gamma.pull_head(&alpha, &m1).await;
    let alpha_branch = alpha.bundle(&m1).await;
    let beta_branch = beta.bundle(&m1).await;
    let shown_local = beta_branch.header.version_id.clone();
    let shown_remote = alpha_branch.header.version_id.clone();

    let mut conn = beta.pool.acquire().await.unwrap();
    let resolution = record_resolution(
        &mut conn,
        &beta.id,
        &conflict_id,
        &shown_local,
        &shown_remote,
        beta_branch.payload.as_deref(),
    )
    .await
    .unwrap();
    drop(conn);

    let resolved = beta.head(&m1).await.unwrap();
    assert_eq!(resolved.version_id, resolution);
    assert_eq!(resolved.parents.len(), 2);
    assert!(open_conflicts(&mut beta.pool.acquire().await.unwrap())
        .await
        .unwrap()
        .is_empty());
    let stored = conflict(&mut beta.pool.acquire().await.unwrap(), &conflict_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.resolved_by.as_deref(), Some(resolution.as_str()));
    assert_eq!(beta.body("m1").await.as_deref(), Some("beta edit"));

    let resolution_bundle = beta.bundle(&m1).await;
    assert_eq!(
        alpha.receive(&beta.id, &resolution_bundle).await.unwrap(),
        Received::FastForwarded
    );
    assert_eq!(alpha.body("m1").await.as_deref(), Some("beta edit"));
    assert_eq!(
        gamma.receive(&beta.id, &resolution_bundle).await.unwrap(),
        Received::FastForwarded
    );
    assert_eq!(
        gamma.receive(&alpha.id, &alpha_branch).await.unwrap(),
        Received::AlreadyKnown
    );
    assert_eq!(
        gamma.receive(&beta.id, &beta_branch).await.unwrap(),
        Received::RemoteIsBehind
    );
    assert!(open_conflicts(&mut gamma.pool.acquire().await.unwrap())
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn the_peer_that_already_holds_both_branches_resolves_when_the_resolution_arrives() {
    let (alpha, beta, conflict_id) = conflicting_pair().await;
    let m1 = memory("m1");
    let beta_branch = beta.bundle(&m1).await;
    alpha.receive(&beta.id, &beta_branch).await.unwrap();
    assert_eq!(
        open_conflicts(&mut alpha.pool.acquire().await.unwrap())
            .await
            .unwrap()
            .len(),
        1
    );

    let alpha_conflict = open_conflicts(&mut alpha.pool.acquire().await.unwrap())
        .await
        .unwrap()
        .remove(0);
    let mut conn = beta.pool.acquire().await.unwrap();
    let local = beta.head_id(&m1).await;
    let remote = alpha.head_id(&m1).await;
    record_resolution(
        &mut conn,
        &beta.id,
        &conflict_id,
        &local,
        &remote,
        beta_branch.payload.as_deref(),
    )
    .await
    .unwrap();
    drop(conn);

    let received = alpha.pull_head(&beta, &m1).await;

    assert_eq!(received, Received::FastForwarded);
    let after = conflict(
        &mut alpha.pool.acquire().await.unwrap(),
        &alpha_conflict.conflict_id,
    )
    .await
    .unwrap()
    .unwrap();
    assert!(!after.is_open());
    assert_eq!(alpha.body("m1").await.as_deref(), Some("beta edit"));
}

#[tokio::test]
async fn keeping_theirs_applies_the_remote_content_and_resolves() {
    let (alpha, beta, conflict_id) = conflicting_pair().await;
    let m1 = memory("m1");
    let remote_branch = alpha.bundle(&m1).await;
    let local = beta.head_id(&m1).await;

    let mut tx = ReceiveTransaction::begin(&beta.pool, &[m1.clone()])
        .await
        .unwrap();
    apply_bundle(tx.connection(), &remote_branch).await;
    record_resolution(
        tx.connection(),
        &beta.id,
        &conflict_id,
        &local,
        &remote_branch.header.version_id,
        remote_branch.payload.as_deref(),
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();

    assert_eq!(beta.body("m1").await.as_deref(), Some("alpha edit"));
    assert!(beta.dirty().await.is_empty());
    assert!(beta.commit().await.created.is_empty());
    assert!(open_conflicts(&mut beta.pool.acquire().await.unwrap())
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn deleting_locally_after_a_remote_delete_resolves_the_conflict_by_convergence() {
    let alpha = Node::with_note("alpha", "base").await;
    let beta = Node::new("beta").await;
    let m1 = memory("m1");
    beta.pull_head(&alpha, &m1).await;
    alpha.set_body("m1", "edited").await;
    beta.exec("DELETE FROM memories WHERE id = 'm1'").await;
    alpha.commit().await;
    beta.commit().await;
    let Received::Conflict { conflict_id } = alpha.pull_head(&beta, &m1).await else {
        panic!("expected a conflict");
    };

    alpha.exec("DELETE FROM memories WHERE id = 'm1'").await;
    alpha.commit().await;

    let mut conn = alpha.pool.acquire().await.unwrap();
    let settled = conflict(&mut conn, &conflict_id).await.unwrap().unwrap();
    assert!(!settled.is_open());
    let head = alpha.head(&m1).await.unwrap();
    assert!(head.tombstone);
    assert_eq!(head.parents.len(), 2);
    assert_eq!(settled.resolved_by, Some(head.version_id));
}
