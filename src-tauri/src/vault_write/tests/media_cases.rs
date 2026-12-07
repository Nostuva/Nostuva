use std::sync::Arc;

use super::lab::{file_sizes, plain_bytes, second_vault, upload_file, with_file, Lab, KINDS};
use crate::commands::spaces::protect::tests::fixture::{cheap_kdf, s};
use crate::testing::{
    fixture_probe, is_sealed_object_frame, leak_kinds, magic_hits, magics_and, png_of, FILE_MAGICS,
};
use crate::vault::{
    seal_object_bytes, ObjectId, ObjectRole, SpaceId, SpaceKeyDescriptor, OBJECT_HEADER_LEN,
};
use crate::vault_session::{
    card_view, unlock_space, MediaContext, ProjectedMemory, Session, SessionEpoch,
};
use crate::vault_write::{
    create_memory, move_between_spaces, move_out_to_library, save_memory, MemoryDraft,
};

const SECOND_PASSWORD: &str = "second synthetic password";

fn media_context(lab: &Lab) -> MediaContext<'_> {
    MediaContext {
        attachments_dir: &lab.world.dirs.attachments,
    }
}

async fn create_image(lab: &Lab, session: &Arc<Session>, png: &[u8]) -> String {
    let file = upload_file(lab, session, "photo.png", "image/png", png).await;
    let mut aggregate = super::lab::blank("image");
    aggregate.memory.title = Some(s("photo-title"));
    let aggregate = with_file(aggregate, &file);
    let outcome = create_memory(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        Some(session.epoch),
        MemoryDraft {
            aggregate,
            new_files: vec![file],
            tag_spellings: Vec::new(),
        },
    )
    .await
    .unwrap();
    outcome.memory_ids[0].clone()
}

fn projected<'a>(session: &'a Session, id: &str) -> &'a ProjectedMemory {
    session.projection.get(id).unwrap()
}

#[tokio::test]
async fn an_uploaded_image_gets_a_sealed_thumbnail_that_is_served_from_the_vault() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let png = png_of(800, 600);

    let id = create_image(&lab, &session, &png).await;

    let current = lab.current();
    let memory = projected(&current, &id);
    let attachment = card_view(memory).attachments.remove(0);
    let thumbnail_id = attachment
        .thumbnail_id
        .expect("a thumbnail is linked to its file");
    assert_ne!(thumbnail_id, attachment.id);
    let thumbnail = current
        .read_media(&media_context(&lab), &thumbnail_id, None)
        .await
        .unwrap();
    assert_eq!(&thumbnail.bytes[..4], b"RIFF");
    assert_eq!(&thumbnail.bytes[8..12], b"WEBP");
    assert_eq!(thumbnail.mime_type, "image/webp");
    assert!((thumbnail.bytes.len() as u64) < png.len() as u64);
    let original = current
        .read_media(&media_context(&lab), &attachment.id, None)
        .await
        .unwrap();
    assert_eq!(&original.bytes[..], &png[..]);
}

#[tokio::test]
async fn thumbnails_and_originals_never_exist_as_plain_files_while_unlocked_or_after_relock() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let before = file_sizes(&lab.world.root);
    let png = png_of(640, 480);
    let probes = magics_and("png fixture", &png);

    let id = create_image(&lab, &session, &png).await;
    let current = lab.current();
    for attachment in card_view(projected(&current, &id)).attachments {
        for media_id in std::iter::once(attachment.id).chain(attachment.thumbnail_id) {
            current
                .read_media(&media_context(&lab), &media_id, None)
                .await
                .unwrap();
        }
    }

    let new_files: Vec<String> = file_sizes(&lab.world.root)
        .into_keys()
        .filter(|path| !before.contains_key(path))
        .collect();
    assert!(
        new_files
            .iter()
            .all(|path| path.starts_with("local/attachments/vault/objects/")),
        "{new_files:?}"
    );
    assert_eq!(
        new_files.len(),
        2,
        "one sealed original and one sealed thumbnail"
    );
    assert_eq!(
        magic_hits(&lab.world.root, &probes),
        Vec::<String>::new(),
        "while unlocked"
    );
    lab.sessions.release_all();
    assert_eq!(
        magic_hits(&lab.world.root, &probes),
        Vec::<String>::new(),
        "after relock"
    );
    assert_eq!(lab.world.sentinel_hits(), Vec::<String>::new());
}

