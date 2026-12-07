use std::path::{Path, PathBuf};
use std::sync::Mutex;

use sqlx::SqlitePool;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use super::*;
use crate::links::capture::CaptureCancellation;
use crate::links::model::{CreateLinkInput, LinkDisabledReason, LinkJobState};
use crate::links::process::{run_with_fetch, JobRuntime, ProcessOutcome};
use crate::links::queue::{self, PendingJob};
use crate::privacy::{PhotoLocationPolicy, PrivacySettings};

#[path = "media_hardening_tests.rs"]
mod hardening;

const GEOTAGGED_JPEG: &[u8] = include_bytes!("../../fixtures/location/geotagged.jpg");
const MP4: &[u8] = include_bytes!("../../fixtures/location/date-original.mp4");
const PDF: &[u8] =
    b"%PDF-1.4\n1 0 obj << /Type /Catalog >> endobj\ntrailer << /Root 1 0 R >>\n%%EOF\n";
const MP3: &[u8] = b"ID3\x04\x00\x00\x00\x00\x00\x00\xFF\xFB\x90\x64\x00\x00\x00\x00audio frames";

#[test]
fn sniffing_trusts_bytes_not_names_and_refuses_markup() {
    let mut mkv = b"\x1A\x45\xDF\xA3\x01\x00\x00\x00\x00\x00\x00\x1F\x42\x86\x81\x01".to_vec();
    let mut webm = mkv.clone();
    mkv.extend_from_slice(b"\x42\x82\x88matroska");
    webm.extend_from_slice(b"\x42\x82\x84webm");
    let ftyp = |major: &[u8; 4], compatible: &[u8]| {
        let mut bytes = ((16 + compatible.len()) as u32).to_be_bytes().to_vec();
        bytes.extend_from_slice(b"ftyp");
        bytes.extend_from_slice(major);
        bytes.extend_from_slice(&[0, 0, 0, 0]);
        bytes.extend_from_slice(compatible);
        bytes
    };
    for (bytes, expected) in [
        (GEOTAGGED_JPEG.to_vec(), "image/jpeg"),
        (b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec(), "image/png"),
        (b"GIF89a\x01\0\x01\0".to_vec(), "image/gif"),
        (b"RIFF\0\0\0\0WEBPVP8 ".to_vec(), "image/webp"),
        (b"II*\0\x08\0\0\0".to_vec(), "image/tiff"),
        (ftyp(b"heic", b"mif1heic"), "image/heic"),
        (ftyp(b"mif1", b"mif1avif"), "image/avif"),
        (ftyp(b"mif1", b"mif1"), "image/heif"),
        (PDF.to_vec(), "application/pdf"),
        (MP3.to_vec(), "audio/mpeg"),
        (b"\xFF\xFB\x90\x64\0\0".to_vec(), "audio/mpeg"),
        (b"\xFF\xF1\x50\x80\x02\x1F\xFC".to_vec(), "audio/aac"),
        (b"fLaC\0\0\0\x22".to_vec(), "audio/flac"),
        (b"OggS\0\x02".to_vec(), "audio/ogg"),
        (b"RIFF\0\0\0\0WAVEfmt ".to_vec(), "audio/wav"),
        (ftyp(b"M4A ", b"M4A isom"), "audio/mp4"),
        (MP4.to_vec(), "video/mp4"),
        (ftyp(b"qt  ", b"qt  "), "video/quicktime"),
        (ftyp(b"3gp4", b"isom"), "video/3gpp"),
        (webm, "video/webm"),
        (mkv, "video/x-matroska"),
        (b"RIFF\0\0\0\0AVI LIST".to_vec(), "video/x-msvideo"),
    ] {
        assert_eq!(sniff(&bytes), Some(expected), "{expected}");
    }
    for disguised in [
        &b"<!DOCTYPE html><html><body>not a photo</body></html>"[..],
        b"<html><script>alert(1)</script>",
        b"<svg xmlns=\"http://www.w3.org/2000/svg\"><script>alert(1)</script></svg>",
        b"<?xml version=\"1.0\"?><svg xmlns=\"http://www.w3.org/2000/svg\"/>",
        b"\xEF\xBB\xBF<svg/>",
        b"  \n<script>fetch('/')</script>",
        b"{\"json\": true}",
        b"#!/bin/sh\nrm -rf /",
        b"MZ\x90\0",
        b"PK\x03\x04",
        b"",
    ] {
        assert_eq!(
            sniff(disguised),
            None,
            "{:?}",
            String::from_utf8_lossy(disguised)
        );
    }
}

