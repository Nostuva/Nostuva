use super::fixture::{Shared, PLAIN_MEMORY, SHARED_CONTENT_MARKER, SHARED_MEMORY};
use crate::attachment_protocol::locked_response;
use crate::commands::enrichment::{memory_auto_tags, memory_signals};
use crate::commands::ingest::{attachment_info, replace_bytes};
use crate::commands::search::{ocr_source_relpath, similar_to};
use crate::commands::thumbnails::{store_card_thumbnail, thumbnail_location};
use crate::enrichment::create_jobs;
use crate::scheduler::notifications::first_attachment_thumb_relpath;
use crate::structs::JobType;
use crate::vault_locks::{LOCKED_MESSAGE, SEALED_PLACEHOLDER_MIME};
use crate::vectors::VectorIndex;

fn locked<T: std::fmt::Debug>(outcome: Result<T, String>) {
    assert_eq!(outcome.unwrap_err(), LOCKED_MESSAGE);
}

fn not_locked<T: std::fmt::Debug>(outcome: Result<T, String>) {
    if let Err(message) = outcome {
        assert_ne!(message, LOCKED_MESSAGE);
    }
}

#[tokio::test]
async fn every_by_id_command_refuses_the_locked_attachment_and_its_memory() {
    let shared = Shared::legacy_held().await;
    let pool = &shared.world.pool;
    let dir = &shared.world.dirs.attachments;
    let id = &shared.file.attachment_id;

    locked(attachment_info(pool, dir, id).await);
    locked(replace_bytes(pool, dir, id, b"%PDF-1.4 new", "application/pdf").await);
    locked(thumbnail_location(pool, dir, id).await);
    locked(store_card_thumbnail(pool, dir, id, &[0xFF, 0xD8, 0xFF, 0x00]).await);
    locked(memory_signals(pool, SHARED_MEMORY).await);
    locked(memory_auto_tags(pool, SHARED_MEMORY).await);
    locked(ocr_source_relpath(pool, SHARED_MEMORY).await);
    locked(create_jobs(pool, SHARED_MEMORY, &[JobType::Color, JobType::Embedding]).await);
    locked(similar_to(pool, &VectorIndex::new(), SHARED_MEMORY, 5).await);
    assert_eq!(
        first_attachment_thumb_relpath(pool, SHARED_MEMORY)
            .await
            .unwrap(),
        None
    );
}

#[tokio::test]
async fn the_same_commands_still_work_on_an_attachment_no_vault_holds() {
    let shared = Shared::legacy_held().await;
    let pool = &shared.world.pool;
    let dir = &shared.world.dirs.attachments;
    let id = &shared.plain_attachment_id;

    let (path, mime_type) = attachment_info(pool, dir, id).await.unwrap();
    assert_eq!(mime_type, "image/png");
    assert!(path.is_file());
    not_locked(thumbnail_location(pool, dir, id).await);
    not_locked(memory_signals(pool, PLAIN_MEMORY).await);
    assert_eq!(memory_signals(pool, PLAIN_MEMORY).await.unwrap().len(), 0);
    assert_eq!(memory_auto_tags(pool, PLAIN_MEMORY).await.unwrap().len(), 0);
    assert!(ocr_source_relpath(pool, PLAIN_MEMORY).await.is_ok());
    assert_eq!(
        create_jobs(pool, PLAIN_MEMORY, &[JobType::Color])
            .await
            .unwrap()
            .len(),
        1
    );
    not_locked(similar_to(pool, &VectorIndex::new(), PLAIN_MEMORY, 5).await);
    replace_bytes(
        pool,
        dir,
        id,
        b"new plain bytes",
        "application/octet-stream",
    )
    .await
    .unwrap();
}

#[test]
fn the_protocol_answers_a_locked_image_with_a_sealed_poster_and_anything_else_with_423() {
    let image = locked_response(true);
    assert_eq!(image.status(), 200);
    assert_eq!(
        image.headers().get("content-type").unwrap(),
        SEALED_PLACEHOLDER_MIME
    );
    assert_eq!(image.headers().get("cache-control").unwrap(), "no-store");
    let body = String::from_utf8(image.body().clone()).unwrap();
    assert!(body.contains("data-sealed"));
    assert!(!body
        .as_bytes()
        .windows(SHARED_CONTENT_MARKER.len())
        .any(|w| w == SHARED_CONTENT_MARKER));

    let other = locked_response(false);
    assert_eq!(other.status(), 423);
    assert_eq!(other.body(), LOCKED_MESSAGE.as_bytes());
    assert_eq!(other.headers().get("cache-control").unwrap(), "no-store");
}