#[tokio::test]
async fn editing_the_text_keeps_the_thumbnail_and_removing_the_file_drops_it() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let id = create_image(&lab, &session, &png_of(500, 400)).await;
    let mut aggregate = projected(&lab.current(), &id).aggregate.clone();
    aggregate.memory.title = Some(s("renamed"));
    save_memory(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        None,
        MemoryDraft {
            aggregate: aggregate.clone(),
            new_files: Vec::new(),
            tag_spellings: Vec::new(),
        },
    )
    .await
    .unwrap();

    let kept = lab.current();
    let thumbnail_id = card_view(projected(&kept, &id))
        .attachments
        .remove(0)
        .thumbnail_id
        .expect("the thumbnail survives a text edit");
    kept.read_media(&media_context(&lab), &thumbnail_id, None)
        .await
        .unwrap();

    aggregate.files.clear();
    aggregate.attachments.clear();
    save_memory(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        None,
        MemoryDraft {
            aggregate,
            new_files: Vec::new(),
            tag_spellings: Vec::new(),
        },
    )
    .await
    .unwrap();
    let lineage = projected(&lab.current(), &id).lineage.clone();
    assert!(lineage.object_refs.is_empty());
}

#[tokio::test]
async fn a_thumbnail_follows_its_own_file_when_a_memory_holds_two_images() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let first = upload_file(&lab, &session, "a.png", "image/png", &png_of(300, 200)).await;
    let second = upload_file(&lab, &session, "b.png", "image/png", &png_of(200, 300)).await;
    let mut aggregate = with_file(super::lab::blank("image"), &first);
    aggregate = with_file(aggregate, &second);
    let id = create_memory(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        None,
        MemoryDraft {
            aggregate,
            new_files: vec![first, second],
            tag_spellings: Vec::new(),
        },
    )
    .await
    .unwrap()
    .memory_ids
    .remove(0);

    let current = lab.current();
    let memory = projected(&current, &id);
    assert_eq!(memory.thumbnail_ids.len(), 2);
    for attachment in card_view(memory).attachments {
        let thumbnail = current
            .read_media(
                &media_context(&lab),
                &attachment.thumbnail_id.unwrap(),
                None,
            )
            .await
            .unwrap();
        let (width, height) = webp_dimensions(&thumbnail.bytes);
        assert_eq!(
            width > height,
            attachment.width.unwrap() > attachment.height.unwrap()
        );
    }
}

fn webp_dimensions(bytes: &[u8]) -> (u32, u32) {
    let decoded = image::load_from_memory_with_format(bytes, image::ImageFormat::WebP).unwrap();
    (decoded.width(), decoded.height())
}

#[tokio::test]
async fn moving_between_two_vaults_carries_the_thumbnail_and_seals_it_under_the_new_key() {
    let lab = Lab::protected().await;
    let first = lab.unlock().await;
    let png = png_of(700, 500);
    let probes = magics_and("png fixture", &png);
    let id = create_image(&lab, &first, &png).await;
    let second_id = second_vault(&lab, SECOND_PASSWORD).await;
    let second = unlock_space(&lab.sessions, &lab.world.pool, &second_id, SECOND_PASSWORD)
        .await
        .unwrap();

    let outcome = move_between_spaces(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        Some(first.epoch),
        &second_id,
        Some(second.epoch),
        &[id.clone()],
    )
    .await
    .unwrap();

    let target = lab.sessions.get(&second_id, None).unwrap();
    let moved = projected(&target, &outcome.moved[0].1);
    let attachment = card_view(moved).attachments.remove(0);
    let thumbnail = target
        .read_media(
            &media_context(&lab),
            &attachment.thumbnail_id.expect("the thumbnail moved along"),
            None,
        )
        .await
        .unwrap();
    assert_eq!(&thumbnail.bytes[8..12], b"WEBP");
    let source_refs = lab_object_ids(&lab, &lab.vault_id).await;
    let target_refs = lab_object_ids(&lab, &second_id).await;
    assert!(source_refs.iter().all(|id| !target_refs.contains(id)));
    assert_eq!(magic_hits(&lab.world.root, &probes), Vec::<String>::new());
}