#[test]
fn file_names_come_from_the_final_url_path() {
    assert_eq!(
        file_name(
            "https://example.com/files/My%20Report.pdf?x=1",
            "application/pdf"
        ),
        "My Report.pdf"
    );
    assert_eq!(
        file_name("https://example.com/", "image/png"),
        "download.png"
    );
    assert_eq!(
        file_name("https://example.com/a%2Fb", "image/png"),
        "download.png"
    );
}

struct Runtime {
    attachments: PathBuf,
    downloads: PathBuf,
    promoted: Mutex<Vec<(String, String)>>,
}

#[async_trait::async_trait]
impl JobRuntime for Runtime {
    fn directory(&self) -> Result<PathBuf, String> {
        Ok(self.attachments.clone())
    }
    fn download_dir(&self) -> Result<PathBuf, String> {
        Ok(self.downloads.clone())
    }
    fn capture_supported(&self) -> Option<bool> {
        None
    }
    fn requires_https(&self) -> bool {
        false
    }
    fn changed(&self, _: &str) {}
    async fn analysis(&self, _: &SqlitePool, _: &PendingJob, _: bool) -> Result<(), String> {
        Ok(())
    }
    async fn capture(
        &self,
        _: crate::links::capture::CaptureRequest,
        _: crate::links::browser::AutomaticCapturePolicy,
        _: CaptureCancellation,
    ) -> Result<crate::links::capture::CaptureOutput, String> {
        Err("No capture in direct media tests".into())
    }
    async fn promoted(&self, _: &SqlitePool, memory_id: &str, mime: &str) -> Result<(), String> {
        self.promoted
            .lock()
            .unwrap()
            .push((memory_id.into(), mime.into()));
        Ok(())
    }
}

struct World {
    pool: SqlitePool,
    runtime: Runtime,
    _directory: tempfile::TempDir,
}

impl World {
    async fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let pool = crate::testing::migrated_pool(&directory.path().join("library.db")).await;
        let runtime = Runtime {
            attachments: directory.path().join("attachments"),
            downloads: directory.path().join("downloads"),
            promoted: Mutex::new(Vec::new()),
        };
        std::fs::create_dir_all(&runtime.attachments).unwrap();
        Self {
            pool,
            runtime,
            _directory: directory,
        }
    }

    async fn link(&self, url: &str) -> (String, PendingJob) {
        let link = crate::links::store::create_with_capture_support(
            &self.pool,
            CreateLinkInput {
                url: url.into(),
                request_id: None,
                space_id: None,
            },
            false,
        )
        .await
        .unwrap();
        let job = queue::reload(&self.pool, &link.job.unwrap().job_id)
            .await
            .unwrap()
            .unwrap();
        (link.memory_id, job)
    }

    async fn run(&self, job: PendingJob, cancellation: CaptureCancellation) -> ProcessOutcome {
        let fetch =
            crate::link_details::PageFetchSession::for_saved_url(&job.request.url, &cancellation)
                .await
                .unwrap();
        let outcome = run_with_fetch(&self.runtime, &self.pool, job, cancellation, &fetch)
            .await
            .unwrap();
        fetch.finish().await.unwrap();
        outcome
    }

    async fn memory(&self, id: &str) -> (String, Option<String>, Option<String>, Option<String>) {
        sqlx::query_as("SELECT type, source_url, title, payload_json FROM memories WHERE id = $1")
            .bind(id)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn stored_file(&self, id: &str) -> Option<(String, Vec<u8>)> {
        let row: Option<(String, String)> = sqlx::query_as(
            "SELECT a.mime_type, a.storage_relpath FROM memory_attachments ma JOIN attachments a ON a.id = ma.attachment_id WHERE ma.memory_id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .unwrap();
        row.map(|(mime, relpath)| {
            (
                mime,
                std::fs::read(self.runtime.attachments.join(relpath)).unwrap(),
            )
        })
    }

    async fn jobs(&self) -> i64 {
        sqlx::query_scalar("SELECT COUNT(*) FROM link_capture_jobs")
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    fn leftover_downloads(&self) -> usize {
        std::fs::read_dir(&self.runtime.downloads)
            .map(|entries| entries.count())
            .unwrap_or(0)
    }

    async fn job(&self, id: &str) -> crate::links::model::LinkJob {
        crate::links::store::get(&self.pool, id)
            .await
            .unwrap()
            .job
            .unwrap()
    }
}

/// Serves `head` and then `body` to every connection, as a static file host would.
async fn serve(content_type: &'static str, body: Vec<u8>, length: bool) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/files/photo.bin", listener.local_addr().unwrap());
    let body = std::sync::Arc::new(body);
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let body = body.clone();
            tokio::spawn(async move {
                let mut request = [0; 4096];
                let _ = stream.read(&mut request).await;
                let length = if length {
                    format!("Content-Length: {}\r\n", body.len())
                } else {
                    String::new()
                };
                let head = format!("HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\n{length}Connection: close\r\n\r\n");
                let _ = stream.write_all(head.as_bytes()).await;
                let _ = stream.write_all(&body).await;
            });
        }
    });
    url
}

