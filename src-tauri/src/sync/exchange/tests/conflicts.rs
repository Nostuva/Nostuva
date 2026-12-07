use super::fixture::*;
use crate::sync::versions::{open_conflicts, record_resolution};

async fn two_peers_with_shared_note() -> (Peer, Peer) {
    let a = Peer::new("device-a").await;
    let b = Peer::new("device-b").await;
    a.add_note("shared", "Shared", "original").await;
    settle(&a, &b).await;
    assert_eq!(b.body("shared").await.as_deref(), Some("original"));
    (a, b)
}

#[tokio::test]
async fn offline_edits_on_both_sides_store_a_conflict_and_overwrite_nothing() {
    let (a, b) = two_peers_with_shared_note().await;
    a.set_body("shared", "edited on a").await;
    b.set_body("shared", "edited on b").await;

    let into_a = pull_between(&a, &b).await.unwrap();
    let into_b = pull_between(&b, &a).await.unwrap();

    assert_eq!(into_a.conflicts, 1);
    assert_eq!(into_b.conflicts, 1);
    assert_eq!(a.body("shared").await.as_deref(), Some("edited on a"));
    assert_eq!(b.body("shared").await.as_deref(), Some("edited on b"));
    assert_eq!(a.open_conflicts().await, 1);
    assert_eq!(b.open_conflicts().await, 1);
    assert_eq!(
        a.count("SELECT COUNT(*) FROM sync_version_payloads p JOIN sync_conflicts c ON c.remote_version_id = p.version_id").await,
        1,
        "the remote branch is kept for the user to choose"
    );
}

#[tokio::test]
async fn syncing_again_does_not_duplicate_or_resolve_a_conflict() {
    let (a, b) = two_peers_with_shared_note().await;
    a.set_body("shared", "edited on a").await;
    b.set_body("shared", "edited on b").await;
    settle(&a, &b).await;

    settle(&a, &b).await;

    assert_eq!(a.open_conflicts().await, 1);
    assert_eq!(b.open_conflicts().await, 1);
    assert_eq!(a.body("shared").await.as_deref(), Some("edited on a"));
}

#[tokio::test]
async fn the_same_edit_on_both_sides_converges_without_a_conflict() {
    let (a, b) = two_peers_with_shared_note().await;
    a.set_body("shared", "same text").await;
    b.set_body("shared", "same text").await;

    settle(&a, &b).await;

    assert_eq!(a.open_conflicts().await, 0);
    assert_eq!(b.open_conflicts().await, 0);
    assert_eq!(a.body("shared").await.as_deref(), Some("same text"));
}

#[tokio::test]
async fn an_edit_against_a_delete_is_a_conflict_and_the_edit_survives() {
    let (a, b) = two_peers_with_shared_note().await;
    a.exec("DELETE FROM memories WHERE id = 'shared'").await;
    b.set_body("shared", "edited while a deleted").await;

    let into_b = pull_between(&b, &a).await.unwrap();
    let into_a = pull_between(&a, &b).await.unwrap();

    assert_eq!(into_b.conflicts, 1);
    assert_eq!(into_a.conflicts, 1);
    assert_eq!(
        b.body("shared").await.as_deref(),
        Some("edited while a deleted")
    );
    assert_eq!(
        a.count("SELECT COUNT(*) FROM memories WHERE id = 'shared'")
            .await,
        0
    );
}

#[tokio::test]
async fn a_resolution_reaches_the_other_device_and_a_third_does_not_rediscover_the_conflict() {
    let (a, b) = two_peers_with_shared_note().await;
    let c = Peer::new("device-c").await;
    a.set_body("shared", "edited on a").await;
    b.set_body("shared", "edited on b").await;
    settle(&a, &b).await;

    let mut conn = a.pool().acquire().await.unwrap();
    let conflict = open_conflicts(&mut conn).await.unwrap().remove(0);
    let kept = a.aggregate_bytes("shared").await.unwrap();
    record_resolution(
        &mut conn,
        &a.id,
        &conflict.conflict_id,
        &conflict.local_version_id,
        &conflict.remote_version_id,
        Some(&kept),
    )
    .await
    .unwrap();
    drop(conn);

    let into_b = pull_between(&b, &a).await.unwrap();
    assert_eq!(into_b.fast_forwarded, 1);
    assert_eq!(b.body("shared").await.as_deref(), Some("edited on a"));
    assert_eq!(b.open_conflicts().await, 0);

    let into_c = pull_between(&c, &a).await.unwrap();
    assert_eq!(into_c.conflicts, 0);
    let from_b = pull_between(&c, &b).await.unwrap();
    assert_eq!(from_b.conflicts, 0);
    assert_eq!(c.open_conflicts().await, 0);
    assert_eq!(c.body("shared").await.as_deref(), Some("edited on a"));
}
