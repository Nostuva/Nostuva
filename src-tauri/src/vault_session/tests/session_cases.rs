use super::world::Fixture;
use crate::vault_session::{SessionEpoch, SessionError};

#[tokio::test]
async fn relock_removes_the_session_and_every_lookup_fails() {
    let fixture = Fixture::sealed().await;
    let session = fixture.unlock().await;
    let space_id = session.space_id().to_string();
    let media_id = session.projection.space.image_media_id.clone().unwrap();
    assert!(fixture.sessions.session_for_media(&media_id).is_some());

    assert!(fixture.sessions.release(&space_id));

    assert!(matches!(
        fixture.sessions.get(&space_id, None),
        Err(SessionError::Locked)
    ));
    assert!(fixture.sessions.session_for_media(&media_id).is_none());
    assert!(!fixture.sessions.release(&space_id));
}

#[tokio::test]
async fn relock_finishes_while_a_writer_holds_serialization_and_a_database_transaction() {
    let fixture = std::sync::Arc::new(Fixture::sealed().await);
    let session = fixture.unlock().await;
    let serialized = session.serialize_writes().await;
    let transaction = fixture
        .world
        .pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .unwrap();
    let space_id = session.space_id().to_string();
    let epoch = session.epoch;
    let releasing = fixture.clone();
    let released_space = space_id.clone();
    let relock = tokio::task::spawn_blocking(move || {
        releasing
            .sessions
            .release_if_current(&released_space, Some(epoch))
    });

    assert!(
        tokio::time::timeout(std::time::Duration::from_secs(2), relock)
            .await
            .unwrap()
            .unwrap()
    );
    assert!(!fixture.sessions.is_current(&space_id, epoch));
    assert!(matches!(session.ensure_open(), Err(SessionError::Stale)));

    transaction.rollback().await.unwrap();
    drop(serialized);
}

#[tokio::test]
async fn a_second_unlock_gets_a_new_epoch_and_the_old_handle_goes_stale() {
    let fixture = Fixture::sealed().await;
    let first = fixture.unlock().await;
    let first_epoch = first.epoch;
    let space_id = first.space_id().to_string();
    assert!(fixture.sessions.is_current(&space_id, first_epoch));

    let second = fixture.unlock().await;

    assert_ne!(first_epoch, second.epoch);
    assert!(!fixture.sessions.is_current(&space_id, first_epoch));
    assert!(matches!(
        fixture.sessions.get(&space_id, Some(first_epoch)),
        Err(SessionError::Stale)
    ));
    assert!(fixture.sessions.get(&space_id, Some(second.epoch)).is_ok());
    assert!(matches!(
        fixture
            .sessions
            .get(&space_id, Some(SessionEpoch(u64::MAX))),
        Err(SessionError::Stale)
    ));
}

#[tokio::test]
async fn release_all_locks_every_space_and_keys_never_print() {
    let fixture = Fixture::sealed().await;
    let session = fixture.unlock().await;

    let debug = format!("{:?}", session.key);
    assert!(!debug.contains("key"));
    assert_eq!(fixture.sessions.release_all(), 1);
    assert!(fixture.sessions.all().is_empty());
}

#[tokio::test]
async fn unlocking_an_unknown_space_is_an_error_not_a_panic() {
    let fixture = Fixture::sealed().await;
    let result = crate::vault_session::unlock_space(
        &fixture.sessions,
        &fixture.world.pool,
        &"f".repeat(32),
        "anything",
    )
    .await;
    assert!(matches!(result, Err(SessionError::UnknownSpace)));
}

#[tokio::test]
async fn cancelled_unlock_cleanup_cannot_relock_a_newer_session() {
    let fixture = Fixture::sealed().await;
    let first = fixture.unlock().await;
    let second = fixture.unlock().await;
    let space_id = second.space_id();
    assert!(!fixture
        .sessions
        .release_if_current(space_id, Some(first.epoch)));
    assert!(fixture.sessions.get(space_id, Some(second.epoch)).is_ok());
    assert!(fixture
        .sessions
        .release_if_current(space_id, Some(second.epoch)));
    assert!(matches!(
        fixture.sessions.get(space_id, None),
        Err(SessionError::Locked)
    ));
}

#[tokio::test]
async fn relock_notifies_successors_and_late_subscribers() {
    let fixture = Fixture::sealed().await;
    let session = fixture.unlock().await;
    let successor = session.successor(
        session.projection.changed(Vec::new(), &[]),
        session.media_table().clone(),
    );
    let successor = fixture.sessions.advance(successor).unwrap();
    assert!(successor.is_open());
    fixture.sessions.release(session.space_id());
    tokio::time::timeout(std::time::Duration::from_secs(1), session.closed())
        .await
        .unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(1), successor.closed())
        .await
        .unwrap();
}