#[tokio::test]
async fn direct_image_pdf_audio_and_video_links_become_native_memories_with_their_source() {
    let world = World::new().await;
    for (content_type, bytes, kind, mime) in [
        ("image/jpeg", GEOTAGGED_JPEG, "image", "image/jpeg"),
        ("application/pdf", PDF, "document", "application/pdf"),
        ("audio/mpeg", MP3, "audio", "audio/mpeg"),
        ("application/octet-stream", MP4, "video", "video/mp4"),
    ] {
        let url = serve(content_type, bytes.to_vec(), true).await;
        let (id, job) = world.link(&url).await;
        assert!(matches!(
            world.run(job, CaptureCancellation::default()).await,
            ProcessOutcome::Complete
        ));
        let (memory_type, source_url, title, payload) = world.memory(&id).await;
        assert_eq!(memory_type, kind, "{content_type}");
        assert_eq!(source_url.as_deref(), Some(url.as_str()));
        let (stored_mime, stored) = world.stored_file(&id).await.unwrap();
        assert_eq!(stored_mime, mime);
        if kind == "image" {
            assert!(!crate::media::location::carries_location(&stored));
            assert!(payload.is_none());
        } else {
            assert_eq!(stored, bytes);
        }
        if kind == "document" {
            assert_eq!(title.as_deref(), Some("photo.bin"));
            assert!(payload
                .unwrap()
                .contains("\"mime_type\":\"application/pdf\""));
        }
        assert!(world
            .runtime
            .promoted
            .lock()
            .unwrap()
            .contains(&(id.clone(), mime.to_string())));
    }
    assert_eq!(world.jobs().await, 0, "promotion leaves no link job behind");
    assert_eq!(world.leftover_downloads(), 0);
    let thumbs: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM attachment_thumbs")
        .fetch_one(&world.pool)
        .await
        .unwrap();
    assert_eq!(thumbs, 1, "the photo gets the normal import thumbnail");
}

#[tokio::test]
async fn a_photo_keeps_its_location_only_when_privacy_always_keeps_it() {
    let world = World::new().await;
    crate::privacy::save(
        &world.pool,
        PrivacySettings {
            photo_location: PhotoLocationPolicy::Keep,
            strip_all_metadata: false,
        },
    )
    .await
    .unwrap();
    let url = serve("image/jpeg", GEOTAGGED_JPEG.to_vec(), false).await;
    let (id, job) = world.link(&url).await;
    world.run(job, CaptureCancellation::default()).await;
    assert_eq!(world.memory(&id).await.0, "image");
    let (_, stored) = world.stored_file(&id).await.unwrap();
    assert_eq!(stored, GEOTAGGED_JPEG);
}

