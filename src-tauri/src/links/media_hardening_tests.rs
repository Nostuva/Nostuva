//! Regressions found in a security review of direct media links.

use std::path::Path;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use super::*;
use crate::sync::exchange::tests::fixture::{settle, Peer};
use crate::sync::resolution::{resolve_plain, Choice, Outcome, Pick};

const GEOTAGGED_HEIC: &[u8] = include_bytes!("../../fixtures/location/geotagged.heic");

fn ftyp_box(size: u32, major: &[u8; 4], len: usize) -> Vec<u8> {
    let mut bytes = size.to_be_bytes().to_vec();
    bytes.extend_from_slice(b"ftyp");
    bytes.extend_from_slice(major);
    bytes.resize(len.max(bytes.len()), 0);
    bytes.truncate(len);
    bytes
}

#[test]
fn truncated_or_malformed_ftyp_heads_never_panic_and_are_refused() {
    for len in 0..=15 {
        for size in [0, 8, 9, 11, 12, 15, 16, 24, 1024, u32::MAX] {
            assert_eq!(sniff(&ftyp_box(size, b"isom", len)), None, "{len} {size}");
        }
    }
    for size in [12, 18, 2048] {
        assert_eq!(sniff(&ftyp_box(size, b"isom", 64)), None, "{size}");
    }
    assert_eq!(sniff(&ftyp_box(16, b"isom", 16)), Some("video/mp4"));
    assert_eq!(sniff(&ftyp_box(16, b"abcd", 64)), None, "unknown brand");
}

#[test]
fn byte_order_marks_short_frames_and_ftyp_polyglots_are_not_media() {
    for disguised in [
        &b"\xFF\xFE<svg/>"[..],
        b"\xFF\xFE<\0s\0v\0g\0/\0>\0",
        b"\xFF\xFE",
        b"\xFF\xFF",
        b"\xFF\xF0",
        b"\xFF\xF1\x50\x80\0\0",
        b"\xFF\xF1\x7C\x80\x02\x1F\xFC",
        b"\xFF\xFB\xF0\x64",
        b"\xFF\xFB\x9C\x64",
        b"\xFF\xEB\x90\x64",
        b"<!--ftyp<html><script>alert(1)</script>",
    ] {
        assert_eq!(sniff(disguised), None, "{disguised:?}");
    }
}

fn with_only_brand(brand: &[u8; 4]) -> Vec<u8> {
    let mut bytes = GEOTAGGED_HEIC.to_vec();
    for at in [8, 16, 20, 24] {
        bytes[at..at + 4].copy_from_slice(brand);
    }
    bytes
}

#[tokio::test]
async fn every_heif_brand_sniffed_as_an_image_is_scrubbed_by_privacy() {
    assert!(crate::media::location::carries_location(GEOTAGGED_HEIC));
    for strip_all in [false, true] {
        let world = World::new().await;
        crate::privacy::save(
            &world.pool,
            PrivacySettings {
                photo_location: PhotoLocationPolicy::Ask,
                strip_all_metadata: strip_all,
            },
        )
        .await
        .unwrap();
        let staging = tempfile::tempdir().unwrap();
        for (brand, mime) in [
            (b"mif2", "image/heif"),
            (b"miaf", "image/heif"),
            (b"hevm", "image/heic"),
            (b"hevs", "image/heic"),
        ] {
            let bytes = with_only_brand(brand);
            assert_eq!(sniff(&bytes), Some(mime));
            assert!(crate::media::location::carries_location(&bytes));
            let (id, job) = world
                .link(&format!(
                    "https://example.com/{}.heic",
                    String::from_utf8_lossy(brand)
                ))
                .await;
            let promoted = promote(
                &world.pool,
                &world.runtime.attachments,
                &job.request,
                &CaptureCancellation::default(),
                &job.expected,
                downloaded(staging.path(), &bytes).await,
                "https://example.com/photo.heic",
            )
            .await
            .unwrap();
            assert_eq!(promoted, Promotion::Promoted { mime_type: mime });
            let (_, stored) = world.stored_file(&id).await.unwrap();
            assert!(
                !crate::media::location::carries_location(&stored),
                "{brand:?} strip_all={strip_all}"
            );
        }
    }
}

