use super::fixture::*;
use crate::sync::capture::{ResourceKind, ResourceRef};
use crate::sync::exchange::FaultPoint;
use crate::sync::versions::peer_heads;

async fn provider_knows_receiver_holds(provider: &Peer, receiver: &Peer, memory_id: &str) -> bool {
    let mut conn = provider.pool().acquire().await.unwrap();
    !peer_heads(
        &mut conn,
        &receiver.id,
        &ResourceRef::new(ResourceKind::Memory, memory_id),
    )
    .await
    .unwrap()
    .is_empty()
}

#[tokio::test]
async fn a_receiver_killed_before_commit_has_nothing_and_acknowledged_nothing() {
    let sender = Peer::new("device-a").await;
    let mut receiver = Peer::new("device-b").await;
    sender.seed_library("alpha", 4).await;
    let kill = FailAt::arm(FaultPoint::BeforeCommit);
    receiver.with_faults(kill.clone());

    let outcome = pull_between(&receiver, &sender).await;

    assert!(outcome.is_err());
    assert!(kill.fired());
    receiver.restart().await;
    assert_eq!(receiver.count("SELECT COUNT(*) FROM memories").await, 0);
    assert!(!provider_knows_receiver_holds(&sender, &receiver, "alpha-m0").await);

    receiver.without_faults();
    let resumed = pull_between(&receiver, &sender).await.unwrap();
    assert!(resumed.is_complete());
    assert_eq!(receiver.count("SELECT COUNT(*) FROM memories").await, 4);
    assert!(provider_knows_receiver_holds(&sender, &receiver, "alpha-m0").await);
}

#[tokio::test]
async fn a_receiver_killed_after_commit_keeps_the_data_and_acknowledges_on_resume() {
    let sender = Peer::new("device-a").await;
    let mut receiver = Peer::new("device-b").await;
    sender.add_note("note", "Note", "durable").await;
    let kill = FailAt::arm(FaultPoint::AfterCommit);
    receiver.with_faults(kill.clone());

    assert!(pull_between(&receiver, &sender).await.is_err());
    assert!(kill.fired());
    assert!(!provider_knows_receiver_holds(&sender, &receiver, "note").await);

    receiver.restart().await;
    assert_eq!(receiver.body("note").await.as_deref(), Some("durable"));

    receiver.without_faults();
    let resumed = pull_between(&receiver, &sender).await.unwrap();
    assert_eq!(resumed.requested_versions, 0);
    assert!(resumed.already_known >= 1);
    assert_eq!(resumed.inserted + resumed.fast_forwarded, 0);
    assert!(provider_knows_receiver_holds(&sender, &receiver, "note").await);
}

#[tokio::test]
async fn a_receiver_killed_mid_transfer_resumes_without_losing_or_duplicating_anything() {
    let sender = Peer::new("device-a").await;
    let mut receiver = Peer::new("device-b").await;
    sender
        .add_note("pictured", "Pictured", "has a big file")
        .await;
    let big: Vec<u8> = (0..2_000_000u32).map(|i| (i % 251) as u8).collect();
    let hash = sender.add_file("pictured", &big, true).await;
    sender.seed_library("alpha", 5).await;
    let kill = FailAt::arm(FaultPoint::ChunkReceived { total: 12 });
    receiver.with_faults(kill.clone());

    assert!(pull_between(&receiver, &sender).await.is_err());
    assert!(kill.fired());
    receiver.restart().await;
    assert!(
        receiver.file_bytes(&hash).is_none(),
        "a half-received file must not be published"
    );
    assert_eq!(
        receiver
            .count("SELECT COUNT(*) FROM memories WHERE id = 'pictured'")
            .await,
        0
    );

    receiver.without_faults();
    let resumed = pull_between(&receiver, &sender).await.unwrap();
    assert!(resumed.is_complete(), "{:?}", resumed.rejected);
    assert_eq!(receiver.file_bytes(&hash).as_deref(), Some(big.as_slice()));
    assert_eq!(receiver.count("SELECT COUNT(*) FROM memories").await, 6);
    assert_eq!(receiver.count("SELECT COUNT(*) FROM attachments").await, 1);
    assert_eq!(
        receiver
            .count("SELECT COUNT(*) FROM sync_versions WHERE resource_kind = 'memory'")
            .await,
        6
    );
}

#[tokio::test]
async fn files_published_before_a_kill_are_not_fetched_twice() {
    let sender = Peer::new("device-a").await;
    let mut receiver = Peer::new("device-b").await;
    sender.add_note("pictured", "Pictured", "file first").await;
    let hash = sender.add_file("pictured", b"small file", false).await;
    let kill = FailAt::arm(FaultPoint::BeforeCommit);
    receiver.with_faults(kill.clone());

    assert!(pull_between(&receiver, &sender).await.is_err());
    receiver.restart().await;
    assert!(receiver.file_bytes(&hash).is_some());
    assert_eq!(receiver.count("SELECT COUNT(*) FROM memories").await, 0);

    receiver.without_faults();
    let resumed = pull_between(&receiver, &sender).await.unwrap();
    assert_eq!(resumed.requested_files, 0);
    assert_eq!(receiver.count("SELECT COUNT(*) FROM memories").await, 1);
}

#[tokio::test]
async fn a_kill_after_the_ack_loses_nothing() {
    let sender = Peer::new("device-a").await;
    let mut receiver = Peer::new("device-b").await;
    sender.seed_library("alpha", 3).await;
    receiver.with_faults(FailAt::arm(FaultPoint::AfterAck));

    assert!(pull_between(&receiver, &sender).await.is_err());
    receiver.restart().await;
    receiver.without_faults();
    pull_between(&receiver, &sender).await.unwrap();
    assert_eq!(receiver.count("SELECT COUNT(*) FROM memories").await, 3);
    assert!(provider_knows_receiver_holds(&sender, &receiver, "alpha-m1").await);
}