async fn lab_object_ids(lab: &Lab, space_id: &str) -> Vec<String> {
    sqlx::query_scalar("SELECT object_id FROM vault_objects WHERE space_id = $1")
        .bind(space_id)
        .fetch_all(&lab.world.pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn the_same_file_in_two_protected_spaces_shares_no_object_and_no_ciphertext() {
    let lab = Lab::protected().await;
    let first = lab.unlock().await;
    let second_id = second_vault(&lab, SECOND_PASSWORD).await;
    let second = unlock_space(&lab.sessions, &lab.world.pool, &second_id, SECOND_PASSWORD)
        .await
        .unwrap();
    let png = png_of(512, 512);
    let first_memory = create_image(&lab, &first, &png).await;
    let in_second = upload_file(&lab, &second, "photo.png", "image/png", &png).await;
    let aggregate = with_file(super::lab::blank("image"), &in_second);
    create_memory(
        &lab.ctx(),
        &lab.sessions,
        &second_id,
        Some(second.epoch),
        MemoryDraft {
            aggregate,
            new_files: vec![in_second],
            tag_spellings: Vec::new(),
        },
    )
    .await
    .unwrap();

    let first_current = lab.current();
    let first_files = ciphertext_of(&lab, &projected(&first_current, &first_memory).lineage).await;
    let second_current = lab.sessions.get(&second_id, None).unwrap();
    let second_memory = second_current
        .projection
        .list()
        .find(|memory| !memory.media_ids.is_empty())
        .unwrap();
    let second_files = ciphertext_of(&lab, &second_memory.lineage).await;
    assert_eq!(first_files.len(), 2);
    assert_eq!(second_files.len(), 2);
    let chunks = |bytes: &Vec<u8>| -> Vec<Vec<u8>> {
        bytes[crate::vault::OBJECT_HEADER_LEN..]
            .chunks(crate::vault::CHUNK_PLAIN_LEN + 16)
            .map(<[u8]>::to_vec)
            .collect()
    };
    for (object_id, bytes) in &first_files {
        assert!(!second_files.contains_key(object_id));
        for other in second_files.values() {
            let theirs = chunks(other);
            assert_eq!(
                chunks(bytes).iter().filter(|c| theirs.contains(c)).count(),
                0
            );
        }
    }
}

async fn ciphertext_of(
    lab: &Lab,
    lineage: &crate::vault_session::Lineage,
) -> std::collections::BTreeMap<String, Vec<u8>> {
    let mut out = std::collections::BTreeMap::new();
    for reference in &lineage.object_refs {
        let object_id = reference.object_id.to_hex();
        let path =
            crate::vault_files::object_path(&lab.world.dirs.attachments, &object_id).unwrap();
        out.insert(object_id, std::fs::read(path).unwrap());
    }
    out
}

#[tokio::test]
async fn moving_an_image_out_writes_its_thumbnail_to_the_library_from_the_sealed_copy() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let id = create_image(&lab, &session, &png_of(600, 450)).await;

    let outcome = move_out_to_library(&lab.ctx(), &lab.sessions, &lab.vault_id, None, &[id])
        .await
        .unwrap();

    let new_id = &outcome.moved[0].1;
    let thumb_path: String = sqlx::query_scalar(
        "SELECT t.storage_relpath FROM attachment_thumbs t
         JOIN memory_attachments ma ON ma.attachment_id = t.attachment_id WHERE ma.memory_id = $1",
    )
    .bind(new_id)
    .fetch_one(&lab.world.pool)
    .await
    .unwrap();
    let thumbnail = std::fs::read(lab.world.dirs.attachments.join(thumb_path)).unwrap();
    assert_eq!(&thumbnail[8..12], b"WEBP");
}

#[tokio::test]
async fn every_kind_survives_the_streaming_paths_with_identical_bytes() {
    let lab = Lab::protected().await;
    let first = lab.unlock().await;
    let second_id = second_vault(&lab, SECOND_PASSWORD).await;
    let second = unlock_space(&lab.sessions, &lab.world.pool, &second_id, SECOND_PASSWORD)
        .await
        .unwrap();
    let ids: Vec<String> = KINDS.iter().map(|kind| lab.memory_id(kind)).collect();
    let mut expected = std::collections::BTreeMap::new();
    for id in &ids {
        for (hash, media_id) in &projected(&first, id).media_ids {
            let slice = first
                .read_media(&media_context(&lab), media_id, None)
                .await
                .unwrap();
            expected.insert(hash.clone(), slice.bytes.to_vec());
        }
    }

    let outcome = move_between_spaces(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        Some(first.epoch),
        &second_id,
        Some(second.epoch),
        &ids,
    )
    .await
    .unwrap();

    let target = lab.sessions.get(&second_id, None).unwrap();
    let mut seen = 0;
    for (_, new_id) in &outcome.moved {
        for (hash, media_id) in &projected(&target, new_id).media_ids {
            let slice = target
                .read_media(&media_context(&lab), media_id, None)
                .await
                .unwrap();
            assert_eq!(&slice.bytes[..], &expected[hash][..]);
            seen += 1;
        }
    }
    assert_eq!(seen, expected.len());
    let _ = (plain_bytes, ObjectRole::Original, SessionEpoch(1));
}

#[tokio::test]
async fn relocking_ends_pending_uploads_and_deletes_their_sealed_files() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let key = session.key();
    let request = |len: u64| crate::vault_stream::UploadRequest {
        name: Some("clip.mp4".to_string()),
        mime_type: "video/mp4".to_string(),
        declared_len: len,
    };
    let unfinished = vec![9u8; 300_000];
    let finished_bytes = vec![7u8; 100_000];
    let probes = magics_and("unfinished upload", &unfinished);
    let finished_probes = magics_and("finished upload", &finished_bytes);
    let attachments = &lab.world.dirs.attachments;
    let receiving = session
        .uploads
        .begin(key.clone(), attachments, request(900_000))
        .unwrap();
    session
        .uploads
        .push(&receiving, zeroize::Zeroizing::new(unfinished.clone()))
        .unwrap();
    let finished = session
        .uploads
        .begin(key, attachments, request(100_000))
        .unwrap();
    session
        .uploads
        .push(&finished, zeroize::Zeroizing::new(finished_bytes.clone()))
        .unwrap();
    session.uploads.finish(&finished).unwrap();
    let uploads_dir = attachments.join("vault").join("uploads");
    assert_eq!(std::fs::read_dir(&uploads_dir).unwrap().count(), 2);

    lab.sessions.release_all();

    assert_eq!(std::fs::read_dir(&uploads_dir).unwrap().count(), 0);
    assert!(session
        .uploads
        .push(&receiving, zeroize::Zeroizing::new(vec![1u8; 10]))
        .is_err());
    assert_eq!(magic_hits(&lab.world.root, &probes), Vec::<String>::new());
    assert_eq!(
        magic_hits(&lab.world.root, &finished_probes),
        Vec::<String>::new()
    );
}