#[test]
fn file_names_refuse_dot_segments_nul_and_control_characters() {
    for url in [
        "https://example.com/files/..",
        "https://example.com/files/%2e%2e",
        "https://example.com/files/.",
        "https://example.com/files/%00",
        "https://example.com/files/clip%00.mp4",
        "https://example.com/files/a%0Ab.mp4",
        "https://example.com/files/%1B%5B31m.mp4",
        "https://example.com/files/a%2Fb.mp4",
        "https://example.com/files/a%5Cb.mp4",
    ] {
        assert_eq!(file_name(url, "video/mp4"), "download.mp4", "{url}");
    }
    for (mime, name) in [
        ("video/x-matroska", "download.mkv"),
        ("video/x-msvideo", "download.avi"),
        ("video/quicktime", "download.mov"),
        ("audio/mpeg", "download.mp3"),
        ("audio/mp4", "download.m4a"),
        ("image/jpeg", "download.jpg"),
    ] {
        assert_eq!(file_name("https://example.com/", mime), name);
    }
}

fn library_files(attachments: &Path) -> Vec<std::path::PathBuf> {
    fn walk(directory: &Path, found: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(directory).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, found);
            } else {
                found.push(path);
            }
        }
    }
    let mut found = Vec::new();
    walk(attachments, &mut found);
    found
}

#[tokio::test]
async fn a_promotion_that_fails_before_commit_leaves_no_files_behind() {
    let world = World::new().await;
    sqlx::query("CREATE TRIGGER fail_promotion BEFORE UPDATE OF type ON memories BEGIN SELECT RAISE(ABORT, 'promotion failed'); END")
        .execute(&world.pool)
        .await
        .unwrap();
    let staging = tempfile::tempdir().unwrap();
    for (bytes, url) in [
        (MP4, "https://example.com/clip.mp4"),
        (GEOTAGGED_JPEG, "https://example.com/photo.jpg"),
    ] {
        let (id, job) = world.link(url).await;
        let error = promote(
            &world.pool,
            &world.runtime.attachments,
            &job.request,
            &CaptureCancellation::default(),
            &job.expected,
            downloaded(staging.path(), bytes).await,
            url,
        )
        .await
        .unwrap_err();
        assert!(error.contains("promotion failed"), "{error}");
        assert_eq!(world.memory(&id).await.0, "link");
        assert_eq!(
            library_files(&world.runtime.attachments),
            Vec::<std::path::PathBuf>::new()
        );
    }
    let rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM attachments")
        .fetch_one(&world.pool)
        .await
        .unwrap();
    assert_eq!(rows, 0);
}

#[tokio::test]
async fn a_rolled_back_promotion_removes_the_plain_copy_it_staged_for_a_missing_file() {
    let world = World::new().await;
    let staging = tempfile::tempdir().unwrap();
    let attachments = &world.runtime.attachments;
    let (_, first) = world.link("https://example.com/clip.mp4").await;
    let promote_clip = |job: PendingJob, url: &'static str| {
        let staging = staging.path().to_path_buf();
        let world = &world;
        async move {
            let path = downloaded(&staging, MP4).await;
            promote(
                &world.pool,
                &world.runtime.attachments,
                &job.request,
                &CaptureCancellation::default(),
                &job.expected,
                path,
                url,
            )
            .await
        }
    };
    promote_clip(first, "https://example.com/clip.mp4")
        .await
        .unwrap();
    let (attachment_id, relpath): (String, String) =
        sqlx::query_as("SELECT id, storage_relpath FROM attachments")
            .fetch_one(&world.pool)
            .await
            .unwrap();
    std::fs::remove_file(attachments.join(relpath)).unwrap();
    sqlx::query("CREATE TRIGGER fail_promotion BEFORE UPDATE OF type ON memories BEGIN SELECT RAISE(ABORT, 'promotion failed'); END")
        .execute(&world.pool)
        .await
        .unwrap();
    let (_, second) = world.link("https://example.com/again.mp4").await;
    let error = promote_clip(second, "https://example.com/again.mp4")
        .await
        .unwrap_err();
    assert!(error.contains("promotion failed"), "{error}");
    let staged = crate::vault_files::restore_path(attachments, &attachment_id).unwrap();
    assert!(!staged.exists(), "{} was left behind", staged.display());
    assert_eq!(library_files(attachments), Vec::<std::path::PathBuf>::new());
}

#[tokio::test]
async fn a_video_is_streamed_into_the_library_byte_for_byte() {
    let world = World::new().await;
    let staging = tempfile::tempdir().unwrap();
    let (id, job) = world.link("https://example.com/clip.mp4").await;
    let path = downloaded(staging.path(), MP4).await;
    let promoted = promote(
        &world.pool,
        &world.runtime.attachments,
        &job.request,
        &CaptureCancellation::default(),
        &job.expected,
        path.clone(),
        "https://example.com/clip.mp4",
    )
    .await
    .unwrap();
    assert_eq!(
        promoted,
        Promotion::Promoted {
            mime_type: "video/mp4"
        }
    );
    let (_, stored) = world.stored_file(&id).await.unwrap();
    assert_eq!(stored, MP4);
    let (hash, size): (String, i64) =
        sqlx::query_as("SELECT content_hash, byte_size FROM attachments")
            .fetch_one(&world.pool)
            .await
            .unwrap();
    assert_eq!(hash, crate::commands::ingest::compute_hash(MP4));
    assert_eq!(size, MP4.len() as i64);
}

