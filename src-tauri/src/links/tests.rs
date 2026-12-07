use super::{capture::*, model::*, store, validation};
use crate::aggregate::{self, MemoryAggregateV1, Package};

fn input(url: &str, request_id: Option<&str>) -> CreateLinkInput {
    CreateLinkInput {
        url: url.into(),
        request_id: request_id.map(str::to_string),
        space_id: None,
    }
}

#[tokio::test]
async fn details_only_generations_fetch_without_queuing_capture_across_edits_privacy_and_restart() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("details-only.db");
    let pool = crate::testing::migrated_pool(&path).await;
    let first =
        store::create_with_capture_support(&pool, input("https://example.com/page", None), false)
            .await
            .unwrap();
    let id = first.memory_id;
    async fn fetch_only(pool: &sqlx::SqlitePool, id: &str) -> LinkMemory {
        let link = store::get(pool, id).await.unwrap();
        let job = link.job.as_ref().unwrap();
        assert_eq!(job.fetch_state, LinkJobState::Pending);
        assert_eq!(job.capture_state, LinkJobState::Disabled);
        assert_eq!(
            job.disabled_reason,
            Some(LinkDisabledReason::UnsupportedPlatform)
        );
        let count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM link_capture_jobs WHERE capture_state IN ('pending','retry')",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(count, 0);
        link
    }
    fetch_only(&pool, &id).await;
    let job = match super::queue::next(&pool, false).await.unwrap() {
        super::queue::NextWork::Job(job) => job,
        _ => panic!("details-only link must still fetch"),
    };
    assert!(job.fetch);
    assert!(!job.capture);
    assert!(super::sink::commit(
        &pool,
        directory.path(),
        &job.request,
        &CaptureCancellation::default(),
        &job.expected,
        super::sink::Update::Fetch(super::sink::FetchedPage {
            page: crate::link_details::PageDetails {
                url: first.source_url.clone(),
                title: Some("Fetched details".into()),
                description: Some("Ordinary page details".into()),
                readable_text: "Page text".into(),
                ..Default::default()
            },
            main_image: None,
            icon: None,
        }),
    )
    .await
    .unwrap());
    let ready = store::get(&pool, &id).await.unwrap();
    assert_eq!(ready.details.title.as_deref(), Some("Fetched details"));
    assert_eq!(ready.job.as_ref().unwrap().fetch_state, LinkJobState::Ready);
    assert_eq!(
        ready.job.as_ref().unwrap().capture_state,
        LinkJobState::Disabled
    );
    assert!(matches!(
        super::queue::next(&pool, false).await.unwrap(),
        super::queue::NextWork::Idle
    ));
    store::request_with_capture_support(&pool, &id, false)
        .await
        .unwrap();
    let current = fetch_only(&pool, &id).await;
    assert_eq!(current.details, ready.details);
    store::update_with_capture_support(
        &pool,
        UpdateLinkInput {
            memory_id: id.clone(),
            expected_source_url: current.source_url,
            expected_title: current.title,
            expected_description: current.description,
            url: "https://example.org/new".into(),
            title: None,
            description: None,
        },
        false,
    )
    .await
    .unwrap();
    fetch_only(&pool, &id).await;
    super::settings::set_enabled_with_capture_support(&pool, false, false)
        .await
        .unwrap();
    let private =
        store::create_with_capture_support(&pool, input("https://example.net/page", None), false)
            .await
            .unwrap();
    assert_eq!(
        private.job.as_ref().unwrap().disabled_reason,
        Some(LinkDisabledReason::Privacy)
    );
    super::settings::set_enabled_with_capture_support(&pool, true, false)
        .await
        .unwrap();
    fetch_only(&pool, &id).await;
    fetch_only(&pool, &private.memory_id).await;
    pool.close().await;
    let pool = crate::testing::open_pool(&path).await;
    fetch_only(&pool, &id).await;
    fetch_only(&pool, &private.memory_id).await;
}

