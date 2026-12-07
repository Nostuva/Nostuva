use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::Duration;

use super::lab::{blank, second_vault, upload_file, with_file, Lab};
use crate::commands::spaces::protect::tests::fixture::{s, World, VAULT_PASSWORD};
use crate::commands::thumbnails::store_card_thumbnail;
use crate::sync::versions::DeviceId;
use crate::testing::{leak_kinds, magic_hits, magics_and, png_of, FILE_MAGICS};
use crate::vault_conflicts::{load_versions, scan_with};
use crate::vault_session::{
    card_view, unlock_space, MediaContext, ProjectedMemory, Session, SessionError, Sessions,
};
use crate::vault_write::commit::{begin_immediate, publish_staged, settle, store};
use crate::vault_write::poster::seal_with_poster;
use crate::vault_write::{
    attach_poster, create_memory, move_between_spaces, save_memory, MemoryDraft, WriteContext,
};
use zeroize::Zeroizing;

const SECOND_PASSWORD: &str = "second synthetic password";
const ROOT_ENV: &str = "NOSTUVA_POSTER_CRASH_ROOT";
const VAULT_ENV: &str = "NOSTUVA_POSTER_CRASH_VAULT";
const FIRST_POSTER: &str = "POSTER-SEALED-ONCE";

fn media_context(lab: &Lab) -> MediaContext<'_> {
    MediaContext {
        attachments_dir: &lab.world.dirs.attachments,
    }
}

fn poster_jpeg(width: u32, height: u32) -> Vec<u8> {
    let picture = image::RgbImage::from_fn(width, height, |x, y| {
        image::Rgb([(x % 251) as u8, (y % 241) as u8, ((x + y) % 239) as u8])
    });
    let mut plain = Vec::new();
    picture
        .write_to(
            &mut std::io::Cursor::new(&mut plain),
            image::ImageFormat::Jpeg,
        )
        .unwrap();
    let note = s("poster-pixels").into_bytes();
    let mut comment = vec![0xFF, 0xFE];
    comment.extend_from_slice(&((note.len() + 2) as u16).to_be_bytes());
    comment.extend_from_slice(&note);
    let after_jfif = 4 + u16::from_be_bytes([plain[4], plain[5]]) as usize;
    let mut jpeg = plain[..after_jfif].to_vec();
    jpeg.extend_from_slice(&comment);
    jpeg.extend_from_slice(&plain[after_jfif..]);
    jpeg
}

fn video_bytes(label: &str) -> Vec<u8> {
    let mut bytes = b"\x00\x00\x00\x18ftypisom\x00\x00\x02\x00".to_vec();
    bytes.extend(
        format!("{}-video-bytes ", s(label))
            .repeat(300)
            .into_bytes(),
    );
    bytes
}

fn pdf_bytes(label: &str) -> Vec<u8> {
    let mut bytes = b"%PDF-1.7\n".to_vec();
    bytes.extend(format!("{}-pdf-bytes ", s(label)).repeat(300).into_bytes());
    bytes
}

async fn create_with_file(
    lab: &Lab,
    session: &Arc<Session>,
    kind: &str,
    name: &str,
    mime: &str,
    bytes: &[u8],
) -> String {
    let file = upload_file(lab, session, name, mime, bytes).await;
    let aggregate = with_file(blank(kind), &file);
    create_memory(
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
    .unwrap()
    .memory_ids
    .remove(0)
}

async fn create_video(lab: &Lab, session: &Arc<Session>, label: &str) -> String {
    create_with_file(
        lab,
        session,
        "video",
        "clip.mp4",
        "video/mp4",
        &video_bytes(label),
    )
    .await
}

async fn create_pdf(lab: &Lab, session: &Arc<Session>, label: &str) -> String {
    create_with_file(
        lab,
        session,
        "file",
        "paper.pdf",
        "application/pdf",
        &pdf_bytes(label),
    )
    .await
}

fn projected<'a>(session: &'a Session, id: &str) -> &'a ProjectedMemory {
    session.projection.get(id).unwrap()
}