mod leak_detector {
    use super::*;

    const OBJECTS_DIR: &str = "local/attachments/vault/objects/aa";

    fn sealed_png_frame(png: &[u8]) -> Vec<u8> {
        let (_, space) = SpaceKeyDescriptor::create_for(
            SpaceId::from_bytes([0x22; 16]),
            "synthetic frame password",
            cheap_kdf(),
        )
        .unwrap();
        seal_object_bytes(
            &space,
            ObjectId::from_bytes([0x77; 16]),
            ObjectRole::Original,
            png,
        )
        .unwrap()
        .0
    }

    fn plant(frame: &[u8], at: usize, bytes: &[u8]) -> Vec<u8> {
        let mut planted = frame.to_vec();
        planted[at..at + bytes.len()].copy_from_slice(bytes);
        planted
    }

    fn riff_container(form: &[u8; 8]) -> Vec<u8> {
        let mut bytes = b"RIFF".to_vec();
        bytes.extend_from_slice(&20u32.to_le_bytes());
        bytes.extend_from_slice(form);
        bytes.extend_from_slice(&[0x5a; 16]);
        bytes
    }

    fn scan(files: &[(&str, &[u8])], probes: &[(&str, &[u8])]) -> Vec<String> {
        let dir = tempfile::tempdir().unwrap();
        for (relative, bytes) in files {
            let path = dir.path().join(relative);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        }
        magic_hits(dir.path(), probes)
    }

    #[test]
    fn a_real_sealed_frame_is_recognised_and_clean() {
        let png = png_of(64, 64);
        let frame = sealed_png_frame(&png);
        assert!(is_sealed_object_frame(&frame));
        let probes = magics_and("png fixture", &png);
        assert_eq!(
            scan(
                &[("local/attachments/vault/objects/aa/frame", &frame)],
                &probes
            ),
            Vec::<String>::new()
        );
    }

