use std::path::Path;

use sqlx::SqlitePool;

use super::capture::{CaptureCancellation, CapturedScreenshot};
use super::model::{CreateLinkInput, LinkDetails, LinkJobState, ScreenshotRole};
use super::{images, queue, settings, sink, store};

async fn link(pool: &SqlitePool) -> String {
    store::create(
        pool,
        CreateLinkInput {
            url: "https://example.com/page".into(),
            request_id: None,
            space_id: None,
        },
    )
    .await
    .unwrap()
    .memory_id
}

async fn pending(pool: &SqlitePool) -> queue::PendingJob {
    match queue::next(pool, true).await.unwrap() {
        queue::NextWork::Job(job) => job,
        _ => panic!("expected a pending link"),
    }
}

fn screenshot(role: ScreenshotRole, color: u8) -> images::PreparedScreenshot {
    let (width, height) = role.css_size();
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
        width,
        height,
        image::Rgb([color, 80, 180]),
    ))
    .write_to(&mut png, image::ImageFormat::Png)
    .unwrap();
    images::screenshot(CapturedScreenshot {
        role,
        bytes: zeroize::Zeroizing::new(png.into_inner()),
        mime_type: "image/png".into(),
        width,
        height,
    })
    .unwrap()
}

pub(super) fn pair(color: u8) -> sink::Update {
    sink::Update::Screenshots(
        ScreenshotRole::ALL
            .into_iter()
            .map(|role| screenshot(role, color))
            .collect(),
    )
}

fn page(title: &str) -> sink::Update {
    sink::Update::Fetch(sink::FetchedPage {
        page: crate::link_details::PageDetails {
            url: "https://example.com/page".into(),
            title: Some(title.into()),
            readable_text: "page words for full text search".into(),
            ..Default::default()
        },
        main_image: None,
        icon: None,
    })
}