#[tokio::test]
async fn offline_creation_and_share_receipt_survive_restart_without_network() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("links.db");
    let pool = crate::testing::migrated_pool(&path).await;
    let first = store::create(
        &pool,
        input("https://does-not-exist.invalid/a", Some("share-1")),
    )
    .await
    .unwrap();
    assert_eq!(
        first.job.as_ref().unwrap().fetch_state,
        LinkJobState::Pending
    );
    pool.close().await;
    let pool = crate::testing::open_pool(&path).await;
    let replay = store::create(
        &pool,
        input("https://does-not-exist.invalid/a", Some("share-1")),
    )
    .await
    .unwrap();
    assert_eq!(first.memory_id, replay.memory_id);
    assert_eq!(first.job.unwrap().job_id, replay.job.unwrap().job_id);
    assert!(
        store::create(&pool, input("https://different.invalid", Some("share-1")))
            .await
            .is_err()
    );
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM memories")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
}

#[tokio::test]
async fn job_state_is_local_and_refresh_does_not_change_canonical_memory() {
    let pool = crate::testing::open_pool(std::path::Path::new(":memory:")).await;
    crate::testing::apply_migrations(&pool).await;
    let first = store::create(&pool, input("https://example.com", None))
        .await
        .unwrap();
    let mut conn = pool.acquire().await.unwrap();
    let aggregate = aggregate::read_memory_aggregate(&mut conn, &first.memory_id)
        .await
        .unwrap()
        .unwrap();
    let before = aggregate.encode().unwrap();
    drop(conn);
    let next = store::request_capture(&pool, &first.memory_id)
        .await
        .unwrap();
    assert_ne!(
        first.job.as_ref().unwrap().fetch_generation,
        next.job.as_ref().unwrap().fetch_generation
    );
    assert_ne!(
        first.job.unwrap().capture_generation,
        next.job.unwrap().capture_generation
    );
    let mut conn = pool.acquire().await.unwrap();
    assert_eq!(
        before,
        aggregate::read_memory_aggregate(&mut conn, &first.memory_id)
            .await
            .unwrap()
            .unwrap()
            .encode()
            .unwrap()
    );
    assert_eq!(MemoryAggregateV1::decode(&before).unwrap(), aggregate);
    assert!(!String::from_utf8(before).unwrap().contains("jobId"));
}

#[tokio::test]
async fn disabled_creation_keeps_url_and_cannot_be_reenabled_by_recapture() {
    let pool = crate::testing::open_pool(std::path::Path::new(":memory:")).await;
    crate::testing::apply_migrations(&pool).await;
    sqlx::query("INSERT INTO app_meta VALUES ('links.fetch_enabled', 'false')")
        .execute(&pool)
        .await
        .unwrap();
    let first = store::create(&pool, input("https://example.com", None))
        .await
        .unwrap();
    assert_eq!(first.source_url, "https://example.com/");
    for link in [
        first.clone(),
        store::request_capture(&pool, &first.memory_id)
            .await
            .unwrap(),
    ] {
        let job = link.job.unwrap();
        assert_eq!(job.fetch_state, LinkJobState::Disabled);
        assert_eq!(job.capture_state, LinkJobState::Disabled);
    }
}

