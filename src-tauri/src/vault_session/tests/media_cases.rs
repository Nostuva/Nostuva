use super::world::Fixture;
use crate::vault_session::{card_view, Delivery};

async fn first_attachment(
    fixture: &Fixture,
    kind: &str,
) -> (
    std::sync::Arc<crate::vault_session::Session>,
    String,
    Vec<u8>,
) {
    let session = fixture.unlock().await;
    let memory = session
        .projection
        .get(&fixture.memory_id_of_kind(kind))
        .unwrap();
    let attachment = card_view(memory).attachments.remove(0);
    let original = fixture.original_bytes_of(&attachment.content_hash);
    (session, attachment.id, original)
}

#[tokio::test]
async fn whole_media_of_every_file_kind_matches_the_original_bytes() {
    let fixture = Fixture::sealed().await;
    for kind in ["image", "video", "file", "voice"] {
        let (session, media_id, original) = first_attachment(&fixture, kind).await;
        let slice = session
            .read_media(&fixture.context(), &media_id, None)
            .await
            .unwrap();
        assert_eq!(slice.delivery, Delivery::Whole, "{kind}");
        assert_eq!(slice.total, original.len() as u64, "{kind}");
        assert_eq!(&slice.bytes[..], &original[..], "{kind}");
    }
}

#[tokio::test]
async fn ranges_stream_across_chunk_boundaries_without_the_rest() {
    let fixture = Fixture::sealed().await;
    let (session, media_id, original) = first_attachment(&fixture, "video").await;
    assert!(original.len() > 3 * 64 * 1024);

    for (start, end) in [
        (0usize, 9usize),
        (65_530, 65_545),
        (131_000, 131_100),
        (original.len() - 5, original.len() - 1),
    ] {
        let header = format!("bytes={start}-{end}");
        let slice = session
            .read_media(&fixture.context(), &media_id, Some(&header))
            .await
            .unwrap();
        assert_eq!(
            slice.delivery,
            Delivery::Partial {
                start: start as u64,
                end: end as u64
            }
        );
        assert_eq!(&slice.bytes[..], &original[start..=end]);
    }
    let open_ended = session
        .read_media(&fixture.context(), &media_id, Some("bytes=100000-"))
        .await
        .unwrap();
    assert_eq!(&open_ended.bytes[..], &original[100_000..]);
    let suffix = session
        .read_media(&fixture.context(), &media_id, Some("bytes=-20"))
        .await
        .unwrap();
    assert_eq!(&suffix.bytes[..], &original[original.len() - 20..]);
    let beyond = session
        .read_media(&fixture.context(), &media_id, Some("bytes=99999999-"))
        .await
        .unwrap();
    assert_eq!(beyond.delivery, Delivery::Unsatisfiable);
}

#[tokio::test]
async fn the_space_image_is_served_and_unknown_ids_are_refused() {
    let fixture = Fixture::sealed().await;
    let session = fixture.unlock().await;

    let image_id = session.projection.space.image_media_id.clone().unwrap();
    let slice = session
        .read_media(&fixture.context(), &image_id, None)
        .await
        .unwrap();
    assert!(!slice.bytes.is_empty());
    assert!(session
        .read_media(&fixture.context(), &"0".repeat(32), None)
        .await
        .is_err());
}

#[tokio::test]
async fn a_missing_or_tampered_object_file_fails_instead_of_returning_bytes() {
    let fixture = Fixture::sealed().await;
    let (session, media_id, _) = first_attachment(&fixture, "video").await;
    let path = crate::vault_files::object_path(&fixture.world.dirs.attachments, &media_id).unwrap();

    let mut bytes = std::fs::read(&path).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    std::fs::write(&path, &bytes).unwrap();
    assert!(session
        .read_media(&fixture.context(), &media_id, Some("bytes=-10"))
        .await
        .is_err());

    std::fs::remove_file(&path).unwrap();
    assert!(session
        .read_media(&fixture.context(), &media_id, None)
        .await
        .is_err());
}