#[tokio::test]
async fn disguised_markup_claiming_to_be_a_photo_stays_a_plain_link() {
    let world = World::new().await;
    for body in [
        &b"<!doctype html><title>Login</title><script>steal()</script>"[..],
        b"<svg xmlns=\"http://www.w3.org/2000/svg\" onload=\"alert(1)\"/>",
    ] {
        let url = serve("image/jpeg", body.to_vec(), true).await;
        let (id, job) = world.link(&url).await;
        world.run(job, CaptureCancellation::default()).await;
        assert_eq!(world.memory(&id).await.0, "link");
        assert!(world.stored_file(&id).await.is_none());
        let job = world.job(&id).await;
        assert_eq!(job.fetch_state, LinkJobState::Disabled);
        assert_eq!(job.disabled_reason, Some(LinkDisabledReason::NonHtml));
    }
    assert_eq!(world.leftover_downloads(), 0);
}

#[tokio::test]
async fn a_file_over_500_mib_is_refused_announced_or_streamed_and_its_partial_file_removed() {
    let world = World::new().await;
    let announced = {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/huge.mp4", listener.local_addr().unwrap());
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let mut request = [0; 4096];
                let _ = stream.read(&mut request).await;
                let head = format!("HTTP/1.1 200 OK\r\nContent-Type: video/mp4\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", MAX_DOWNLOAD_BYTES + 1);
                let _ = stream.write_all(head.as_bytes()).await;
            }
        });
        url
    };
    let streamed = {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/huge.mp4", listener.local_addr().unwrap());
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                tokio::spawn(async move {
                    let mut request = [0; 4096];
                    let _ = stream.read(&mut request).await;
                    let head =
                        "HTTP/1.1 200 OK\r\nContent-Type: video/mp4\r\nConnection: close\r\n\r\n";
                    if stream.write_all(head.as_bytes()).await.is_err() {
                        return;
                    }
                    let chunk = vec![0u8; 1 << 20];
                    for _ in 0..=MAX_DOWNLOAD_BYTES / (1 << 20) {
                        if stream.write_all(&chunk).await.is_err() {
                            return;
                        }
                    }
                });
            }
        });
        url
    };
    for url in [announced, streamed] {
        let (id, job) = world.link(&url).await;
        world.run(job, CaptureCancellation::default()).await;
        assert_eq!(world.memory(&id).await.0, "link");
        let job = world.job(&id).await;
        assert_eq!(job.disabled_reason, Some(LinkDisabledReason::TooLarge));
        assert_eq!(world.leftover_downloads(), 0, "{url}");
    }
}

#[tokio::test]
async fn a_private_address_is_never_contacted_and_stays_a_plain_link() {
    let world = World::new().await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/photo.jpg", listener.local_addr().unwrap());
    let (id, job) = world.link(&url).await;
    let cancellation = CaptureCancellation::default();
    let fetch = crate::link_details::PageFetchSession::public_only(&job.request.url, &cancellation)
        .unwrap();
    run_with_fetch(&world.runtime, &world.pool, job, cancellation, &fetch)
        .await
        .unwrap();
    fetch.finish().await.unwrap();
    let contacted =
        tokio::time::timeout(std::time::Duration::from_millis(200), listener.accept()).await;
    assert!(contacted.is_err(), "the private listener was contacted");
    assert_eq!(world.memory(&id).await.0, "link");
    assert_eq!(
        world.job(&id).await.disabled_reason,
        Some(LinkDisabledReason::PrivateAddress)
    );
}