    #[test]
    fn four_bytes_of_riff_inside_a_sealed_frame_are_not_a_leak() {
        let png = png_of(64, 64);
        let frame = plant(&sealed_png_frame(&png), OBJECT_HEADER_LEN + 40, b"RIFF");
        assert!(is_sealed_object_frame(&frame));
        let probes = magics_and("png fixture", &png);
        assert_eq!(
            scan(
                &[("local/attachments/vault/objects/aa/frame", &frame)],
                &probes
            ),
            Vec::<String>::new()
        );
        assert_eq!(leak_kinds(&frame, &probes, true), Vec::<String>::new());
    }

    #[test]
    fn a_planted_fixture_sentinel_in_a_sealed_frame_is_rejected() {
        let png = png_of(64, 64);
        let frame = plant(
            &sealed_png_frame(&png),
            OBJECT_HEADER_LEN + 100,
            fixture_probe(&png),
        );
        assert!(is_sealed_object_frame(&frame));
        let probes = magics_and("png fixture", &png);
        assert_eq!(
            scan(
                &[("local/attachments/vault/objects/aa/frame", &frame)],
                &probes
            ),
            vec![format!("png fixture: {OBJECTS_DIR}/frame")]
        );
    }

    #[test]
    fn a_planted_riff_container_in_a_sealed_frame_is_rejected() {
        let png = png_of(64, 64);
        let frame = plant(
            &sealed_png_frame(&png),
            OBJECT_HEADER_LEN + 100,
            &riff_container(b"WAVEfmt "),
        );
        let probes = magics_and("png fixture", &png);
        assert_eq!(leak_kinds(&frame, &probes, true), vec!["riff".to_string()]);
    }

    #[test]
    fn malformed_sealed_frames_are_rejected() {
        let png = png_of(64, 64);
        let frame = sealed_png_frame(&png);
        let probes = magics_and("png fixture", &png);
        let truncated = &frame[..frame.len() - 1];
        let mut extended = frame.clone();
        extended.push(0);
        let wrong_magic = plant(&frame, 0, b"NKZX");
        let header_only = &frame[..OBJECT_HEADER_LEN];
        for (label, bytes) in [
            ("truncated", truncated),
            ("extended", &extended[..]),
            ("wrong magic", &wrong_magic[..]),
            ("header only", header_only),
            ("empty", &[][..]),
        ] {
            assert!(!is_sealed_object_frame(bytes), "{label}");
            assert_eq!(
                leak_kinds(bytes, &probes, true),
                vec!["malformed-frame".to_string()],
                "{label}"
            );
        }
        assert_eq!(
            scan(
                &[("local/attachments/vault/objects/aa/frame", truncated)],
                &probes
            ),
            vec![format!("malformed-frame: {OBJECTS_DIR}/frame")]
        );
    }

    #[test]
    fn an_unencrypted_real_fixture_where_a_sealed_object_belongs_is_rejected() {
        let png = png_of(64, 64);
        let probes = magics_and("png fixture", &png);
        let hits = scan(
            &[("local/attachments/vault/objects/aa/frame", &png)],
            &probes,
        );
        assert_eq!(
            hits,
            vec![
                format!("malformed-frame: {OBJECTS_DIR}/frame"),
                format!("png fixture: {OBJECTS_DIR}/frame"),
                format!("png: {OBJECTS_DIR}/frame"),
            ]
        );
    }

    #[test]
    fn an_unencrypted_real_fixture_anywhere_else_is_rejected_too() {
        let png = png_of(64, 64);
        let webp = riff_container(b"WEBPVP8 ");
        let probes = magics_and("png fixture", &png);
        assert_eq!(
            scan(
                &[
                    ("cache/copy.bin", &png),
                    ("local/attachments/aa/thumb", &webp)
                ],
                &probes
            ),
            vec![
                "png fixture: cache/copy.bin".to_string(),
                "png: cache/copy.bin".to_string(),
                "riff: local/attachments/aa/thumb".to_string(),
                "webp: local/attachments/aa/thumb".to_string(),
            ]
        );
    }

