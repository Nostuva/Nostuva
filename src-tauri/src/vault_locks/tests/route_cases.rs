use super::fixture::Shared;
use crate::vault_locks::{route_attachment, Route};
use crate::vault_session::{Delivery, MediaContext};

#[tokio::test]
async fn attachment_protocol_serves_a_held_attachment_only_while_its_vault_is_unlocked() {
    let shared = Shared::legacy_held().await;
    let pool = &shared.world.pool;
    let id = &shared.file.attachment_id;

    assert!(matches!(
        route_attachment(pool, &shared.sessions, id, false)
            .await
            .unwrap(),
        Route::Locked
    ));
    assert!(matches!(
        route_attachment(pool, &shared.sessions, id, true)
            .await
            .unwrap(),
        Route::Locked
    ));
    assert!(matches!(
        route_attachment(pool, &shared.sessions, &shared.plain_attachment_id, false)
            .await
            .unwrap(),
        Route::Plain
    ));

    let session = shared.unlock().await;
    let Route::Vault {
        session: served,
        media_id,
    } = route_attachment(pool, &shared.sessions, id, false)
        .await
        .unwrap()
    else {
        panic!("an unlocked vault must serve its held attachment");
    };
    assert_eq!(served.epoch, session.epoch);
    let context = MediaContext {
        attachments_dir: &shared.world.dirs.attachments,
    };
    let whole = served.read_media(&context, &media_id, None).await.unwrap();
    assert_eq!(whole.delivery, Delivery::Whole);
    assert_eq!(&whole.bytes[..], &shared.file.bytes[..]);
    let range = served
        .read_media(&context, &media_id, Some("bytes=10-29"))
        .await
        .unwrap();
    assert_eq!(&range.bytes[..], &shared.file.bytes[10..30]);

    shared.sessions.release(&shared.vault_space_id);
    assert!(matches!(
        route_attachment(pool, &shared.sessions, id, false)
            .await
            .unwrap(),
        Route::Locked
    ));
}

#[tokio::test]
async fn a_vault_native_media_id_still_routes_to_its_session() {
    let shared = Shared::legacy_held().await;
    let session = shared.unlock().await;
    let media_id = session
        .media_id_for(&shared.file.content_hash, false)
        .unwrap();

    let routed = route_attachment(&shared.world.pool, &shared.sessions, &media_id, false)
        .await
        .unwrap();

    assert!(matches!(routed, Route::Vault { .. }));
}
