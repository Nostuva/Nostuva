use super::node::{memory, Node};
use crate::sync::versions::{floor, Received};

#[tokio::test]
async fn an_edit_after_restoring_a_copy_conflicts_with_what_a_peer_holds() {
    let mut alpha = Node::with_note("restore-alpha", "first").await;
    let beta = Node::new("restore-beta").await;
    let m1 = memory("m1");
    beta.pull_head(&alpha, &m1).await;
    let copy = alpha.safety_copy().await;
    alpha.set_body("m1", "second").await;
    alpha.commit().await;
    beta.pull_head(&alpha, &m1).await;
    beta.set_body("m1", "third").await;
    beta.commit().await;

    let carried = floor::after_restore(&alpha.pool, &alpha.id, 0).await.unwrap();
    assert_eq!(carried, 2);
    alpha.restore(copy).await;
    floor::store(&alpha.pool, carried).await.unwrap();
    floor::raise(alpha.id.as_str(), carried);
    alpha.set_body("m1", "edited after the restore").await;
    alpha.commit().await;

    let head = alpha.head(&m1).await.unwrap();
    assert_eq!(head.vector.counter(alpha.id.as_str()), 3);
    assert!(matches!(
        alpha.pull_head(&beta, &m1).await,
        Received::Conflict { .. }
    ));
    assert!(matches!(
        beta.pull_head(&alpha, &m1).await,
        Received::Conflict { .. }
    ));
}

#[tokio::test]
async fn the_floor_is_at_least_the_restore_time_for_sealed_counters() {
    let alpha = Node::with_note("restore-time-alpha", "first").await;
    let carried = floor::after_restore(&alpha.pool, &alpha.id, 1_765_000_000_000)
        .await
        .unwrap();
    assert_eq!(carried, 1_765_000_000_000);
}

#[tokio::test]
async fn a_clock_moved_back_between_two_restores_still_counts_above_protected_edits() {
    let alpha = Node::with_note("clock-back-alpha", "first").await;
    let first_restore_at = 1_800_000_000_000;
    let floor_after_first = floor::after_restore(&alpha.pool, &alpha.id, first_restore_at)
        .await
        .unwrap();
    floor::store(&alpha.pool, floor_after_first).await.unwrap();
    floor::raise(alpha.id.as_str(), floor_after_first);
    // Protected edits: their vectors are sealed, so only the issued mark remembers them.
    let mut sealed = crate::sync::versions::VersionVector::default();
    for _ in 0..3 {
        sealed = sealed.advanced(&alpha.id).0;
    }
    let mut conn = alpha.pool.acquire().await.unwrap();
    floor::persist_issued_for(&mut conn, alpha.id.as_str())
        .await
        .unwrap();
    drop(conn);
    floor::forget_in_memory(alpha.id.as_str());

    let clock_moved_back = first_restore_at - 60_000;
    let floor_after_second = floor::after_restore(&alpha.pool, &alpha.id, clock_moved_back)
        .await
        .unwrap();
    assert!(floor_after_second >= sealed.counter(alpha.id.as_str()));
}