#[tokio::test]
async fn cancelling_or_switching_privacy_off_mid_download_removes_the_partial_file() {
    let world = World::new().await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/slow.mp4", listener.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            tokio::spawn(async move {
                let mut request = [0; 4096];
                let _ = stream.read(&mut request).await;
                let head = "HTTP/1.1 200 OK\r\nContent-Type: video/mp4\r\nContent-Length: 10000000\r\nConnection: close\r\n\r\n";
                let _ = stream.write_all(head.as_bytes()).await;
                let _ = stream.write_all(MP4).await;
                tokio::time::sleep(std::time::Duration::from_secs(30)).await;
            });
        }
    });
    for privacy_off in [false, true] {
        let (id, job) = world.link(&url).await;
        let cancellation = CaptureCancellation::default();
        let running = world.run(job, cancellation.clone());
        tokio::pin!(running);
        let downloads = world.runtime.downloads.clone();
        let partial_written = async {
            loop {
                if partial_bytes(&downloads) > 0 {
                    return;
                }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
        };
        tokio::select! {
            _ = &mut running => panic!("the stalled download finished"),
            _ = partial_written => {}
        }
        if privacy_off {
            crate::app_meta::write_meta(
                &world.pool,
                crate::links::store::FETCH_ENABLED_KEY,
                "false",
            )
            .await
            .unwrap();
        }
        cancellation.cancel();
        assert!(matches!(running.await, ProcessOutcome::Deferred(None)));
        assert_eq!(world.leftover_downloads(), 0);
        assert_eq!(world.memory(&id).await.0, "link");
        assert!(world.stored_file(&id).await.is_none());
        let stored_state: String =
            sqlx::query_scalar("SELECT fetch_state FROM link_capture_jobs WHERE memory_id = $1")
                .bind(&id)
                .fetch_one(&world.pool)
                .await
                .unwrap();
        assert_eq!(stored_state, "pending", "the download resumes later");
    }
}

fn partial_bytes(directory: &Path) -> u64 {
    std::fs::read_dir(directory)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.metadata().ok())
        .map(|metadata| metadata.len())
        .sum()
}

async fn downloaded(directory: &Path, bytes: &[u8]) -> PathBuf {
    let path = directory.join("downloaded.part");
    tokio::fs::write(&path, bytes).await.unwrap();
    path
}

#[tokio::test]
async fn promotion_rechecks_privacy_source_and_deletion_inside_the_commit() {
    let world = World::new().await;
    let staging = tempfile::tempdir().unwrap();
    let promote_now = |job: &PendingJob, path: PathBuf| {
        let request = job.request.clone();
        let expected = job.expected.clone();
        let pool = world.pool.clone();
        let attachments = world.runtime.attachments.clone();
        async move {
            promote(
                &pool,
                &attachments,
                &request,
                &CaptureCancellation::default(),
                &expected,
                path,
                "https://example.com/photo.jpg",
            )
            .await
            .unwrap()
        }
    };

    let (privacy_id, job) = world.link("https://example.com/a.jpg").await;
    crate::app_meta::write_meta(&world.pool, crate::links::store::FETCH_ENABLED_KEY, "false")
        .await
        .unwrap();
    let path = downloaded(staging.path(), GEOTAGGED_JPEG).await;
    assert_eq!(promote_now(&job, path).await, Promotion::NotAdmitted);
    crate::app_meta::write_meta(&world.pool, crate::links::store::FETCH_ENABLED_KEY, "true")
        .await
        .unwrap();

    let (changed_id, job) = world.link("https://example.com/b.jpg").await;
    let current = crate::links::store::get(&world.pool, &changed_id)
        .await
        .unwrap();
    crate::links::store::update(
        &world.pool,
        crate::links::model::UpdateLinkInput {
            memory_id: changed_id.clone(),
            expected_source_url: current.source_url.clone(),
            expected_title: None,
            expected_description: None,
            url: "https://example.com/other.jpg".into(),
            title: None,
            description: None,
        },
    )
    .await
    .unwrap();
    let path = downloaded(staging.path(), GEOTAGGED_JPEG).await;
    assert_eq!(promote_now(&job, path).await, Promotion::SourceChanged);

    let (deleted_id, job) = world.link("https://example.com/c.jpg").await;
    sqlx::query("UPDATE memories SET deleted_at = 1 WHERE id = $1")
        .bind(&deleted_id)
        .execute(&world.pool)
        .await
        .unwrap();
    let path = downloaded(staging.path(), GEOTAGGED_JPEG).await;
    assert_eq!(promote_now(&job, path).await, Promotion::SourceChanged);

    for id in [&privacy_id, &changed_id, &deleted_id] {
        assert_eq!(world.memory(id).await.0, "link");
        assert!(world.stored_file(id).await.is_none());
    }
}

