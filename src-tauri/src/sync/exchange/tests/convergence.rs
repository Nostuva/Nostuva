use super::fixture::*;
use crate::sync::versions::peer_heads;

async fn assert_same_library(a: &Peer, b: &Peer) {
    let ids = a.memory_ids().await;
    assert_eq!(ids, b.memory_ids().await);
    for id in ids {
        assert_eq!(
            a.aggregate_bytes(&id).await,
            b.aggregate_bytes(&id).await,
            "{id} differs"
        );
    }
    for table in [
        "spaces",
        "tag_meta",
        "memory_tags",
        "memory_removed_tags",
        "space_memories",
        "memory_links",
        "memory_task_items",
        "todo_meta",
    ] {
        assert_eq!(
            a.count(&format!("SELECT COUNT(*) FROM {table}")).await,
            b.count(&format!("SELECT COUNT(*) FROM {table}")).await,
            "{table} row counts differ"
        );
    }
}

#[tokio::test]
async fn a_seeded_library_converges_in_both_directions() {
    let a = Peer::new("device-a").await;
    let b = Peer::new("device-b").await;
    a.seed_library("alpha", 12).await;
    b.seed_library("beta", 9).await;

    let (into_a, into_b) = sync_both(&a, &b).await;
    assert!(into_a.is_complete(), "{:?}", into_a.rejected);
    assert!(into_b.is_complete(), "{:?}", into_b.rejected);
    settle(&a, &b).await;

    assert_eq!(a.memory_ids().await.len(), 21);
    assert_same_library(&a, &b).await;
    assert_eq!(a.open_conflicts().await, 0);
    assert_eq!(b.open_conflicts().await, 0);
}

#[tokio::test]
async fn a_second_run_asks_for_nothing_and_changes_nothing() {
    let a = Peer::new("device-a").await;
    let b = Peer::new("device-b").await;
    a.seed_library("alpha", 6).await;
    b.seed_library("beta", 4).await;
    settle(&a, &b).await;

    let (into_a, into_b) = sync_both(&a, &b).await;
    for report in [&into_a, &into_b] {
        assert_eq!(report.requested_versions, 0);
        assert_eq!(report.requested_files, 0);
        assert_eq!(report.requested_blobs, 0);
        assert_eq!(
            report.inserted + report.fast_forwarded + report.conflicts,
            0
        );
    }
}

#[tokio::test]
async fn only_the_changed_memory_travels_after_a_local_edit() {
    let a = Peer::new("device-a").await;
    let b = Peer::new("device-b").await;
    a.seed_library("alpha", 8).await;
    settle(&a, &b).await;

    a.set_body("alpha-m3", "edited on a").await;
    let into_b = pull_between(&b, &a).await.unwrap();

    assert_eq!(into_b.requested_versions, 1);
    assert_eq!(into_b.fast_forwarded, 1);
    assert_eq!(b.body("alpha-m3").await.as_deref(), Some("edited on a"));
    assert_eq!(b.open_conflicts().await, 0);
}

#[tokio::test]
async fn a_deletion_travels_as_a_tombstone_and_removes_the_memory() {
    let a = Peer::new("device-a").await;
    let b = Peer::new("device-b").await;
    a.seed_library("alpha", 3).await;
    settle(&a, &b).await;
    assert!(b.body("alpha-m2").await.is_some());

    a.exec("DELETE FROM memories WHERE id = 'alpha-m2'").await;
    let into_b = pull_between(&b, &a).await.unwrap();

    assert_eq!(into_b.deleted_memories, vec!["alpha-m2".to_string()]);
    assert_eq!(
        b.count("SELECT COUNT(*) FROM memories WHERE id = 'alpha-m2'")
            .await,
        0
    );
    assert_eq!(b.count("SELECT COUNT(*) FROM sync_tombstones").await, 0);
    let third = pull_between(&a, &b).await.unwrap();
    assert_eq!(third.inserted + third.fast_forwarded + third.conflicts, 0);
}

#[tokio::test]
async fn acknowledgements_record_what_the_receiver_holds() {
    let a = Peer::new("device-a").await;
    let b = Peer::new("device-b").await;
    a.seed_library("alpha", 2).await;

    let into_b = pull_between(&b, &a).await.unwrap();
    assert!(into_b.acked >= 3);

    let mut conn = a.pool().acquire().await.unwrap();
    let held = peer_heads(
        &mut conn,
        &b.id,
        &crate::sync::capture::ResourceRef::new(
            crate::sync::capture::ResourceKind::Memory,
            "alpha-m0",
        ),
    )
    .await
    .unwrap();
    assert_eq!(held.len(), 1);
}

#[tokio::test]
async fn pages_are_bounded_and_a_large_library_still_converges() {
    let a = Peer::new("device-a").await;
    let b = Peer::new("device-b").await;
    a.seed_library("alpha", 700).await;

    let into_b = pull_between(&b, &a).await.unwrap();
    assert!(into_b.is_complete(), "{:?}", into_b.rejected);
    assert_eq!(b.memory_ids().await.len(), 700);
    assert_same_library(&a, &b).await;
}

#[tokio::test]
async fn a_space_with_a_taken_slug_is_kept_under_a_new_slug() {
    let a = Peer::new("device-a").await;
    let b = Peer::new("device-b").await;
    a.exec(
        "INSERT INTO spaces (id, name, slug, query_string, created_at, updated_at)
            VALUES ('space-on-a', 'Work', 'work', '', 1, 1)",
    )
    .await;
    b.exec(
        "INSERT INTO spaces (id, name, slug, query_string, created_at, updated_at)
            VALUES ('space-on-b', 'Work', 'work', '', 1, 1)",
    )
    .await;

    settle(&a, &b).await;

    assert_eq!(a.count("SELECT COUNT(*) FROM spaces").await, 2);
    assert_eq!(b.count("SELECT COUNT(*) FROM spaces").await, 2);
    assert_eq!(a.count("SELECT COUNT(DISTINCT slug) FROM spaces").await, 2);
}
