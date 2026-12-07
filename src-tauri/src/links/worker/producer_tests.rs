use super::*;

#[test]
fn producer_privacy_off_on_remains_a_sticky_manual_invalidation() {
    let runner = LinkCaptureRunner::new();
    let mut invalidations = runner.subscribe_privacy_invalidations();
    runner.set_enabled(false);
    runner.set_enabled(true);
    assert!(invalidations.has_changed().unwrap());
    assert_eq!(*invalidations.borrow_and_update(), 1);
    assert!(!invalidations.has_changed().unwrap());
    runner.set_enabled(false);
    runner.set_enabled(true);
    assert!(invalidations.has_changed().unwrap());
    assert_eq!(*invalidations.borrow(), 2);
}

#[tokio::test]
async fn producer_manual_admission_waits_for_preempted_automatic_cleanup() {
    let runner = LinkCaptureRunner::new();
    let mut automatic = runner.producer.automatic().await.unwrap();
    automatic.started();
    let active = CaptureCancellation::default();
    runner.set_active(Some(active.clone()));
    let manual = CaptureCancellation::default();
    let pending = runner.reserve_manual(&manual);
    tokio::pin!(pending);
    assert!(futures_util::poll!(pending.as_mut()).is_pending());
    assert!(active.is_cancelled());
    assert!(!runner.allows_work(true));
    assert!(!runner.producer_requires_restart());
    automatic.release_after_cleanup();
    runner.set_active(None);
    let reserved = pending.await.unwrap();
    assert!(runner.native_work_enabled(true));
    assert!(runner.producer.automatic().await.is_none());
    reserved.release_after_cleanup();
    assert!(runner.allows_work(true));
    assert!(!runner.producer_requires_restart());
}

#[tokio::test]
async fn producer_reservation_before_token_registration_prevents_a_new_automatic_start() {
    let runner = LinkCaptureRunner::new();
    let automatic = runner.producer.automatic().await.unwrap();
    let manual = CaptureCancellation::default();
    let pending = runner.reserve_manual(&manual);
    tokio::pin!(pending);
    assert!(futures_util::poll!(pending.as_mut()).is_pending());
    let late_token = CaptureCancellation::default();
    runner.set_active(Some(late_token.clone()));
    assert!(!runner.allows_work(true));
    assert!(!late_token.is_cancelled());
    runner.set_active(None);
    drop(automatic);
    let reserved = pending.await.unwrap();
    reserved.release_after_cleanup();
    assert!(!runner.producer_requires_restart());
    assert!(runner.allows_work(true));
}

#[tokio::test]
async fn producer_refuses_another_manual_owner_without_cancelling_the_current_one() {
    let runner = LinkCaptureRunner::new();
    let active = CaptureCancellation::default();
    let first = runner.reserve_manual(&active).await.unwrap();
    assert!(matches!(
        runner.reserve_manual(&CaptureCancellation::default()).await,
        Err(ProducerError::Busy)
    ));
    assert!(!active.is_cancelled());
    assert!(runner.native_work_enabled(true));
    first.release_after_cleanup();
    assert!(runner.allows_work(true));
}

#[tokio::test]
async fn producer_cancelled_admission_releases_its_claim_without_quarantine() {
    let runner = LinkCaptureRunner::new();
    let mut automatic = runner.producer.automatic().await.unwrap();
    automatic.started();
    let cancelled = CaptureCancellation::default();
    cancelled.cancel();
    assert!(matches!(
        runner.reserve_manual(&cancelled).await,
        Err(ProducerError::Cancelled)
    ));
    assert!(!runner.producer_requires_restart());
    automatic.release_after_cleanup();
    let next = runner
        .reserve_manual(&CaptureCancellation::default())
        .await
        .unwrap();
    next.release_after_cleanup();
    assert!(runner.allows_work(true));
}

