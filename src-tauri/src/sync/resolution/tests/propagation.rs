use super::fixture::*;
use crate::sync::exchange::tests::fixture::{pull_between, Peer};
use crate::sync::resolution::Choice;

#[tokio::test]
async fn a_third_peer_that_only_held_one_branch_fast_forwards_to_the_resolution() {
    let (a, b) = pair_with_both_edits().await;
    let c = Peer::new("device-c").await;
    pull_between(&c, &a).await.unwrap();
    assert_eq!(c.body("shared").await.as_deref(), Some("edited on a"));
    let found = only_conflict(&b).await;
    resolved(&b, &found, Choice::Mine).await;

    let from_b = pull_between(&c, &b).await.unwrap();
    assert_eq!(from_b.conflicts, 0);
    assert_eq!(from_b.fast_forwarded, 1);
    let from_a = pull_between(&c, &a).await.unwrap();
    assert_eq!(from_a.conflicts, 0);

    assert_eq!(c.open_conflicts().await, 0);
    assert_eq!(c.body("shared").await.as_deref(), Some("edited on b"));
}

#[tokio::test]
async fn a_third_peer_that_met_the_stale_branch_after_the_resolution_does_not_open_a_conflict() {
    let (a, b) = pair_with_both_edits().await;
    let c = Peer::new("device-c").await;
    let found = only_conflict(&b).await;
    resolved(&b, &found, Choice::Theirs).await;

    pull_between(&c, &b).await.unwrap();
    let late = pull_between(&c, &a).await.unwrap();

    assert_eq!(late.conflicts, 0);
    assert_eq!(c.open_conflicts().await, 0);
    assert_eq!(c.body("shared").await.as_deref(), Some("edited on a"));
}

#[tokio::test]
async fn a_third_peer_that_already_holds_both_branches_resolves_its_conflict_from_the_resolution() {
    let (a, b) = pair_with_both_edits().await;
    let c = Peer::new("device-c").await;
    pull_between(&c, &a).await.unwrap();
    pull_between(&c, &b).await.unwrap();
    assert_eq!(c.open_conflicts().await, 1);
    let found = only_conflict(&b).await;
    let resolution = resolved(&b, &found, Choice::Both).await;

    pull_between(&c, &b).await.unwrap();

    assert_eq!(c.open_conflicts().await, 0);
    assert_eq!(
        head_of(&c, "shared").await.version_id,
        resolution.resolution_version_id
    );
    let copy_id = resolution.copy_memory_id.unwrap();
    assert!(exists(&c, &copy_id).await);
}

#[tokio::test]
async fn syncing_every_pair_again_after_a_resolution_finds_no_conflict_anywhere() {
    let (a, b) = pair_with_both_edits().await;
    let c = Peer::new("device-c").await;
    let found = only_conflict(&b).await;
    resolved(&b, &found, Choice::Mine).await;

    for _ in 0..2 {
        for (puller, provider) in [(&a, &b), (&c, &a), (&c, &b), (&a, &c), (&b, &c), (&b, &a)] {
            pull_between(puller, provider).await.unwrap();
        }
    }

    for peer in [&a, &b, &c] {
        assert_eq!(peer.open_conflicts().await, 0);
        assert_eq!(peer.body("shared").await.as_deref(), Some("edited on b"));
    }
}