fn content_hash_of(session: &Session, id: &str) -> String {
    projected(session, id).aggregate.files[0]
        .content_hash
        .clone()
}

async fn set_poster(
    lab: &Lab,
    id: &str,
    jpeg: Vec<u8>,
) -> Result<crate::vault_write::poster::PosterOutcome, SessionError> {
    let hash = content_hash_of(&lab.current(), id);
    attach_poster(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        None,
        id,
        &hash,
        Zeroizing::new(jpeg),
    )
    .await
}

fn thumbnail_id_of(session: &Session, id: &str) -> Option<String> {
    card_view(projected(session, id))
        .attachments
        .remove(0)
        .thumbnail_id
}

#[tokio::test]
async fn a_video_and_a_pdf_get_a_sealed_poster_served_from_the_vault() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let video = create_video(&lab, &session, "clip").await;
    let pdf = create_pdf(&lab, &session, "paper").await;
    assert_eq!(thumbnail_id_of(&lab.current(), &video), None);
    assert_eq!(thumbnail_id_of(&lab.current(), &pdf), None);

    for id in [&video, &pdf] {
        let jpeg = poster_jpeg(320, 180);
        let outcome = set_poster(&lab, id, jpeg.clone()).await.unwrap();

        let current = lab.current();
        let thumbnail_id = thumbnail_id_of(&current, id).expect("the poster is linked");
        assert_eq!(thumbnail_id, outcome.thumbnail_id);
        let served = current
            .read_media(&media_context(&lab), &thumbnail_id, None)
            .await
            .unwrap();
        assert_eq!(&served.bytes[..], &jpeg[..]);
        assert_eq!(served.mime_type, "image/jpeg");
        let file = &projected(&current, id).aggregate.files[0];
        assert_eq!(file.thumbnail.as_ref().unwrap().mime_type, "image/jpeg");
        let reference = projected(&current, id)
            .lineage
            .object_refs
            .iter()
            .find(|r| r.role == crate::vault::ObjectRole::Thumbnail)
            .unwrap();
        assert_eq!(reference.plaintext_len as usize, jpeg.len());
    }
}

#[tokio::test]
async fn a_poster_is_never_readable_on_disk_while_unlocked_after_relock_or_in_the_database() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let video = create_video(&lab, &session, "clip").await;
    let pdf = create_pdf(&lab, &session, "paper").await;
    let jpeg = poster_jpeg(400, 300);
    let probes = magics_and("poster fixture", &jpeg);
    assert!(
        magic_hits_in(&jpeg).contains(&"jpeg".to_string()),
        "the detector must be able to see this poster"
    );
    let before = super::lab::file_sizes(&lab.world.root);

    for id in [&video, &pdf] {
        set_poster(&lab, id, jpeg.clone()).await.unwrap();
        let current = lab.current();
        current
            .read_media(
                &media_context(&lab),
                &thumbnail_id_of(&current, id).unwrap(),
                None,
            )
            .await
            .unwrap();
    }

    let new_files: Vec<String> = super::lab::file_sizes(&lab.world.root)
        .into_keys()
        .filter(|path| !before.contains_key(path))
        .filter(|path| !path.contains("memories.db"))
        .collect();
    assert!(
        new_files
            .iter()
            .all(|path| path.starts_with("local/attachments/vault/objects/")),
        "{new_files:?}"
    );
    assert_eq!(new_files.len(), 2, "one sealed poster per file");
    assert_eq!(
        magic_hits(&lab.world.root, &probes),
        Vec::<String>::new(),
        "while unlocked"
    );
    assert_eq!(
        lab.world.sentinel_hits(),
        Vec::<String>::new(),
        "while unlocked"
    );
    lab.sessions.release_all();
    assert_eq!(
        magic_hits(&lab.world.root, &probes),
        Vec::<String>::new(),
        "after relock"
    );
    assert_eq!(
        lab.world.sentinel_hits(),
        Vec::<String>::new(),
        "after relock"
    );
}

