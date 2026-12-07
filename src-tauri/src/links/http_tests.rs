use super::capture::{screenshot_url, CaptureCancellation, INSECURE_PAGE};
use super::model::{CreateLinkInput, LinkJobState};
use super::{queue, sink, store};

#[test]
fn alternate_https_rendered_html_never_supplies_the_original_http_page_details() {
    use super::capture::{CaptureOutput, RenderedPage};
    fn output() -> CaptureOutput {
        CaptureOutput {
            screenshots: Vec::new(),
            rendered_page: Some(RenderedPage {
                url: "https://example.com/alternate".to_string(),
                html: zeroize::Zeroizing::new("<title>Alternate page</title>".to_string()),
            }),
        }
    }
    let mut upgraded = output();
    assert!(upgraded.take_rendered_page(true).is_none());
    assert!(upgraded.rendered_page.is_none());
    let mut original = output();
    assert_eq!(
        original.take_rendered_page(false).unwrap().url,
        "https://example.com/alternate"
    );
}

#[test]
fn screenshot_transport_upgrades_http_without_changing_other_parts_or_https() {
    let original = "http://example.com:8080/a?q=one#section";
    assert_eq!(
        screenshot_url(original, true).unwrap(),
        ("https://example.com:8080/a?q=one#section".to_string(), true)
    );
    assert_eq!(
        screenshot_url(original, false).unwrap(),
        (original.to_string(), false)
    );
    let https = "https://example.com/a?q=one#section";
    assert_eq!(
        screenshot_url(https, true).unwrap(),
        (https.to_string(), false)
    );
    assert_eq!(
        screenshot_url("http://example.com:80/a", true).unwrap(),
        ("https://example.com/a".to_string(), true)
    );
    assert!(screenshot_url("file:///private/page", true).is_err());
    assert!(screenshot_url("http://user:password@example.com/", true).is_err());
}