#[tokio::test(start_paused = true)]
async fn producer_unconfirmed_cleanup_times_out_and_only_process_restart_can_recover() {
    let runner = LinkCaptureRunner::new();
    let mut automatic = runner.producer.automatic().await.unwrap();
    automatic.started();
    assert!(matches!(
        runner.reserve_manual(&CaptureCancellation::default()).await,
        Err(ProducerError::RequiresRestart)
    ));
    assert!(runner.producer_requires_restart());
    automatic.release_after_cleanup();
    runner.set_native_available(true);
    runner.set_enabled(true);
    assert!(!runner.allows_work(true));
    assert!(matches!(
        runner.reserve_manual(&CaptureCancellation::default()).await,
        Err(ProducerError::RequiresRestart)
    ));
    assert!(LinkCaptureRunner::new().allows_work(true));
}

#[tokio::test]
async fn producer_unclosed_manual_guard_quarantines_instead_of_releasing_an_uncertain_view() {
    let runner = LinkCaptureRunner::new();
    let guard = runner
        .reserve_manual(&CaptureCancellation::default())
        .await
        .unwrap();
    drop(guard);
    assert!(runner.producer_requires_restart());
    assert!(!runner.allows_work(true));
    assert!(runner.producer.automatic().await.is_none());
}

#[tokio::test]
async fn producer_preemption_preserves_upgraded_http_job_pair_and_retry_budget() {
    let pool = crate::testing::migrated_pool(std::path::Path::new(":memory:")).await;
    let directory = tempfile::tempdir().unwrap();
    let created = super::super::store::create_with_capture_support(
        &pool,
        super::super::model::CreateLinkInput {
            url: "http://example.com/page".into(),
            request_id: None,
            space_id: None,
        },
        true,
    )
    .await
    .unwrap();
    let first = match queue::next(&pool, true).await.unwrap() {
        queue::NextWork::Job(job) => job,
        _ => panic!("expected initial capture"),
    };
    assert!(super::super::sink::commit(
        &pool,
        directory.path(),
        &first.request,
        &CaptureCancellation::default(),
        &first.expected,
        super::super::shared_tests::pair(40),
    )
    .await
    .unwrap());
    super::super::store::request_with_capture_support(&pool, &created.memory_id, true)
        .await
        .unwrap();
    sqlx::query("UPDATE link_capture_jobs SET fetch_state = 'ready', capture_state = 'retry', attempts = 3, retry_at = 0 WHERE memory_id = $1")
        .bind(&created.memory_id).execute(&pool).await.unwrap();
    let job = match queue::next(&pool, true).await.unwrap() {
        queue::NextWork::Job(job) => job,
        _ => panic!("expected retryable native capture"),
    };
    let before = super::super::store::get(&pool, &created.memory_id)
        .await
        .unwrap();
    assert_eq!(before.details.screenshots.len(), 2);
    let before = serde_json::to_value(before).unwrap();
    let runner = LinkCaptureRunner::new();
    let mut automatic = runner.producer.automatic().await.unwrap();
    automatic.started();
    let active = CaptureCancellation::default();
    runner.set_active(Some(active.clone()));
    let manual = CaptureCancellation::default();
    let pending = runner.reserve_manual(&manual);
    tokio::pin!(pending);
    assert!(futures_util::poll!(pending.as_mut()).is_pending());
    assert!(active.is_cancelled());
    assert!(
        process::capture_output(&pool, &job, &active, true, Err("capture_busy".into()))
            .await
            .unwrap()
            .is_none()
    );
    automatic.release_after_cleanup();
    runner.set_active(None);
    let guard = pending.await.unwrap();
    assert!(runner.native_work_enabled(true));
    guard.release_after_cleanup();
    assert!(runner.native_work_enabled(true));
    let after = serde_json::to_value(
        super::super::store::get(&pool, &created.memory_id)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(after, before);
    let selected = match queue::next(&pool, true).await.unwrap() {
        queue::NextWork::Job(job) => job,
        _ => panic!("interrupted capture must remain selectable"),
    };
    assert_eq!(selected.request.job_id, job.request.job_id);
    assert!(!selected.fetch);
    assert!(selected.capture);
}

#[test]
fn producer_defer_and_cleanup_reports_survive_later_plain_cancellation() {
    let token = CaptureCancellation::default();
    token.defer();
    token.cancel();
    assert!(token.is_cancelled());
    assert!(token.is_deferred());
    assert!(!token.has_cleanup_failed());
    token.cleanup_failed();
    assert!(token.has_cleanup_failed());
    assert!(token.is_deferred());
}

#[tokio::test]
async fn producer_busy_defers_only_local_retry_time_and_does_not_starve_other_links() {
    use sqlx::Row;
    let pool = crate::testing::migrated_pool(std::path::Path::new(":memory:")).await;
    for url in ["http://example.com/busy", "http://example.com/ready"] {
        super::super::store::create_with_capture_support(
            &pool,
            super::super::model::CreateLinkInput {
                url: url.into(),
                request_id: None,
                space_id: None,
            },
            true,
        )
        .await
        .unwrap();
    }
    let job = match queue::next(&pool, true).await.unwrap() {
        queue::NextWork::Job(job) => job,
        _ => panic!("ready job"),
    };
    sqlx::query("UPDATE link_capture_jobs SET attempts = 3, last_error = 'previous failure' WHERE job_id = $1")
        .bind(&job.request.job_id).execute(&pool).await.unwrap();
    let dirty_before: i64 =
        sqlx::query_scalar("SELECT COALESCE(SUM(local_revision),0) FROM sync_resource_versions")
            .fetch_one(&pool)
            .await
            .unwrap();
    let row_before = sqlx::query("SELECT * FROM link_capture_jobs WHERE job_id = $1")
        .bind(&job.request.job_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    let result = process::fetch_failure(
        &pool,
        &job,
        &CaptureCancellation::default(),
        &crate::link_details::PageError::Busy,
    )
    .await
    .unwrap();
    let process::ProcessOutcome::Deferred(Some(ticket)) = result else {
        panic!("Busy needs a bounded deferral")
    };
    let row_after = sqlx::query("SELECT * FROM link_capture_jobs WHERE job_id = $1")
        .bind(&job.request.job_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    for column in [
        "job_id",
        "source_url",
        "fetch_generation",
        "capture_generation",
        "fetch_state",
        "capture_state",
        "last_error",
        "disabled_reason",
    ] {
        assert_eq!(
            row_after.get::<Option<String>, _>(column),
            row_before.get::<Option<String>, _>(column),
            "{column}"
        );
    }
    assert_eq!(row_after.get::<i64, _>("attempts"), 3);
    assert!(row_after.get::<i64, _>("retry_at") >= chrono::Utc::now().timestamp_millis() + 4_000);
    let dirty_after: i64 =
        sqlx::query_scalar("SELECT COALESCE(SUM(local_revision),0) FROM sync_resource_versions")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(dirty_after, dirty_before);
    let other = match queue::next(&pool, true).await.unwrap() {
        queue::NextWork::Job(job) => job,
        _ => panic!("other link must run"),
    };
    assert_ne!(job.request.job_id, other.request.job_id);
    sqlx::query("UPDATE link_capture_jobs SET fetch_state = 'ready', capture_state = 'ready' WHERE job_id = $1").bind(other.request.job_id).execute(&pool).await.unwrap();
    assert!(matches!(
        queue::next(&pool, true).await.unwrap(),
        queue::NextWork::Idle
    ));
    assert_eq!(
        queue::next_retry(&pool, true).await.unwrap(),
        Some(ticket.until)
    );
    queue::resume_deferred(&pool, &ticket).await.unwrap();
    let resumed = match queue::next(&pool, true).await.unwrap() {
        queue::NextWork::Job(job) => job,
        _ => panic!("DNS capacity wake must reselect"),
    };
    assert_eq!(job.request.job_id, resumed.request.job_id);
    sqlx::query("UPDATE link_capture_jobs SET fetch_generation = 'replaced', retry_at = 123 WHERE job_id = $1").bind(&job.request.job_id).execute(&pool).await.unwrap();
    assert!(queue::defer(&pool, &job, queue::Stage::Fetch)
        .await
        .unwrap()
        .is_none());
    queue::resume_deferred(&pool, &ticket).await.unwrap();
    let retry: i64 = sqlx::query_scalar("SELECT retry_at FROM link_capture_jobs WHERE job_id = $1")
        .bind(job.request.job_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(retry, 123);
}