fn magic_hits_in(bytes: &[u8]) -> Vec<String> {
    leak_kinds(bytes, &FILE_MAGICS, false)
}

#[tokio::test]
async fn the_plain_library_path_would_leave_the_same_poster_readable() {
    let lab = Lab::protected().await;
    let jpeg = poster_jpeg(400, 300);
    sqlx::query(
        "INSERT INTO attachments (id, content_hash, mime_type, byte_size, storage_relpath)
         VALUES ('control-attachment', $1, 'video/mp4', 10, 'aa/bb/control.bin')",
    )
    .bind("cd".repeat(32))
    .execute(&lab.world.pool)
    .await
    .unwrap();

    store_card_thumbnail(
        &lab.world.pool,
        &lab.world.dirs.attachments,
        "control-attachment",
        &jpeg,
    )
    .await
    .unwrap();

    let probes = magics_and("poster fixture", &jpeg);
    let hits = magic_hits(&lab.world.root, &probes);
    assert!(hits.iter().any(|hit| hit.starts_with("jpeg: ")), "{hits:?}");
    assert!(
        hits.iter().any(|hit| hit.starts_with("poster fixture: ")),
        "{hits:?}"
    );
    assert!(!lab.world.sentinel_hits().is_empty());
}

#[tokio::test]
async fn the_poster_survives_a_relock_and_a_text_edit_and_is_dropped_with_its_file() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let video = create_video(&lab, &session, "clip").await;
    let jpeg = poster_jpeg(320, 240);
    set_poster(&lab, &video, jpeg.clone()).await.unwrap();

    let reopened = lab.reopened().await;
    let thumbnail_id = thumbnail_id_of(&reopened, &video).expect("the poster is in the vault");
    let served = reopened
        .read_media(&media_context(&lab), &thumbnail_id, None)
        .await
        .unwrap();
    assert_eq!(&served.bytes[..], &jpeg[..]);

    let mut aggregate = projected(&reopened, &video).aggregate.clone();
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
    assert!(thumbnail_id_of(&lab.current(), &video).is_some());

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
    let lineage = projected(&lab.current(), &video).lineage.clone();
    assert!(lineage.object_refs.is_empty());
}

#[tokio::test]
async fn asking_again_returns_the_same_poster_and_writes_nothing() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let pdf = create_pdf(&lab, &session, "paper").await;
    let first = set_poster(&lab, &pdf, poster_jpeg(200, 280)).await.unwrap();
    let blobs = lab.blob_count().await;
    let files = super::lab::file_sizes(&lab.world.root).len();

    let second = set_poster(&lab, &pdf, poster_jpeg(210, 290)).await.unwrap();

    assert_eq!(second.thumbnail_id, first.thumbnail_id);
    assert_eq!(lab.blob_count().await, blobs);
    assert_eq!(super::lab::file_sizes(&lab.world.root).len(), files);
}