async fn commit(
    pool: &SqlitePool,
    dir: &Path,
    job: &queue::PendingJob,
    update: sink::Update,
) -> bool {
    sink::commit(
        pool,
        dir,
        &job.request,
        &CaptureCancellation::default(),
        &job.expected,
        update,
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn windows_details_only_stays_unsupported_through_fetch_retry_and_success() {
    let pool = crate::testing::migrated_pool(Path::new(":memory:")).await;
    let dir = tempfile::tempdir().unwrap();
    let created = store::create_with_capture_support(
        &pool,
        CreateLinkInput {
            url: "https://example.com/page".into(),
            request_id: None,
            space_id: None,
        },
        false,
    )
    .await
    .unwrap();
    let id = created.memory_id;
    let job = pending(&pool).await;
    assert!(job.fetch);
    assert!(!job.capture);
    queue::retry(
        &pool,
        &job.request,
        queue::Stage::Fetch,
        "Temporary details failure",
    )
    .await
    .unwrap();
    let retry = store::get(&pool, &id).await.unwrap().job.unwrap();
    assert_eq!(retry.fetch_state, LinkJobState::Retry);
    assert_eq!(retry.capture_state, LinkJobState::Disabled);
    assert_eq!(
        retry.disabled_reason,
        Some(super::model::LinkDisabledReason::UnsupportedPlatform)
    );
    assert_eq!(retry.last_error, None);
    assert_eq!(retry.attempts, 1);
    assert!(retry.retry_at.is_some());
    sqlx::query("UPDATE link_capture_jobs SET retry_at = 0 WHERE job_id = $1")
        .bind(&job.request.job_id)
        .execute(&pool)
        .await
        .unwrap();
    let job = pending(&pool).await;
    assert!(job.fetch);
    assert!(!job.capture);
    assert!(commit(&pool, dir.path(), &job, page("Recovered details")).await);
    let ready = store::get(&pool, &id).await.unwrap();
    assert_eq!(ready.details.title.as_deref(), Some("Recovered details"));
    assert!(ready.details.screenshots.is_empty());
    let ready = ready.job.unwrap();
    assert_eq!(ready.fetch_state, LinkJobState::Ready);
    assert_eq!(ready.capture_state, LinkJobState::Disabled);
    assert_eq!(
        ready.disabled_reason,
        Some(super::model::LinkDisabledReason::UnsupportedPlatform)
    );
    assert_eq!(ready.last_error, None);
    assert_eq!(ready.attempts, 0);
    assert_eq!(ready.retry_at, None);
    assert!(matches!(
        queue::next(&pool, true).await.unwrap(),
        queue::NextWork::Idle
    ));
}

#[tokio::test]
async fn complete_pair_is_lossy_webp_and_syncs_without_a_receive_job() {
    use crate::sync::exchange::tests::fixture::{pull_between, Peer};
    let sender = Peer::new("device-a").await;
    let receiver = Peer::new("device-b").await;
    let id = link(sender.pool()).await;
    let job = pending(sender.pool()).await;
    assert!(
        commit(
            sender.pool(),
            &sender.attachments(),
            &job,
            page("Fetched title")
        )
        .await
    );
    let job = pending(sender.pool()).await;
    assert!(commit(sender.pool(), &sender.attachments(), &job, pair(30)).await);
    let details = store::get(sender.pool(), &id).await.unwrap().details;
    let report = pull_between(&receiver, &sender).await.unwrap();
    assert!(report.is_complete(), "{:?}", report.rejected);
    assert_eq!(report.requested_files, 4);
    let received = store::get(receiver.pool(), &id).await.unwrap();
    assert!(received.job.is_none());
    assert_eq!(received.details, details);
    for image in details.screenshots {
        let path: String =
            sqlx::query_scalar("SELECT storage_relpath FROM attachments WHERE content_hash=$1")
                .bind(&image.content_hash)
                .fetch_one(receiver.pool())
                .await
                .unwrap();
        let bytes = std::fs::read(receiver.attachments().join(path)).unwrap();
        assert_eq!(
            image::guess_format(&bytes).unwrap(),
            image::ImageFormat::WebP
        );
        assert_eq!(
            image::load_from_memory(&bytes).unwrap().width(),
            image.width
        );
        assert!(!webp::BitstreamFeatures::new(&bytes)
            .unwrap()
            .has_animation());
    }
    assert_eq!(
        receiver.aggregate_bytes(&id).await,
        sender.aggregate_bytes(&id).await
    );
    assert_eq!(
        receiver
            .count("SELECT count(*) FROM link_capture_jobs")
            .await,
        0
    );
}

#[tokio::test]
async fn recapture_replaces_pair_and_stale_inflight_result_cannot_write() {
    let pool = crate::testing::migrated_pool(Path::new(":memory:")).await;
    let dir = tempfile::tempdir().unwrap();
    let id = link(&pool).await;
    let old = pending(&pool).await;
    assert!(commit(&pool, dir.path(), &old, pair(30)).await);
    store::request_capture(&pool, &id).await.unwrap();
    let newer = pending(&pool).await;
    assert!(commit(&pool, dir.path(), &newer, pair(220)).await);
    assert!(!commit(&pool, dir.path(), &old, pair(60)).await);
    let count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM memory_attachments WHERE memory_id=$1")
            .bind(&id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(count, 2);
    assert_eq!(
        store::get(&pool, &id)
            .await
            .unwrap()
            .job
            .unwrap()
            .capture_state,
        LinkJobState::Ready
    );
}

#[tokio::test]
async fn changing_url_then_capturing_replaces_old_derived_attachments() {
    let pool = crate::testing::migrated_pool(Path::new(":memory:")).await;
    let dir = tempfile::tempdir().unwrap();
    let id = link(&pool).await;
    let old = pending(&pool).await;
    assert!(commit(&pool, dir.path(), &old, page("Old page")).await);
    let old = pending(&pool).await;
    assert!(commit(&pool, dir.path(), &old, pair(30)).await);
    let before = store::get(&pool, &id).await.unwrap();
    store::update(
        &pool,
        super::model::UpdateLinkInput {
            memory_id: id.clone(),
            expected_source_url: before.source_url,
            expected_title: before.title,
            expected_description: before.description,
            url: "https://example.com/replacement".into(),
            title: None,
            description: None,
        },
    )
    .await
    .unwrap();
    let replacement = pending(&pool).await;
    assert!(commit(&pool, dir.path(), &replacement, pair(220)).await);
    assert_eq!(
        store::get(&pool, &id)
            .await
            .unwrap()
            .details
            .screenshots
            .len(),
        2
    );
    let attachments: i64 =
        sqlx::query_scalar("SELECT count(*) FROM memory_attachments WHERE memory_id = $1")
            .bind(&id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(attachments, 2);
}

#[tokio::test]
async fn changing_url_preserves_a_previous_capture_referenced_by_user_body() {
    let pool = crate::testing::migrated_pool(Path::new(":memory:")).await;
    let dir = tempfile::tempdir().unwrap();
    let id = link(&pool).await;
    let old = pending(&pool).await;
    assert!(commit(&pool, dir.path(), &old, pair(30)).await);
    let attachment: String = sqlx::query_scalar(
        "SELECT attachment_id FROM memory_attachments WHERE memory_id = $1 ORDER BY position LIMIT 1"
    ).bind(&id).fetch_one(&pool).await.unwrap();
    let body = format!("Keep attachment://{attachment}");
    sqlx::query("UPDATE memories SET body = $2 WHERE id = $1")
        .bind(&id)
        .bind(&body)
        .execute(&pool)
        .await
        .unwrap();
    let before = store::get(&pool, &id).await.unwrap();
    store::update(
        &pool,
        super::model::UpdateLinkInput {
            memory_id: id.clone(),
            expected_source_url: before.source_url,
            expected_title: before.title,
            expected_description: before.description,
            url: "https://example.com/replacement".into(),
            title: None,
            description: None,
        },
    )
    .await
    .unwrap();
    let remaining: Vec<String> =
        sqlx::query_scalar("SELECT attachment_id FROM memory_attachments WHERE memory_id = $1")
            .bind(&id)
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(remaining, vec![attachment]);
    let preserved: Option<String> = sqlx::query_scalar("SELECT body FROM memories WHERE id = $1")
        .bind(&id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(preserved.as_deref(), Some(body.as_str()));
    let replacement = pending(&pool).await;
    assert!(commit(&pool, dir.path(), &replacement, pair(220)).await);
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM memory_attachments WHERE memory_id = $1"
        )
        .bind(&id)
        .fetch_one(&pool)
        .await
        .unwrap(),
        3
    );
}

#[tokio::test]
async fn offline_pending_baseline_survives_restart_and_peer_replacement() {
    use crate::sync::exchange::tests::fixture::{pull_between, Peer};
    let mut local = Peer::new("device-a").await;
    let peer = Peer::new("device-b").await;
    let id = link(local.pool()).await;
    let job = pending(local.pool()).await;
    assert!(commit(local.pool(), &local.attachments(), &job, page("Initial")).await);
    let job = pending(local.pool()).await;
    assert!(commit(local.pool(), &local.attachments(), &job, pair(30)).await);
    assert!(pull_between(&peer, &local).await.unwrap().is_complete());
    store::request_capture(local.pool(), &id).await.unwrap();
    store::request_capture(peer.pool(), &id).await.unwrap();
    let job = pending(peer.pool()).await;
    assert!(commit(peer.pool(), &peer.attachments(), &job, page("Peer title")).await);
    let job = pending(peer.pool()).await;
    assert!(commit(peer.pool(), &peer.attachments(), &job, pair(220)).await);
    assert!(pull_between(&local, &peer).await.unwrap().is_complete());
    local.restart().await;
    assert!(matches!(
        queue::next(local.pool(), true).await.unwrap(),
        queue::NextWork::Changed(_)
    ));
    assert!(matches!(
        queue::next(local.pool(), true).await.unwrap(),
        queue::NextWork::Idle
    ));
    let result = store::get(local.pool(), &id).await.unwrap();
    assert_eq!(result.details.title.as_deref(), Some("Peer title"));
    assert_eq!(result.job.unwrap().capture_state, LinkJobState::Disabled);
}

#[tokio::test]
async fn independent_stages_keep_the_other_enqueue_baseline() {
    let pool = crate::testing::migrated_pool(Path::new(":memory:")).await;
    let dir = tempfile::tempdir().unwrap();
    let id = link(&pool).await;
    let job = pending(&pool).await;
    let peer = LinkDetails {
        captured_at: Some(77),
        ..Default::default()
    };
    sqlx::query("UPDATE memories SET payload_json=$2 WHERE id=$1")
        .bind(&id)
        .bind(serde_json::to_string(&peer).unwrap())
        .execute(&pool)
        .await
        .unwrap();
    assert!(commit(&pool, dir.path(), &job, page("HTTP title")).await);
    assert!(matches!(
        queue::next(&pool, true).await.unwrap(),
        queue::NextWork::Changed(_)
    ));
    let next = queue::reload(&pool, &job.request.job_id)
        .await
        .unwrap()
        .unwrap();
    assert!(!next.capture);
    assert_eq!(next.expected.captured_at, None);
    assert_eq!(
        store::get(&pool, &id).await.unwrap().details.captured_at,
        Some(77)
    );
}

#[tokio::test]
async fn cancellation_privacy_and_failed_transaction_leave_no_capture_files() {
    let pool = crate::testing::migrated_pool(Path::new(":memory:")).await;
    let dir = tempfile::tempdir().unwrap();
    link(&pool).await;
    let job = pending(&pool).await;
    let cancel = CaptureCancellation::default();
    cancel.cancel();
    assert!(sink::commit(
        &pool,
        dir.path(),
        &job.request,
        &cancel,
        &job.expected,
        pair(20)
    )
    .await
    .is_err());
    settings::set_enabled(&pool, false).await.unwrap();
    assert!(!commit(&pool, dir.path(), &job, pair(30)).await);
    settings::set_enabled(&pool, true).await.unwrap();
    sqlx::raw_sql("CREATE TRIGGER reject_link BEFORE UPDATE ON memories BEGIN SELECT RAISE(ABORT,'storage failure'); END;").execute(&pool).await.unwrap();
    assert!(sink::commit(
        &pool,
        dir.path(),
        &job.request,
        &CaptureCancellation::default(),
        &job.expected,
        pair(40)
    )
    .await
    .is_err());
    let files = file_count(dir.path());
    assert_eq!(files, 0);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM attachments")
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn absent_adapter_keeps_capture_pending_and_retries_are_bounded_per_session() {
    let pool = crate::testing::migrated_pool(Path::new(":memory:")).await;
    let dir = tempfile::tempdir().unwrap();
    let id = link(&pool).await;
    let job = pending(&pool).await;
    assert!(commit(&pool, dir.path(), &job, page("Page")).await);
    assert!(matches!(
        queue::next(&pool, false).await.unwrap(),
        queue::NextWork::Idle
    ));
    assert_eq!(
        store::get(&pool, &id)
            .await
            .unwrap()
            .job
            .unwrap()
            .capture_state,
        LinkJobState::Pending
    );
    for _ in 0..queue::MAX_ATTEMPTS {
        queue::retry(&pool, &job.request, queue::Stage::Capture, "retry")
            .await
            .unwrap();
        sqlx::query("UPDATE link_capture_jobs SET retry_at=0")
            .execute(&pool)
            .await
            .unwrap();
    }
    assert!(matches!(
        queue::next(&pool, true).await.unwrap(),
        queue::NextWork::Idle
    ));
    queue::renew_session(&pool).await.unwrap();
    assert!(matches!(
        queue::next(&pool, true).await.unwrap(),
        queue::NextWork::Job(_)
    ));
}

fn file_count(directory: &Path) -> usize {
    std::fs::read_dir(directory)
        .unwrap()
        .map(|entry| {
            let path = entry.unwrap().path();
            if path.is_dir() {
                file_count(&path)
            } else {
                1
            }
        })
        .sum()
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn one_density_lossy_webp_keeps_native_ocr_readable_below_pair_budget() {
    use crate::media::ocr::{read_text, ModelFiles};
    use std::collections::BTreeSet;
    fn words(text: &str) -> BTreeSet<String> {
        text.split(|character: char| !character.is_alphanumeric())
            .filter(|word| word.chars().count() >= 3)
            .map(str::to_lowercase)
            .collect()
    }
    let dir = tempfile::tempdir().unwrap();
    let mut pair_bytes = 0;
    for (role, png) in [
        (
            ScreenshotRole::Phone,
            include_bytes!("../../fixtures/link-capture/github-phone.png").as_slice(),
        ),
        (
            ScreenshotRole::Desktop,
            include_bytes!("../../fixtures/link-capture/github-desktop.png").as_slice(),
        ),
    ] {
        let (width, height) = role.css_size();
        let prepared = images::screenshot(CapturedScreenshot {
            role,
            bytes: zeroize::Zeroizing::new(png.to_vec()),
            mime_type: "image/png".into(),
            width,
            height,
        })
        .unwrap();
        pair_bytes += prepared.image.bytes.len();
        let source = dir.path().join("source.png");
        let stored = dir.path().join("stored.webp");
        std::fs::write(&source, png).unwrap();
        std::fs::write(&stored, &prepared.image.bytes).unwrap();
        let files = ModelFiles::in_directory(dir.path());
        let baseline = read_text(files.clone(), &source.to_string_lossy())
            .await
            .unwrap();
        let reading = read_text(files, &stored.to_string_lossy()).await.unwrap();
        let expected = words(&baseline.text);
        let actual = words(&reading.text);
        assert!(expected.len() > 20);
        let kept = expected.intersection(&actual).count();
        let recall = kept as f64 / expected.len() as f64;
        println!(
            "{role:?}: {} bytes; OCR unique-word recall {kept}/{} ({recall:.3})",
            prepared.image.bytes.len(),
            expected.len()
        );
        assert!(recall >= 0.90, "{role:?} OCR word recall {recall:.3}");
    }
    assert!(pair_bytes < 500_000, "{pair_bytes} bytes for pair");
    println!("Screenshot pair: {pair_bytes} bytes");
}