#[tokio::test]
async fn promotion_clears_captions_and_colours_of_an_earlier_page_capture() {
    let world = World::new().await;
    let staging = tempfile::tempdir().unwrap();
    let (id, job) = world.link("https://example.com/photo.jpg").await;
    sqlx::query("INSERT INTO memory_signals (id, memory_id, signal_type, producer, data_json) VALUES ('caption-1', $1, 'caption', 'test', '{}'), ('color-1', $1, 'color', 'test', '{}')")
        .bind(&id)
        .execute(&world.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO memory_colors (memory_id, signal_id, lab_l, lab_a, lab_b, weight) VALUES ($1, 'color-1', 50, 0, 0, 1.0)")
        .bind(&id)
        .execute(&world.pool)
        .await
        .unwrap();
    promote(
        &world.pool,
        &world.runtime.attachments,
        &job.request,
        &CaptureCancellation::default(),
        &job.expected,
        downloaded(staging.path(), GEOTAGGED_JPEG).await,
        "https://example.com/photo.jpg",
    )
    .await
    .unwrap();
    for table in ["memory_signals", "memory_colors"] {
        let left: i64 = sqlx::query_scalar(&format!(
            "SELECT COUNT(*) FROM {table} WHERE memory_id = $1"
        ))
        .bind(&id)
        .fetch_one(&world.pool)
        .await
        .unwrap();
        assert_eq!(left, 0, "{table}");
    }
}

/// Serves the page fetch, then runs `during_download` before answering the file download.
async fn serve_changing<F, Fut>(body: &'static [u8], during_download: F) -> String
where
    F: Fn() -> Fut + Send + Sync + 'static,
    Fut: std::future::Future<Output = ()> + Send,
{
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/files/photo.jpg", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let mut requests = 0;
        while let Ok((mut stream, _)) = listener.accept().await {
            requests += 1;
            let mut request = [0; 4096];
            let _ = stream.read(&mut request).await;
            if requests == 2 {
                during_download().await;
            }
            let head = format!("HTTP/1.1 200 OK\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            let _ = stream.write_all(head.as_bytes()).await;
            let _ = stream.write_all(body).await;
        }
    });
    url
}

/// A link on a platform with screenshots, so its capture stage is pending too.
async fn capturable_link(world: &World, url: &str) -> (String, PendingJob) {
    let link = crate::links::store::create_with_capture_support(
        &world.pool,
        CreateLinkInput {
            url: url.into(),
            request_id: None,
            space_id: None,
        },
        true,
    )
    .await
    .unwrap();
    let job = queue::reload(&world.pool, &link.job.unwrap().job_id)
        .await
        .unwrap()
        .unwrap();
    (link.memory_id, job)
}

async fn job_row(pool: &sqlx::SqlitePool, id: &str) -> (String, String, Option<String>) {
    sqlx::query_as(
        "SELECT fetch_state, capture_state, last_error FROM link_capture_jobs WHERE memory_id = $1",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn a_changed_source_disables_both_stages_and_privacy_off_defers_without_a_message() {
    let world = World::new().await;
    let pool = world.pool.clone();
    let url = serve_changing(GEOTAGGED_JPEG, move || {
        let pool = pool.clone();
        async move {
            sqlx::query("UPDATE memories SET payload_json = json_set(payload_json, '$.fetchedAt', 5) WHERE type = 'link'")
                .execute(&pool)
                .await
                .unwrap();
        }
    })
    .await;
    let (id, job) = capturable_link(&world, &url).await;
    assert!(job.capture, "the link also waits for a screenshot");
    assert!(matches!(
        world.run(job, CaptureCancellation::default()).await,
        ProcessOutcome::Complete
    ));
    assert_eq!(world.memory(&id).await.0, "link");
    let (fetch, capture, error) = job_row(&world.pool, &id).await;
    assert_eq!((fetch.as_str(), capture.as_str()), ("disabled", "disabled"));
    assert_eq!(
        error.as_deref(),
        Some("Link changed. Capture again to refresh it.")
    );

    let world = World::new().await;
    let pool = world.pool.clone();
    let url = serve_changing(GEOTAGGED_JPEG, move || {
        let pool = pool.clone();
        async move {
            crate::app_meta::write_meta(&pool, crate::links::store::FETCH_ENABLED_KEY, "false")
                .await
                .unwrap();
        }
    })
    .await;
    let (id, job) = capturable_link(&world, &url).await;
    assert!(matches!(
        world.run(job, CaptureCancellation::default()).await,
        ProcessOutcome::Deferred(None)
    ));
    assert_eq!(world.memory(&id).await.0, "link");
    let (fetch, capture, error) = job_row(&world.pool, &id).await;
    assert_eq!((fetch.as_str(), capture.as_str()), ("pending", "pending"));
    assert_eq!(error, None);
    assert_eq!(world.leftover_downloads(), 0);
}

#[tokio::test]
async fn a_stalled_download_backs_off_through_the_retry_queue() {
    let world = World::new().await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/live.mp3", listener.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            tokio::spawn(async move {
                let mut request = [0; 4096];
                let _ = stream.read(&mut request).await;
                let head =
                    "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nConnection: close\r\n\r\n";
                let _ = stream.write_all(head.as_bytes()).await;
                while stream.write_all(b"\xFF").await.is_ok() {
                    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                }
            });
        }
    });
    let (id, job) = world.link(&url).await;
    let cancellation = CaptureCancellation::default();
    let fetch =
        crate::link_details::PageFetchSession::for_saved_url(&job.request.url, &cancellation)
            .await
            .unwrap()
            .with_media_pace(crate::link_details::DownloadPace {
                deadline: std::time::Duration::from_secs(60),
                grace: std::time::Duration::from_millis(300),
                min_bytes_per_second: 1024,
            });
    let outcome = run_with_fetch(&world.runtime, &world.pool, job, cancellation, &fetch)
        .await
        .unwrap();
    fetch.finish().await.unwrap();
    assert!(
        matches!(outcome, ProcessOutcome::Complete),
        "not left pending"
    );
    let job = world.job(&id).await;
    assert_eq!(job.fetch_state, LinkJobState::Retry);
    assert_eq!(job.attempts, 1);
    assert!(job
        .retry_at
        .is_some_and(|at| at > chrono::Utc::now().timestamp_millis()));
    assert_eq!(world.leftover_downloads(), 0);
}

