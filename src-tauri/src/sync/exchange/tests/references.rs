use super::fixture::*;
use crate::sync::exchange::{repair_pending_references, FaultPoint};

async fn linked_pair() -> Peer {
    let sender = Peer::new("device-a").await;
    sender.add_note("a-first", "First", "links forward").await;
    sender
        .add_note("z-late", "Late", "arrives after its referrer")
        .await;
    sender
        .exec(
            "INSERT INTO memory_links (id, source_memory_id, target_memory_id, link_type)
             VALUES ('link-1', 'a-first', 'z-late', 'related')",
        )
        .await;
    sender
}

#[tokio::test]
async fn a_link_to_a_memory_that_arrives_later_in_the_same_run_is_completed() {
    let sender = linked_pair().await;
    let receiver = Peer::new("device-b").await;

    let report = pull_between(&receiver, &sender).await.unwrap();

    assert!(report.is_complete(), "{:?}", report.rejected);
    assert_eq!(receiver.count("SELECT COUNT(*) FROM memory_links").await, 1);
    assert_eq!(
        receiver
            .count("SELECT COUNT(*) FROM sync_pending_references")
            .await,
        0
    );
}

#[tokio::test]
async fn an_unfinished_link_survives_a_kill_and_is_completed_by_the_next_run() {
    let sender = linked_pair().await;
    let mut receiver = Peer::new("device-b").await;
    receiver.with_faults(FailAt::arm(FaultPoint::AfterAck));

    assert!(pull_between(&receiver, &sender).await.is_err());
    receiver.restart().await;
    assert_eq!(receiver.count("SELECT COUNT(*) FROM memories").await, 2);
    assert_eq!(receiver.count("SELECT COUNT(*) FROM memory_links").await, 0);
    assert_eq!(
        receiver
            .count("SELECT COUNT(*) FROM sync_pending_references")
            .await,
        1
    );

    receiver.without_faults();
    let resumed = pull_between(&receiver, &sender).await.unwrap();

    assert_eq!(resumed.requested_versions, 0);
    assert_eq!(receiver.count("SELECT COUNT(*) FROM memory_links").await, 1);
    assert_eq!(
        receiver
            .count("SELECT COUNT(*) FROM sync_pending_references")
            .await,
        0
    );
}

#[tokio::test]
async fn repair_leaves_a_reference_alone_while_its_target_is_still_missing() {
    let receiver = Peer::new("device-b").await;
    receiver.add_note("a-first", "First", "waiting").await;
    receiver
        .exec(
            "INSERT INTO sync_pending_references (memory_id, version_id, missing_memories_json, missing_spaces_json)
             VALUES ('a-first', 'ffffffffffffffffffffffffffffffff', '[\"never-arrives\"]', '[]')",
        )
        .await;

    let repaired = repair_pending_references(&receiver.ctx).await.unwrap();

    assert_eq!(repaired, 0);
}