#[tokio::test]
async fn a_poster_is_refused_for_bad_bytes_other_kinds_and_a_locked_space() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let video = create_video(&lab, &session, "clip").await;
    let image_file = upload_file(&lab, &session, "photo.png", "image/png", &png_of(64, 64)).await;
    let image = create_memory(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        Some(session.epoch),
        MemoryDraft {
            aggregate: with_file(blank("image"), &image_file),
            new_files: vec![image_file],
            tag_spellings: Vec::new(),
        },
    )
    .await
    .unwrap()
    .memory_ids
    .remove(0);
    let blobs = lab.blob_count().await;
    let files = super::lab::file_sizes(&lab.world.root).len();

    assert!(set_poster(&lab, &video, png_of(64, 64)).await.is_err());
    assert!(set_poster(&lab, &video, poster_jpeg(1281, 40))
        .await
        .is_err());
    assert!(set_poster(&lab, &image, poster_jpeg(64, 64)).await.is_err());
    let hash = content_hash_of(&lab.current(), &video);
    let unknown = attach_poster(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        None,
        "no-such-memory",
        &hash,
        Zeroizing::new(poster_jpeg(64, 64)),
    )
    .await;
    assert!(matches!(unknown, Err(SessionError::NotFound(_))));
    let wrong_file = attach_poster(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        None,
        &video,
        &"00".repeat(32),
        Zeroizing::new(poster_jpeg(64, 64)),
    )
    .await;
    assert!(matches!(wrong_file, Err(SessionError::NotFound(_))));

    lab.sessions.release_all();
    let locked = attach_poster(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        None,
        &video,
        &hash,
        Zeroizing::new(poster_jpeg(64, 64)),
    )
    .await;
    assert!(locked.is_err());
    assert_eq!(lab.blob_count().await, blobs);
    assert_eq!(super::lab::file_sizes(&lab.world.root).len(), files);
}

#[tokio::test]
async fn two_devices_making_a_poster_at_once_do_not_make_a_conflict() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let video = create_video(&lab, &session, "clip").await;
    let hash = content_hash_of(&lab.current(), &video);
    let base = projected(&lab.current(), &video).clone();
    set_poster(&lab, &video, poster_jpeg(320, 180))
        .await
        .unwrap();

    let other_device = DeviceId::parse("test-device-b").unwrap();
    let other = WriteContext {
        pool: &lab.world.pool,
        dirs: &lab.world.dirs,
        device: &other_device,
    };
    let sealed = seal_with_poster(
        &other,
        &session.key(),
        &base,
        &hash,
        Zeroizing::new(poster_jpeg(960, 540)),
    )
    .await
    .unwrap();
    let mut conn = lab.world.pool.acquire().await.unwrap();
    begin_immediate(&mut conn).await.unwrap();
    store(&mut conn, &sealed.prepared).await.unwrap();
    settle(&mut conn, Ok(())).await.unwrap();
    publish_staged(&lab.world.dirs.attachments, &sealed.prepared.objects).unwrap();
    drop(conn);

    let reopened = lab.reopened().await;
    let memory = projected(&reopened, &video);
    assert_eq!(memory.lineage.versions.len(), 2);
    assert!(!memory.conflicted, "two posters are one content");
    assert!(thumbnail_id_of(&reopened, &video).is_some());
    let mut conn = lab.world.pool.acquire().await.unwrap();
    let key = reopened.key();
    let versions = load_versions(&mut conn, &key).await.unwrap();
    let report = scan_with(&mut conn, &key, &lab.device, &versions)
        .await
        .unwrap();
    assert_eq!(report.opened, 0);
}

#[tokio::test]
async fn moving_a_memory_to_another_vault_carries_its_poster_under_the_new_key() {
    let lab = Lab::protected().await;
    let first = lab.unlock().await;
    let video = create_video(&lab, &first, "clip").await;
    let jpeg = poster_jpeg(320, 180);
    set_poster(&lab, &video, jpeg.clone()).await.unwrap();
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
        &[video.clone()],
    )
    .await
    .unwrap();

    let target = lab.sessions.get(&second_id, None).unwrap();
    let moved = projected(&target, &outcome.moved[0].1);
    let thumbnail_id = card_view(moved)
        .attachments
        .remove(0)
        .thumbnail_id
        .expect("the poster moved along");
    let served = target
        .read_media(&media_context(&lab), &thumbnail_id, None)
        .await
        .unwrap();
    assert_eq!(&served.bytes[..], &jpeg[..]);
    assert_eq!(
        magic_hits(&lab.world.root, &magics_and("poster fixture", &jpeg)),
        Vec::<String>::new()
    );
}