#[tokio::test]
async fn a_peer_holding_the_link_version_fast_forwards_to_the_promoted_memory() {
    use crate::sync::exchange::tests::fixture::{pull_between, settle, Peer};
    let a = Peer::new("device-a").await;
    let b = Peer::new("device-b").await;
    let link = crate::links::store::create_with_capture_support(
        a.pool(),
        CreateLinkInput {
            url: "https://example.com/files/photo.jpg".into(),
            request_id: None,
            space_id: None,
        },
        false,
    )
    .await
    .unwrap();
    settle(&a, &b).await;
    assert_eq!(
        b.count("SELECT COUNT(*) FROM memories WHERE type = 'link'")
            .await,
        1
    );
    // B asked for its own capture before A's promotion arrives.
    crate::links::store::request_capture(b.pool(), &link.memory_id)
        .await
        .unwrap();

    let job = queue::reload(a.pool(), &link.job.unwrap().job_id)
        .await
        .unwrap()
        .unwrap();
    let staging = tempfile::tempdir().unwrap();
    let promoted = promote(
        a.pool(),
        &a.attachments(),
        &job.request,
        &CaptureCancellation::default(),
        &job.expected,
        downloaded(staging.path(), GEOTAGGED_JPEG).await,
        "https://example.com/files/photo.jpg",
    )
    .await
    .unwrap();
    assert_eq!(
        promoted,
        Promotion::Promoted {
            mime_type: "image/jpeg"
        }
    );

    let into_b = pull_between(&b, &a).await.unwrap();
    assert!(into_b.is_complete(), "{:?}", into_b.rejected);
    assert_eq!(into_b.fast_forwarded, 1);
    assert_eq!(into_b.conflicts, 0);
    settle(&a, &b).await;

    for peer in [&a, &b] {
        let (kind, source): (String, String) =
            sqlx::query_as("SELECT type, source_url FROM memories WHERE id = $1")
                .bind(&link.memory_id)
                .fetch_one(peer.pool())
                .await
                .unwrap();
        assert_eq!(kind, "image", "{}", peer.name);
        assert_eq!(source, "https://example.com/files/photo.jpg");
        assert_eq!(peer.open_conflicts().await, 0, "{}", peer.name);
        assert_eq!(
            peer.count("SELECT COUNT(*) FROM link_capture_jobs").await,
            0
        );
        let relpath: String = sqlx::query_scalar(
            "SELECT a.storage_relpath FROM memory_attachments ma JOIN attachments a ON a.id = ma.attachment_id WHERE ma.memory_id = $1",
        )
        .bind(&link.memory_id)
        .fetch_one(peer.pool())
        .await
        .unwrap();
        let stored = std::fs::read(peer.attachments().join(relpath)).unwrap();
        assert!(!crate::media::location::carries_location(&stored));
    }
    assert_eq!(
        a.aggregate_bytes(&link.memory_id).await,
        b.aggregate_bytes(&link.memory_id).await
    );
}

#[tokio::test]
async fn two_devices_promoting_the_same_link_leave_one_ordinary_conflict() {
    use crate::sync::exchange::tests::fixture::{settle, Peer};
    let a = Peer::new("device-a").await;
    let b = Peer::new("device-b").await;
    let url = "https://example.com/files/photo.jpg";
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
    settle(&a, &b).await;
    let on_b = crate::links::store::request_capture(b.pool(), &link.memory_id)
        .await
        .unwrap();
    let staging = tempfile::tempdir().unwrap();
    for (peer, job_id) in [
        (&a, link.job.clone().unwrap().job_id),
        (&b, on_b.job.unwrap().job_id),
    ] {
        let job = queue::reload(peer.pool(), &job_id).await.unwrap().unwrap();
        let path = staging.path().join(format!("{}.part", peer.name));
        tokio::fs::write(&path, GEOTAGGED_JPEG).await.unwrap();
        let promoted = promote(
            peer.pool(),
            &peer.attachments(),
            &job.request,
            &CaptureCancellation::default(),
            &job.expected,
            path,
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
    settle(&a, &b).await;
    for peer in [&a, &b] {
        assert_eq!(peer.open_conflicts().await, 1, "{}", peer.name);
        assert_eq!(
            peer.count("SELECT COUNT(*) FROM memories WHERE type = 'image'")
                .await,
            1
        );
    }
}