#[tokio::test]
async fn failed_secure_attempt_keeps_original_details_and_previous_pair_without_retry_after_restart(
) {
    let directory = tempfile::tempdir().unwrap();
    let database = directory.path().join("links.db");
    let pool = crate::testing::migrated_pool(&database).await;
    let original = "http://example.com/page";
    let created = store::create(
        &pool,
        CreateLinkInput {
            url: original.to_string(),
            request_id: None,
            space_id: None,
        },
    )
    .await
    .unwrap();
    let first = queue::reload(&pool, &created.job.unwrap().job_id)
        .await
        .unwrap()
        .unwrap();
    assert!(sink::commit(
        &pool,
        directory.path(),
        &first.request,
        &CaptureCancellation::default(),
        &first.expected,
        sink::Update::Fetch(sink::FetchedPage {
            page: crate::link_details::PageDetails {
                url: original.to_string(),
                title: Some("Fetched page".to_string()),
                readable_text: "Kept page words".to_string(),
                ..Default::default()
            },
            main_image: None,
            icon: None
        })
    )
    .await
    .unwrap());
    let current = queue::reload(&pool, &first.request.job_id)
        .await
        .unwrap()
        .unwrap();
    assert!(sink::commit(
        &pool,
        directory.path(),
        &current.request,
        &CaptureCancellation::default(),
        &current.expected,
        super::shared_tests::pair(80)
    )
    .await
    .unwrap());
    let recapture = store::request_capture(&pool, &created.memory_id)
        .await
        .unwrap();
    let job = queue::reload(&pool, &recapture.job.unwrap().job_id)
        .await
        .unwrap()
        .unwrap();
    let request = &job.request;
    sqlx::query(
        "UPDATE link_capture_jobs SET fetch_state = 'ready', retry_at = 123 WHERE job_id = $1",
    )
    .bind(&request.job_id)
    .execute(&pool)
    .await
    .unwrap();
    let before: String = sqlx::query_scalar("SELECT payload_json FROM memories WHERE id = $1")
        .bind(&created.memory_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    let bindings: i64 =
        sqlx::query_scalar("SELECT count(*) FROM memory_attachments WHERE memory_id = $1")
            .bind(&created.memory_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let (_, upgraded) = screenshot_url(&request.url, true).unwrap();

    queue::fail_capture(&pool, &job, upgraded, "load_failed")
        .await
        .unwrap();
    pool.close().await;
    let pool = crate::testing::open_pool(&database).await;
    let after = store::get(&pool, &created.memory_id).await.unwrap();
    let job = after.job.unwrap();
    assert_eq!(after.source_url, original);
    assert_eq!(after.details.resolved_url.as_deref(), Some(original));
    assert_eq!(after.details.title.as_deref(), Some("Fetched page"));
    assert_eq!(after.details.readable_text, "Kept page words");
    assert_eq!(after.details.screenshots.len(), 2);
    assert_eq!(job.fetch_state, LinkJobState::Ready);
    assert_eq!(job.capture_state, LinkJobState::Disabled);
    assert_eq!(job.last_error.as_deref(), Some(INSECURE_PAGE));
    assert_eq!(job.disabled_reason, None);
    assert_eq!(job.attempts, 0);
    assert_eq!(job.retry_at, None);
    assert!(matches!(
        queue::next(&pool, true).await.unwrap(),
        queue::NextWork::Idle
    ));
    let payload: String = sqlx::query_scalar("SELECT payload_json FROM memories WHERE id = $1")
        .bind(&created.memory_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(payload, before);
    let remaining: i64 =
        sqlx::query_scalar("SELECT count(*) FROM memory_attachments WHERE memory_id = $1")
            .bind(&created.memory_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(remaining, bindings);
    let manual = store::request_capture(&pool, &created.memory_id)
        .await
        .unwrap()
        .job
        .unwrap();
    assert_eq!(manual.capture_state, LinkJobState::Pending);
    assert_ne!(manual.capture_generation, job.capture_generation);
    assert_eq!(manual.last_error, None);
}

#[tokio::test]
async fn an_ordinary_https_failure_keeps_the_existing_retry_policy() {
    let pool = crate::testing::migrated_pool(std::path::Path::new(":memory:")).await;
    let created = store::create(
        &pool,
        CreateLinkInput {
            url: "https://example.com/page".to_string(),
            request_id: None,
            space_id: None,
        },
    )
    .await
    .unwrap();
    let job = queue::reload(&pool, &created.job.unwrap().job_id)
        .await
        .unwrap()
        .unwrap();
    queue::fail_capture(&pool, &job, false, "load_failed")
        .await
        .unwrap();
    let job = store::get(&pool, &created.memory_id)
        .await
        .unwrap()
        .job
        .unwrap();
    assert_eq!(job.capture_state, LinkJobState::Retry);
    assert_eq!(job.last_error.as_deref(), Some("load_failed"));
    assert_eq!(job.attempts, 1);
    assert!(job.retry_at.is_some());
}

#[tokio::test]
async fn an_upgraded_failure_after_peer_replacement_keeps_the_peer_pair_and_offers_stale_recovery()
{
    use crate::sync::exchange::tests::fixture::{pull_between, Peer};
    let sender = Peer::new("http-sender").await;
    let receiver = Peer::new("http-receiver").await;
    let created = store::create(
        sender.pool(),
        CreateLinkInput {
            url: "http://example.com/page".to_string(),
            request_id: None,
            space_id: None,
        },
    )
    .await
    .unwrap();
    let first = queue::reload(sender.pool(), &created.job.unwrap().job_id)
        .await
        .unwrap()
        .unwrap();
    assert!(sink::commit(
        sender.pool(),
        &sender.attachments(),
        &first.request,
        &CaptureCancellation::default(),
        &first.expected,
        super::shared_tests::pair(20)
    )
    .await
    .unwrap());
    assert!(pull_between(&receiver, &sender)
        .await
        .unwrap()
        .is_complete());
    let local = store::request_capture(receiver.pool(), &created.memory_id)
        .await
        .unwrap();
    let old = queue::reload(receiver.pool(), &local.job.unwrap().job_id)
        .await
        .unwrap()
        .unwrap();
    let refreshed = store::request_capture(sender.pool(), &created.memory_id)
        .await
        .unwrap();
    let newer = queue::reload(sender.pool(), &refreshed.job.unwrap().job_id)
        .await
        .unwrap()
        .unwrap();
    assert!(sink::commit(
        sender.pool(),
        &sender.attachments(),
        &newer.request,
        &CaptureCancellation::default(),
        &newer.expected,
        super::shared_tests::pair(220)
    )
    .await
    .unwrap());
    assert!(pull_between(&receiver, &sender)
        .await
        .unwrap()
        .is_complete());
    let before = receiver.aggregate_bytes(&created.memory_id).await;

    queue::fail_capture(receiver.pool(), &old, true, "load_failed")
        .await
        .unwrap();

    assert_eq!(receiver.aggregate_bytes(&created.memory_id).await, before);
    assert_eq!(before, sender.aggregate_bytes(&created.memory_id).await);
    let job = store::get(receiver.pool(), &created.memory_id)
        .await
        .unwrap()
        .job
        .unwrap();
    assert_eq!(job.job_id, old.request.job_id);
    assert_eq!(job.capture_generation, old.request.capture_generation);
    assert_eq!(job.fetch_generation, old.request.fetch_generation);
    assert_eq!(job.capture_state, LinkJobState::Disabled);
    assert_eq!(
        job.last_error.as_deref(),
        Some("Link changed. Capture again to refresh it.")
    );
    assert_eq!(job.attempts, 0);
}

#[tokio::test]
async fn privacy_or_a_new_generation_prevents_a_late_insecure_failure_write() {
    let pool = crate::testing::migrated_pool(std::path::Path::new(":memory:")).await;
    let created = store::create(
        &pool,
        CreateLinkInput {
            url: "http://example.com/page".to_string(),
            request_id: None,
            space_id: None,
        },
    )
    .await
    .unwrap();
    let old = queue::reload(&pool, &created.job.unwrap().job_id)
        .await
        .unwrap()
        .unwrap();
    super::settings::set_enabled(&pool, false).await.unwrap();

    queue::fail_capture(&pool, &old, true, "load_failed")
        .await
        .unwrap();

    let stored: (String, Option<String>) =
        sqlx::query_as("SELECT capture_state, last_error FROM link_capture_jobs WHERE job_id = $1")
            .bind(&old.request.job_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(stored, ("pending".to_string(), None));
    super::settings::set_enabled(&pool, true).await.unwrap();
    let newer = store::request_capture(&pool, &created.memory_id)
        .await
        .unwrap();
    queue::fail_capture(&pool, &old, true, "load_failed")
        .await
        .unwrap();
    let after = store::get(&pool, &created.memory_id)
        .await
        .unwrap()
        .job
        .unwrap();
    assert_eq!(after.job_id, newer.job.unwrap().job_id);
    assert_eq!(after.capture_state, LinkJobState::Pending);
    assert_eq!(after.last_error, None);
}

#[tokio::test]
async fn a_new_peer_pair_clears_only_the_insecure_message_without_queuing_work() {
    use crate::sync::exchange::tests::fixture::{pull_between, Peer};
    let sender = Peer::new("http-refresh-sender").await;
    let receiver = Peer::new("http-refresh-receiver").await;
    let created = store::create(
        sender.pool(),
        CreateLinkInput {
            url: "http://example.com/page".to_string(),
            request_id: None,
            space_id: None,
        },
    )
    .await
    .unwrap();
    let first = queue::reload(sender.pool(), &created.job.unwrap().job_id)
        .await
        .unwrap()
        .unwrap();
    assert!(sink::commit(
        sender.pool(),
        &sender.attachments(),
        &first.request,
        &CaptureCancellation::default(),
        &first.expected,
        super::shared_tests::pair(20)
    )
    .await
    .unwrap());
    assert!(pull_between(&receiver, &sender)
        .await
        .unwrap()
        .is_complete());
    let local = store::request_capture(receiver.pool(), &created.memory_id)
        .await
        .unwrap();
    let pending = queue::reload(receiver.pool(), &local.job.unwrap().job_id)
        .await
        .unwrap()
        .unwrap();
    sqlx::query("UPDATE link_capture_jobs SET fetch_state = 'ready' WHERE job_id = $1")
        .bind(&pending.request.job_id)
        .execute(receiver.pool())
        .await
        .unwrap();
    queue::fail_capture(receiver.pool(), &pending, true, "load_failed")
        .await
        .unwrap();
    let baseline: String =
        sqlx::query_scalar("SELECT expected_details_json FROM link_capture_jobs WHERE job_id = $1")
            .bind(&pending.request.job_id)
            .fetch_one(receiver.pool())
            .await
            .unwrap();

    sqlx::query("UPDATE memories SET title = 'A new title' WHERE id = $1")
        .bind(&created.memory_id)
        .execute(sender.pool())
        .await
        .unwrap();
    assert!(pull_between(&receiver, &sender)
        .await
        .unwrap()
        .is_complete());
    let unchanged = store::get(receiver.pool(), &created.memory_id)
        .await
        .unwrap()
        .job
        .unwrap();
    assert_eq!(unchanged.capture_state, LinkJobState::Disabled);
    assert_eq!(unchanged.last_error.as_deref(), Some(INSECURE_PAGE));

    let recapture = store::request_capture(sender.pool(), &created.memory_id)
        .await
        .unwrap();
    let newer = queue::reload(sender.pool(), &recapture.job.unwrap().job_id)
        .await
        .unwrap()
        .unwrap();
    assert!(sink::commit(
        sender.pool(),
        &sender.attachments(),
        &newer.request,
        &CaptureCancellation::default(),
        &newer.expected,
        super::shared_tests::pair(220)
    )
    .await
    .unwrap());
    assert!(pull_between(&receiver, &sender)
        .await
        .unwrap()
        .is_complete());

    let received = store::get(receiver.pool(), &created.memory_id)
        .await
        .unwrap();
    assert_eq!(
        received.details,
        store::get(sender.pool(), &created.memory_id)
            .await
            .unwrap()
            .details
    );
    assert_eq!(
        receiver.aggregate_bytes(&created.memory_id).await,
        sender.aggregate_bytes(&created.memory_id).await
    );
    let job = received.job.unwrap();
    assert_eq!(job.capture_state, LinkJobState::Ready);
    assert_eq!(job.last_error, None);
    assert_eq!(job.disabled_reason, None);
    assert_eq!(job.retry_at, None);
    assert_eq!(job.attempts, 0);
    assert_eq!(job.job_id, pending.request.job_id);
    assert_eq!(job.fetch_generation, pending.request.fetch_generation);
    assert_eq!(job.capture_generation, pending.request.capture_generation);
    let after: String =
        sqlx::query_scalar("SELECT expected_details_json FROM link_capture_jobs WHERE job_id = $1")
            .bind(&pending.request.job_id)
            .fetch_one(receiver.pool())
            .await
            .unwrap();
    assert_eq!(after, baseline);
    assert!(matches!(
        queue::next(receiver.pool(), true).await.unwrap(),
        queue::NextWork::Idle
    ));
}

async fn manual_insecure_job(
    pool: &sqlx::SqlitePool,
    directory: &std::path::Path,
) -> (String, queue::PendingJob) {
    let created = store::create(
        pool,
        CreateLinkInput {
            url: "http://example.com/page".to_string(),
            request_id: None,
            space_id: None,
        },
    )
    .await
    .unwrap();
    let first = queue::reload(pool, &created.job.unwrap().job_id)
        .await
        .unwrap()
        .unwrap();
    assert!(sink::commit(
        pool,
        directory,
        &first.request,
        &CaptureCancellation::default(),
        &first.expected,
        fetched_http_page("Kept page")
    )
    .await
    .unwrap());
    let first = queue::reload(pool, &first.request.job_id)
        .await
        .unwrap()
        .unwrap();
    queue::fail_capture(pool, &first, true, "capture_load_failed")
        .await
        .unwrap();
    let manual = store::request_capture(pool, &created.memory_id)
        .await
        .unwrap()
        .job
        .unwrap();
    assert_ne!(manual.job_id, first.request.job_id);
    assert_ne!(manual.fetch_generation, first.request.fetch_generation);
    assert_ne!(manual.capture_generation, first.request.capture_generation);
    assert_eq!(manual.fetch_state, LinkJobState::Pending);
    assert_eq!(manual.capture_state, LinkJobState::Pending);
    assert_eq!(manual.last_error, None);
    let job = queue::reload(pool, &manual.job_id).await.unwrap().unwrap();
    queue::fail_capture(pool, &job, true, "capture_load_failed")
        .await
        .unwrap();
    (created.memory_id, job)
}

fn fetched_http_page(title: &str) -> sink::Update {
    sink::Update::Fetch(sink::FetchedPage {
        page: crate::link_details::PageDetails {
            url: "http://example.com/page".to_string(),
            title: Some(title.to_string()),
            readable_text: "Kept page words".to_string(),
            ..Default::default()
        },
        main_image: None,
        icon: None,
    })
}

#[tokio::test]
async fn fetch_retries_preserve_the_manual_insecure_capture_result() {
    let directory = tempfile::tempdir().unwrap();
    let pool = crate::testing::migrated_pool(std::path::Path::new(":memory:")).await;
    let (memory_id, job) = manual_insecure_job(&pool, directory.path()).await;
    for attempts in 1..=3 {
        queue::retry(
            &pool,
            &job.request,
            queue::Stage::Fetch,
            "Could not fetch page details",
        )
        .await
        .unwrap();
        let current = store::get(&pool, &memory_id).await.unwrap();
        assert_eq!(current.details.title.as_deref(), Some("Kept page"));
        let current = current.job.unwrap();
        assert_eq!(current.capture_state, LinkJobState::Disabled);
        assert_eq!(current.last_error.as_deref(), Some(INSECURE_PAGE));
        assert_eq!(current.fetch_state, LinkJobState::Retry);
        assert_eq!(current.attempts, attempts);
        assert!(current.retry_at.is_some());
        assert_eq!(current.disabled_reason, None);
        assert!(
            !queue::reload(&pool, &job.request.job_id)
                .await
                .unwrap()
                .unwrap()
                .capture
        );
    }
}

#[tokio::test]
async fn a_recovered_fetch_preserves_the_manual_insecure_capture_result() {
    let directory = tempfile::tempdir().unwrap();
    let pool = crate::testing::migrated_pool(std::path::Path::new(":memory:")).await;
    let (memory_id, job) = manual_insecure_job(&pool, directory.path()).await;
    assert!(sink::commit(
        &pool,
        directory.path(),
        &job.request,
        &CaptureCancellation::default(),
        &job.expected,
        fetched_http_page("Recovered page")
    )
    .await
    .unwrap());
    let current = store::get(&pool, &memory_id).await.unwrap();
    assert_eq!(current.details.title.as_deref(), Some("Recovered page"));
    let current = current.job.unwrap();
    assert_eq!(current.capture_state, LinkJobState::Disabled);
    assert_eq!(current.last_error.as_deref(), Some(INSECURE_PAGE));
    assert_eq!(current.fetch_state, LinkJobState::Ready);
    assert_eq!(current.disabled_reason, None);
    assert_eq!(current.retry_at, None);
    assert_eq!(current.attempts, 0);
    assert!(matches!(
        queue::next(&pool, true).await.unwrap(),
        queue::NextWork::Idle
    ));
}