#[tokio::test]
async fn posters_child() {
    let (Ok(root), Ok(vault_id)) = (std::env::var(ROOT_ENV), std::env::var(VAULT_ENV)) else {
        return;
    };
    let world = World::open(Path::new(&root)).await;
    let sessions = Sessions::default();
    let device = crate::sync::versions::DeviceId::parse("test-device-a").unwrap();
    let ctx = WriteContext {
        pool: &world.pool,
        dirs: &world.dirs,
        device: &device,
    };
    let session = unlock_space(&sessions, &world.pool, &vault_id, VAULT_PASSWORD)
        .await
        .unwrap();
    for round in 0u32.. {
        let (kind, mime, name, bytes) = if round % 2 == 0 {
            (
                "video",
                "video/mp4",
                "clip.mp4",
                video_bytes(&format!("r{round}")),
            )
        } else {
            (
                "file",
                "application/pdf",
                "paper.pdf",
                pdf_bytes(&format!("r{round}")),
            )
        };
        let request = crate::vault_stream::UploadRequest {
            name: Some(name.to_string()),
            mime_type: mime.to_string(),
            declared_len: bytes.len() as u64,
        };
        let upload = session
            .uploads
            .begin(session.key(), &world.dirs.attachments, request)
            .unwrap();
        session
            .uploads
            .push(&upload, Zeroizing::new(bytes))
            .unwrap();
        session.uploads.finish(&upload).unwrap();
        let file = crate::vault_write::presealed_file(session.uploads.claim(&upload).unwrap());
        let hash = file.record.content_hash.clone();
        let created = create_memory(
            &ctx,
            &sessions,
            &vault_id,
            None,
            MemoryDraft {
                aggregate: with_file(blank(kind), &file),
                new_files: vec![file],
                tag_spellings: Vec::new(),
            },
        )
        .await
        .unwrap();
        attach_poster(
            &ctx,
            &sessions,
            &vault_id,
            None,
            &created.memory_ids[0],
            &hash,
            Zeroizing::new(poster_jpeg(640, 480)),
        )
        .await
        .unwrap();
        if round == 0 {
            println!("{FIRST_POSTER}");
        }
    }
}

#[tokio::test]
async fn kill_nine_while_posters_are_being_generated_leaves_ciphertext_only() {
    if std::env::var(ROOT_ENV).is_ok() {
        return;
    }
    let lab = Lab::protected().await;
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([
            "vault_write::tests::poster_cases::posters_child",
            "--exact",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(ROOT_ENV, &lab.world.root)
        .env(VAULT_ENV, &lab.vault_id)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if line.contains(FIRST_POSTER) {
                let _ = tx.send(());
                return;
            }
        }
    });
    let ready = rx.recv_timeout(Duration::from_secs(180));
    std::thread::sleep(Duration::from_millis(150));

    child.kill().unwrap();
    child.wait().unwrap();

    ready.expect("the child sealed its first poster");
    assert_eq!(
        lab.world.sentinel_hits(),
        Vec::<String>::new(),
        "after kill -9 during poster generation"
    );
    assert_eq!(
        magic_hits(
            &lab.world.root,
            &magics_and("poster fixture", &poster_jpeg(640, 480))
        ),
        Vec::<String>::new(),
        "after kill -9 during poster generation"
    );
    let survivor = unlock_space(
        &lab.sessions,
        &lab.world.pool,
        &lab.vault_id,
        VAULT_PASSWORD,
    )
    .await
    .unwrap();
    let mut with_poster = 0;
    for memory in survivor.projection.list() {
        for attachment in card_view(memory).attachments {
            if let Some(thumbnail_id) = attachment.thumbnail_id {
                survivor
                    .read_media(&media_context(&lab), &thumbnail_id, None)
                    .await
                    .unwrap();
                with_poster += 1;
            }
        }
    }
    assert!(with_poster >= 1);
}