    #[test]
    fn a_riff_coincidence_in_a_plain_file_is_not_a_container() {
        let mut bytes = vec![0x11u8; 64];
        bytes[20..24].copy_from_slice(b"RIFF");
        assert_eq!(
            leak_kinds(&bytes, &FILE_MAGICS, false),
            Vec::<String>::new()
        );
        bytes[28..32].copy_from_slice(b"WEBP");
        assert_eq!(
            leak_kinds(&bytes, &FILE_MAGICS, false),
            vec!["riff".to_string()]
        );
    }
}

#[tokio::test]
async fn a_saved_copy_is_the_whole_original_under_its_own_name_and_only_up_to_the_limit() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let png = png_of(640, 480);
    let id = create_image(&lab, &session, &png).await;
    let session = lab.current();
    let memory = projected(&session, &id);
    let hash = &memory.aggregate.files[0].content_hash;
    let media_id = memory.media_ids[hash].clone();
    let thumbnail_id = memory.thumbnail_ids.get(hash).cloned();

    let copy = session
        .original_copy(&media_context(&lab), &media_id, 1 << 20)
        .await
        .unwrap();
    assert_eq!(&copy.bytes[..], &png[..]);
    assert_eq!(copy.name, "photo.png");

    let too_small = png.len() as u64 - 1;
    assert!(session
        .original_copy(&media_context(&lab), &media_id, too_small)
        .await
        .is_err());
    if let Some(thumbnail_id) = thumbnail_id {
        assert!(session
            .original_copy(&media_context(&lab), &thumbnail_id, 1 << 20)
            .await
            .is_err());
    }
}

#[tokio::test]
async fn an_export_picked_after_the_space_locked_or_was_reopened_decrypts_nothing() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let png = png_of(320, 240);
    let id = create_image(&lab, &session, &png).await;
    let session = lab.current();
    let memory = projected(&session, &id);
    let media_id = memory.media_ids[&memory.aggregate.files[0].content_hash].clone();
    let epoch = session.epoch;
    assert_eq!(
        session.export_extension(&media_id, 1 << 20).unwrap(),
        ".png"
    );
    assert!(session.export_extension(&media_id, 10).is_err());

    let bytes = lab
        .sessions
        .export_after_pick(
            &lab.vault_id,
            epoch,
            &media_context(&lab),
            &media_id,
            1 << 20,
        )
        .await
        .unwrap();
    assert_eq!(&bytes[..], &png[..]);

    lab.sessions.release(&lab.vault_id);
    assert!(matches!(
        lab.sessions
            .export_after_pick(
                &lab.vault_id,
                epoch,
                &media_context(&lab),
                &media_id,
                1 << 20
            )
            .await,
        Err(crate::vault_session::SessionError::Locked)
    ));

    lab.unlock().await;
    assert!(matches!(
        lab.sessions
            .export_after_pick(
                &lab.vault_id,
                epoch,
                &media_context(&lab),
                &media_id,
                1 << 20
            )
            .await,
        Err(crate::vault_session::SessionError::Stale)
    ));
}

struct RelockingSink<'a> {
    lab: &'a Lab,
    written: Vec<u8>,
}

impl std::io::Write for RelockingSink<'_> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.written.extend_from_slice(bytes);
        self.lab.sessions.release(&self.lab.vault_id);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn a_protected_export_opens_nothing_after_relock_and_stops_writing_when_the_space_locks() {
    use crate::commands::save_copy::{write_while_open, ExportGuard};
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let png = png_of(64, 48);
    create_image(&lab, &session, &png).await;
    let guard = ExportGuard::Sealed(Box::new(lab.current().still_open()));
    let bytes = vec![9u8; 3 << 20];

    let mut sink = RelockingSink {
        lab: &lab,
        written: Vec::new(),
    };
    assert!(write_while_open(|| Ok(&mut sink), &bytes, &guard).is_err());
    assert!(!sink.written.is_empty() && sink.written.len() < bytes.len());

    let session = lab.unlock().await;
    let one_chunk_guard = ExportGuard::Sealed(Box::new(session.still_open()));
    let mut last = RelockingSink {
        lab: &lab,
        written: Vec::new(),
    };
    assert!(write_while_open(|| Ok(&mut last), b"one chunk", &one_chunk_guard).is_err());
    assert_eq!(last.written, b"one chunk");

    let mut opened = false;
    let refused = write_while_open(
        || {
            opened = true;
            Ok(Vec::new())
        },
        &bytes,
        &guard,
    );
    assert!(refused.is_err());
    assert!(!opened);
}
