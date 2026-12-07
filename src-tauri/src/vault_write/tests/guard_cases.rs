use super::lab::{edited, memory_in, Lab};
use crate::vault_session::SessionError;
use crate::vault_write::{save_memory, MemoryDraft};

fn draft_for(lab: &Lab, aggregate: crate::aggregate::MemoryAggregateV1) -> MemoryDraft {
    let _ = lab;
    MemoryDraft {
        aggregate,
        new_files: Vec::new(),
        tag_spellings: Vec::new(),
    }
}

#[tokio::test]
async fn a_write_after_relock_is_refused_and_stores_nothing() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let id = lab.memory_id("note");
    let aggregate = edited("note", memory_in(&session, &id));
    let blobs_before = lab.blob_count().await;
    lab.sessions.release_all();

    let result = save_memory(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        Some(session.epoch),
        draft_for(&lab, aggregate),
    )
    .await;

    assert!(matches!(result, Err(SessionError::Locked)));
    assert_eq!(lab.blob_count().await, blobs_before);
}

#[tokio::test]
async fn a_write_with_the_epoch_of_an_earlier_unlock_is_stale() {
    let lab = Lab::protected().await;
    let first = lab.unlock().await;
    let aggregate = edited("note", memory_in(&first, &lab.memory_id("note")));
    lab.reopened().await;
    let blobs_before = lab.blob_count().await;

    let result = save_memory(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        Some(first.epoch),
        draft_for(&lab, aggregate),
    )
    .await;

    assert!(matches!(result, Err(SessionError::Stale)));
    assert_eq!(lab.blob_count().await, blobs_before);
}

#[tokio::test]
async fn work_that_started_before_a_relock_is_cancelled_before_it_commits() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let blobs_before = lab.blob_count().await;
    let prepared = super::lab::empty_prepared_with_blob(&lab, &session).await;
    lab.sessions.release_all();

    let result = super::lab::commit_after_relock(&lab, &session, prepared).await;

    assert!(matches!(result, Err(SessionError::Stale)));
    assert_eq!(lab.blob_count().await, blobs_before);
}

#[tokio::test]
async fn the_session_stays_current_across_writes_and_keeps_its_epoch() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let id = lab.memory_id("note");

    save_memory(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        Some(session.epoch),
        draft_for(&lab, edited("note", memory_in(&session, &id))),
    )
    .await
    .unwrap();

    assert!(lab.sessions.is_current(&lab.vault_id, session.epoch));
    assert!(lab.sessions.get(&lab.vault_id, Some(session.epoch)).is_ok());
}

#[tokio::test]
async fn two_writes_at_once_are_applied_one_after_the_other_without_a_conflict() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let id = lab.memory_id("note");
    let (first, second) = (
        edited("note", memory_in(&session, &id)),
        edited("link", memory_in(&session, &id)),
    );

    let ctx = lab.ctx();
    let (a, b) = tokio::join!(
        save_memory(
            &ctx,
            &lab.sessions,
            &lab.vault_id,
            None,
            draft_for(&lab, first)
        ),
        save_memory(
            &ctx,
            &lab.sessions,
            &lab.vault_id,
            None,
            draft_for(&lab, second)
        ),
    );
    a.unwrap();
    b.unwrap();

    let reopened = lab.reopened().await;
    let projected = reopened.projection.get(&id).unwrap();
    assert!(!projected.conflicted);
    let lineage = &projected.lineage;
    assert_eq!(lineage.versions.len(), 1);
    assert_eq!(lineage.versions[0].1.counter("test-device-a"), 3);
}
