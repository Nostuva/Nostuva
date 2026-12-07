use super::lab::Lab;
use crate::vault_session::MediaContext;
use crate::vault_stream::UploadRequest;
use crate::vault_write::profile::{patch_space_profile, SpaceCover, SpaceProfilePatch};
use zeroize::Zeroizing;

#[tokio::test]
async fn a_sealed_cover_resolves_after_a_later_memory_write_and_relock() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let epoch = session.epoch;
    let png = crate::testing::png_of(12, 8);
    let upload_id = session
        .uploads
        .begin(
            session.key(),
            lab.ctx().attachments(),
            UploadRequest {
                name: Some("private-cover-921.png".into()),
                mime_type: "image/png".into(),
                declared_len: png.len() as u64,
            },
        )
        .unwrap();
    session
        .uploads
        .push(&upload_id, Zeroizing::new(png.clone()))
        .unwrap();
    session.uploads.finish(&upload_id).unwrap();
    let blobs = lab.blob_count().await;
    let plain_files = lab.world.count("SELECT COUNT(*) FROM attachments").await;
    patch_space_profile(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        epoch,
        SpaceProfilePatch {
            cover: Some(SpaceCover::Upload { upload_id }),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(lab.blob_count().await, blobs + 1);
    assert_eq!(
        lab.world.count("SELECT COUNT(*) FROM attachments").await,
        plain_files
    );
    let media_id = lab
        .current()
        .projection
        .space
        .image_media_id
        .clone()
        .unwrap();
    let sealed = crate::vault_files::object_path(lab.ctx().attachments(), &media_id).unwrap();
    assert!(!std::fs::read(sealed)
        .unwrap()
        .windows(png.len())
        .any(|window| window == png));

    crate::vault_write::trash_memories(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        Some(epoch),
        &[lab.memory_id("note")],
    )
    .await
    .unwrap();
    let context = MediaContext {
        attachments_dir: &lab.world.dirs.attachments,
    };
    let read = lab
        .current()
        .read_media(&context, &media_id, None)
        .await
        .unwrap();
    assert_eq!(*read.bytes, png);
    lab.sessions.release_all();
    assert!(lab.sessions.session_for_media(&media_id).is_none());
    let reopened = lab.unlock().await;
    assert_eq!(
        reopened.projection.space.image_media_id.as_deref(),
        Some(media_id.as_str())
    );
    assert_eq!(
        *reopened
            .read_media(&context, &media_id, None)
            .await
            .unwrap()
            .bytes,
        png
    );
    assert!(patch_space_profile(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        epoch,
        SpaceProfilePatch {
            cover: Some(SpaceCover::Remove),
            ..Default::default()
        }
    )
    .await
    .is_err());
    patch_space_profile(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        reopened.epoch,
        SpaceProfilePatch {
            cover: Some(SpaceCover::Remove),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(lab.sessions.session_for_media(&media_id).is_none());
    assert!(lab
        .reopened()
        .await
        .projection
        .space
        .image_media_id
        .is_none());
}