async fn shared_link(a: &Peer, b: &Peer, url: &str) -> (String, PendingJob) {
    let link = crate::links::store::create_with_capture_support(
        a.pool(),
        CreateLinkInput {
            url: url.into(),
            request_id: None,
            space_id: None,
        },
        false,
    )
    .await
    .unwrap();
    settle(a, b).await;
    let job = queue::reload(a.pool(), &link.job.unwrap().job_id)
        .await
        .unwrap()
        .unwrap();
    (link.memory_id, job)
}

async fn promote_on(peer: &Peer, job: &PendingJob, url: &str) {
    let staging = tempfile::tempdir().unwrap();
    let promoted = promote(
        peer.pool(),
        &peer.attachments(),
        &job.request,
        &CaptureCancellation::default(),
        &job.expected,
        downloaded(staging.path(), GEOTAGGED_JPEG).await,
        url,
    )
    .await
    .unwrap();
    assert_eq!(
        promoted,
        Promotion::Promoted {
            mime_type: "image/jpeg"
        }
    );
}

async fn the_conflict(peer: &Peer) -> crate::sync::versions::Conflict {
    let mut conn = peer.pool().acquire().await.unwrap();
    let mut open = crate::sync::versions::open_conflicts(&mut conn)
        .await
        .unwrap();
    assert_eq!(open.len(), 1, "{}", peer.name);
    open.remove(0)
}

async fn choose(peer: &Peer, choice: Choice) -> Option<String> {
    let found = the_conflict(peer).await;
    match resolve_plain(
        peer.pool(),
        &peer.id,
        Pick {
            conflict_id: &found.conflict_id,
            expected_local: &found.local_version_id,
            expected_remote: &found.remote_version_id,
            choice,
        },
    )
    .await
    .unwrap()
    {
        Outcome::Resolved { resolution } => resolution.copy_memory_id,
        Outcome::Stale { .. } => panic!("the choice was stale"),
    }
}

async fn kind_of(peer: &Peer, id: &str) -> Option<String> {
    sqlx::query_scalar("SELECT type FROM memories WHERE id = $1")
        .bind(id)
        .fetch_optional(peer.pool())
        .await
        .unwrap()
}