#[tokio::test]
async fn edits_compare_only_changed_user_fields_and_url_changes_invalidate_generations() {
    let pool = crate::testing::open_pool(std::path::Path::new(":memory:")).await;
    crate::testing::apply_migrations(&pool).await;
    let first = store::create(&pool, input("https://example.com", None))
        .await
        .unwrap();
    sqlx::query("UPDATE memories SET body = 'user body' WHERE id = $1")
        .bind(&first.memory_id)
        .execute(&pool)
        .await
        .unwrap();
    let edit = UpdateLinkInput {
        memory_id: first.memory_id.clone(),
        expected_source_url: first.source_url.clone(),
        expected_title: None,
        expected_description: None,
        url: "https://example.org".into(),
        title: Some("Mine".into()),
        description: None,
    };
    let changed = store::update(&pool, edit.clone()).await.unwrap();
    assert_eq!(changed.title.as_deref(), Some("Mine"));
    assert_ne!(
        changed.job.unwrap().capture_generation,
        first.job.unwrap().capture_generation
    );
    assert!(store::update(&pool, edit).await.is_err());
    let body: String = sqlx::query_scalar("SELECT body FROM memories WHERE id = $1")
        .bind(&first.memory_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(body, "user body");
}

#[tokio::test]
async fn deleted_link_and_receipt_cannot_resurrect_or_start_work() {
    let pool = crate::testing::open_pool(std::path::Path::new(":memory:")).await;
    crate::testing::apply_migrations(&pool).await;
    let first = store::create(&pool, input("https://example.com", Some("once")))
        .await
        .unwrap();
    sqlx::query("UPDATE memories SET deleted_at = 1 WHERE id = $1")
        .bind(&first.memory_id)
        .execute(&pool)
        .await
        .unwrap();
    assert!(store::get(&pool, &first.memory_id).await.is_err());
    assert!(store::request_capture(&pool, &first.memory_id)
        .await
        .is_err());
    assert!(
        store::create(&pool, input("https://example.com", Some("once")))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn invalid_urls_and_missing_spaces_roll_back_every_row() {
    let pool = crate::testing::open_pool(std::path::Path::new(":memory:")).await;
    crate::testing::apply_migrations(&pool).await;
    for url in [
        "file:///tmp/private",
        "javascript:alert(1)",
        "data:text/html,hi",
        "https://u:p@example.com",
    ] {
        assert!(store::create(&pool, input(url, None)).await.is_err());
    }
    let mut missing = input("https://example.com", Some("missing"));
    missing.space_id = Some("absent".into());
    assert!(store::create(&pool, missing).await.is_err());
    let count: i64 = sqlx::query_scalar("SELECT (SELECT count(*) FROM memories) + (SELECT count(*) FROM link_capture_jobs) + (SELECT count(*) FROM link_creation_receipts)").fetch_one(&pool).await.unwrap();
    assert_eq!(count, 0);
}

#[test]
fn url_and_mime_validation_keep_non_html_as_plain_links() {
    assert!(validation::page_url("HTTPS://example.com/path").is_ok());
    assert!(validation::html_mime("Text/HTML; charset=utf-8"));
    for mime in [
        "image/png",
        "application/pdf",
        "text/plain",
        "application/octet-stream",
        "",
    ] {
        assert!(!validation::html_mime(mime));
    }
    for url in [
        "http://",
        "https://example.com/\npath",
        "ftp://example.com",
        "tauri://localhost",
        "https://user@example.com",
    ] {
        assert!(validation::page_url(url).is_err(), "{url}");
    }
}

#[test]
fn screenshot_roles_require_an_exact_pair_and_content_hashes() {
    let mut details = LinkDetails::default();
    let image = |role| ScreenshotReference {
        role,
        content_hash: "a".repeat(64),
        width: 390,
        height: 844,
    };
    details.screenshots = vec![image(ScreenshotRole::Phone)];
    assert!(validation::details(&details).is_err());
    details.screenshots.push(image(ScreenshotRole::Phone));
    assert!(validation::details(&details).is_err());
    details.screenshots[1].role = ScreenshotRole::Desktop;
    assert!(validation::details(&details).is_ok());
    details.screenshots[0].content_hash = "not-a-hash".into();
    assert!(validation::details(&details).is_err());
}

#[tokio::test]
async fn cancellation_is_sticky_and_observable_before_or_during_wait() {
    let cancelled = CaptureCancellation::default();
    cancelled.cancel();
    cancelled.cancelled().await;
    assert!(cancelled.check().is_err());
    let running = CaptureCancellation::default();
    let signal = running.clone();
    let waiter = tokio::spawn(async move { signal.cancelled().await });
    running.cancel();
    waiter.await.unwrap();
    assert!(running.is_cancelled());
}

#[test]
fn protected_target_is_manual_and_lifecycle_requires_all_gates() {
    assert_eq!(
        CaptureTarget::Protected {
            space_id: "s".into(),
            memory_id: "m".into(),
            session_epoch: 2
        }
        .mode(),
        CaptureMode::Manual
    );
    for bits in 0..8 {
        assert_eq!(
            CaptureAvailability {
                foreground: bits & 1 != 0,
                online: bits & 2 != 0,
                enabled: bits & 4 != 0
            }
            .permits(),
            bits == 7
        );
    }
}

#[tokio::test]
async fn stale_results_and_direct_url_edits_fail_completion_guard() {
    let pool = crate::testing::open_pool(std::path::Path::new(":memory:")).await;
    crate::testing::apply_migrations(&pool).await;
    let first = store::create(&pool, input("https://example.com", None))
        .await
        .unwrap();
    let job = first.job.unwrap();
    let request = CaptureRequest {
        job_id: job.job_id,
        target: CaptureTarget::Ordinary {
            memory_id: first.memory_id.clone(),
        },
        url: first.source_url.clone(),
        fetch_generation: job.fetch_generation,
        capture_generation: job.capture_generation,
    };
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await.unwrap();
    assert!(store::completion_matches(&mut tx, &request).await.unwrap());
    sqlx::query("UPDATE memories SET source_url = 'https://edited.test/' WHERE id = $1")
        .bind(&first.memory_id)
        .execute(&mut *tx)
        .await
        .unwrap();
    assert!(!store::completion_matches(&mut tx, &request).await.unwrap());
    tx.rollback().await.unwrap();
    store::request_capture(&pool, &first.memory_id)
        .await
        .unwrap();
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await.unwrap();
    assert!(!store::completion_matches(&mut tx, &request).await.unwrap());
}

#[tokio::test]
async fn unknown_portable_fields_survive_read_and_user_edits_byte_for_byte() {
    let pool = crate::testing::open_pool(std::path::Path::new(":memory:")).await;
    crate::testing::apply_migrations(&pool).await;
    let link = store::create(&pool, input("https://example.com", None))
        .await
        .unwrap();
    let mut value = serde_json::to_value(&link.details).unwrap();
    value["futureField"] = serde_json::json!({"keep": [1, 2, 3]});
    let payload = serde_json::to_string_pretty(&value).unwrap();
    sqlx::query("UPDATE memories SET payload_json = $2 WHERE id = $1")
        .bind(&link.memory_id)
        .bind(&payload)
        .execute(&pool)
        .await
        .unwrap();
    let read = store::get(&pool, &link.memory_id).await.unwrap();
    assert_eq!(read.details.extra["futureField"], value["futureField"]);
    assert_eq!(
        serde_json::to_value(&read.details).unwrap()["futureField"],
        value["futureField"]
    );
    store::update(
        &pool,
        UpdateLinkInput {
            memory_id: link.memory_id.clone(),
            expected_source_url: link.source_url.clone(),
            expected_title: None,
            expected_description: None,
            url: link.source_url,
            title: Some("Hand edited".into()),
            description: None,
        },
    )
    .await
    .unwrap();
    let after: String = sqlx::query_scalar("SELECT payload_json FROM memories WHERE id = $1")
        .bind(&link.memory_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(after, payload);
}

#[test]
fn native_pair_checks_actual_mime_and_dimensions() {
    fn image(role: ScreenshotRole) -> CapturedScreenshot {
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(2, 3)
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        CapturedScreenshot {
            role,
            bytes: zeroize::Zeroizing::new(bytes.into_inner()),
            mime_type: "image/png".into(),
            width: 2,
            height: 3,
        }
    }
    let mut output = CaptureOutput {
        screenshots: ScreenshotRole::ALL.into_iter().map(image).collect(),
        rendered_page: None,
    };
    assert!(output.validate().is_ok());
    output.screenshots[0].width = 3;
    assert!(output.validate().is_err());
    output.screenshots[0].width = 2;
    output.screenshots[0].mime_type = "image/webp".into();
    assert!(output.validate().is_err());
}