async fn image_files_present(peer: &Peer) -> bool {
    let relpaths: Vec<String> = sqlx::query_scalar(
        "SELECT a.storage_relpath FROM memory_attachments ma JOIN memories m ON m.id = ma.memory_id JOIN attachments a ON a.id = ma.attachment_id WHERE m.type = 'image'",
    )
    .fetch_all(peer.pool())
    .await
    .unwrap();
    !relpaths.is_empty()
        && relpaths
            .iter()
            .all(|relpath| peer.attachments().join(relpath).is_file())
}

#[tokio::test]
async fn a_user_edit_on_one_device_and_promotion_on_another_keep_both_until_chosen() {
    let a = Peer::new("device-a").await;
    let b = Peer::new("device-b").await;
    let url = "https://example.com/files/photo.jpg";
    let (id, job) = shared_link(&a, &b, url).await;
    b.exec(&format!(
        "UPDATE memories SET title = 'Title from B', body = 'Note from B' WHERE id = '{id}'"
    ))
    .await;
    promote_on(&a, &job, url).await;
    settle(&a, &b).await;
    for peer in [&a, &b] {
        assert_eq!(peer.open_conflicts().await, 1, "{}", peer.name);
    }
    assert_eq!(choose(&b, Choice::Theirs).await, None);
    settle(&a, &b).await;
    for peer in [&a, &b] {
        assert_eq!(peer.open_conflicts().await, 0, "{}", peer.name);
        assert_eq!(
            kind_of(peer, &id).await.as_deref(),
            Some("image"),
            "{}",
            peer.name
        );
        assert!(image_files_present(peer).await, "{}", peer.name);
        assert_eq!(
            peer.count("SELECT COUNT(*) FROM link_capture_jobs").await,
            0
        );
    }
    assert_eq!(a.aggregate_bytes(&id).await, b.aggregate_bytes(&id).await);
}

#[tokio::test]
async fn keeping_both_promoted_versions_makes_a_second_image_memory() {
    let a = Peer::new("device-a").await;
    let b = Peer::new("device-b").await;
    let url = "https://example.com/files/photo.jpg";
    let (id, job) = shared_link(&a, &b, url).await;
    let on_b = crate::links::store::request_capture(b.pool(), &id)
        .await
        .unwrap();
    let job_b = queue::reload(b.pool(), &on_b.job.unwrap().job_id)
        .await
        .unwrap()
        .unwrap();
    promote_on(&a, &job, url).await;
    promote_on(&b, &job_b, url).await;
    settle(&a, &b).await;
    let copy = choose(&a, Choice::Both).await.expect("a copy");
    settle(&a, &b).await;
    for peer in [&a, &b] {
        assert_eq!(peer.open_conflicts().await, 0, "{}", peer.name);
        assert_eq!(kind_of(peer, &id).await.as_deref(), Some("image"));
        assert_eq!(kind_of(peer, &copy).await.as_deref(), Some("image"));
        assert!(image_files_present(peer).await, "{}", peer.name);
    }
}

#[tokio::test]
async fn deleting_the_link_while_another_device_promotes_it_is_an_ordinary_edit_delete_conflict() {
    let a = Peer::new("device-a").await;
    let b = Peer::new("device-b").await;
    let url = "https://example.com/files/photo.jpg";
    let (id, job) = shared_link(&a, &b, url).await;
    let ids = vec![id.clone()];
    crate::trash::trash_memories(b.pool(), &ids, 1)
        .await
        .unwrap();
    let vectors = crate::vectors::VectorIndex::new();
    let attachments = b.attachments();
    crate::trash::delete_permanently(
        &crate::trash::TrashEnv {
            pool: b.pool(),
            attachments_dir: &attachments,
            vectors: &vectors,
        },
        crate::trash::Selection::Ids(&ids),
    )
    .await
    .unwrap();
    promote_on(&a, &job, url).await;
    settle(&a, &b).await;
    // An ordinary edit/delete conflict: each device keeps its own side until one is chosen.
    assert_eq!(kind_of(&a, &id).await.as_deref(), Some("image"));
    assert_eq!(kind_of(&b, &id).await, None);
    for peer in [&a, &b] {
        assert_eq!(peer.open_conflicts().await, 1, "{}", peer.name);
        assert_eq!(
            peer.count("SELECT COUNT(*) FROM link_capture_jobs").await,
            0
        );
    }
    assert_eq!(choose(&b, Choice::Theirs).await, None);
    settle(&a, &b).await;
    for peer in [&a, &b] {
        assert_eq!(peer.open_conflicts().await, 0, "{}", peer.name);
        assert_eq!(
            kind_of(peer, &id).await.as_deref(),
            Some("image"),
            "{}",
            peer.name
        );
        assert!(image_files_present(peer).await, "{}", peer.name);
    }
}
