use super::capture::CaptureCancellation;
use super::model::{CreateLinkInput, LinkDetails, LinkDisabledReason, LinkJobState};
use super::source::OrdinarySource;
use super::worker::LinkCaptureRunner;
use super::{queue, settings, shared_tests, sink, store};
use crate::sync::exchange::tests::fixture::{pull_between, Peer};

async fn received_link() -> (Peer, String) {
    let sender = Peer::new("source-sender").await;
    let receiver = Peer::new("source-receiver").await;
    let link = store::create(
        sender.pool(),
        CreateLinkInput {
            url: "https://example.com/prepared".into(),
            request_id: None,
            space_id: None,
        },
    )
    .await
    .unwrap();
    assert!(pull_between(&receiver, &sender)
        .await
        .unwrap()
        .is_complete());
    assert!(store::get(receiver.pool(), &link.memory_id)
        .await
        .unwrap()
        .job
        .is_none());
    (receiver, link.memory_id)
}

fn screenshots(color: u8) -> Vec<super::images::PreparedScreenshot> {
    let sink::Update::Screenshots(screenshots) = shared_tests::pair(color) else {
        panic!("complete pair")
    };
    screenshots
}

#[tokio::test]
async fn preparation_on_a_received_link_is_read_only_and_only_success_creates_its_job() {
    let (peer, id) = received_link().await;
    let runner = LinkCaptureRunner::new();
    let reservation = runner
        .reserve_manual(&CaptureCancellation::default())
        .await
        .unwrap();
    let cancelled = OrdinarySource::load(peer.pool(), &id).await.unwrap();
    let discarded_job = cancelled.request().job_id.clone();
    assert!(cancelled.job_was_absent());
    assert!(store::get(peer.pool(), &id).await.unwrap().job.is_none());
    drop(cancelled);
    assert!(store::get(peer.pool(), &id).await.unwrap().job.is_none());

    let source = OrdinarySource::load(peer.pool(), &id).await.unwrap();
    assert_ne!(source.request().job_id, discarded_job);
    let outcome = sink::commit_prepared(
        peer.pool(),
        &peer.attachments(),
        &source,
        &CaptureCancellation::default(),
        screenshots(70),
        || true,
    )
    .await
    .unwrap();
    assert_eq!(outcome, sink::CommitOutcome::Committed);
    let saved = store::get(peer.pool(), &id).await.unwrap();
    assert_eq!(saved.details.screenshots.len(), 2);
    let job = saved.job.unwrap();
    assert_eq!(job.job_id, source.request().job_id);
    assert_eq!(job.fetch_generation, source.request().fetch_generation);
    assert_eq!(job.capture_generation, source.request().capture_generation);
    assert_eq!(job.fetch_state, LinkJobState::Pending);
    assert_eq!(job.capture_state, LinkJobState::Ready);
    assert_eq!(job.attempts, 0);
    assert!(job.retry_at.is_none());
    assert!(job.disabled_reason.is_none());
    let baseline: String = sqlx::query_scalar(
        "SELECT expected_details_json FROM link_capture_jobs WHERE memory_id=$1",
    )
    .bind(&id)
    .fetch_one(peer.pool())
    .await
    .unwrap();
    assert_eq!(
        serde_json::from_str::<LinkDetails>(&baseline).unwrap(),
        saved.details
    );

    let ready = OrdinarySource::load(peer.pool(), &id).await.unwrap();
    assert!(!ready.job_was_absent());
    assert_eq!(ready.request().job_id, source.request().job_id);
    assert_eq!(
        sink::commit_prepared(
            peer.pool(),
            &peer.attachments(),
            &ready,
            &CaptureCancellation::default(),
            screenshots(120),
            || true
        )
        .await
        .unwrap(),
        sink::CommitOutcome::Committed
    );
    let replaced = store::get(peer.pool(), &id).await.unwrap();
    let job = replaced.job.unwrap();
    assert_eq!(job.job_id, source.request().job_id);
    assert_eq!(job.capture_generation, source.request().capture_generation);
    assert_ne!(replaced.details.screenshots, saved.details.screenshots);
    reservation.release_after_cleanup();
}

#[tokio::test]
async fn an_appearing_job_invalidates_the_absence_receipt_without_changing_that_job() {
    let (peer, id) = received_link().await;
    let source = OrdinarySource::load(peer.pool(), &id).await.unwrap();
    let current = store::request_capture(peer.pool(), &id).await.unwrap();
    let snapshot = serde_json::to_value(&current).unwrap();

    assert_eq!(
        sink::commit_prepared(
            peer.pool(),
            &peer.attachments(),
            &source,
            &CaptureCancellation::default(),
            screenshots(70),
            || true
        )
        .await
        .unwrap(),
        sink::CommitOutcome::SourceChanged
    );
    assert_eq!(
        serde_json::to_value(store::get(peer.pool(), &id).await.unwrap()).unwrap(),
        snapshot
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM attachments")
            .fetch_one(peer.pool())
            .await
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn a_rejected_received_capture_leaves_no_local_job_or_attachment() {
    let (peer, id) = received_link().await;
    let source = OrdinarySource::load(peer.pool(), &id).await.unwrap();
    assert_eq!(
        sink::commit_prepared(
            peer.pool(),
            &peer.attachments(),
            &source,
            &CaptureCancellation::default(),
            screenshots(70),
            || false
        )
        .await
        .unwrap(),
        sink::CommitOutcome::NotAdmitted
    );
    assert!(store::get(peer.pool(), &id).await.unwrap().job.is_none());
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM attachments")
            .fetch_one(peer.pool())
            .await
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn a_prepared_pair_preserves_the_pending_fetch_baseline_after_independent_details_change() {
    let pool = crate::testing::migrated_pool(std::path::Path::new(":memory:")).await;
    let directory = tempfile::tempdir().unwrap();
    let created = store::create(
        &pool,
        CreateLinkInput {
            url: "https://example.com/prepared".into(),
            request_id: None,
            space_id: None,
        },
    )
    .await
    .unwrap();
    let incoming = LinkDetails {
        title: Some("Independent fetched title".into()),
        fetched_at: Some(123),
        ..Default::default()
    };
    sqlx::query("UPDATE memories SET payload_json=$2 WHERE id=$1")
        .bind(&created.memory_id)
        .bind(serde_json::to_string(&incoming).unwrap())
        .execute(&pool)
        .await
        .unwrap();
    let runner = LinkCaptureRunner::new();
    let reservation = runner
        .reserve_manual(&CaptureCancellation::default())
        .await
        .unwrap();
    let source = OrdinarySource::load(&pool, &created.memory_id)
        .await
        .unwrap();
    assert_eq!(
        sink::commit_prepared(
            &pool,
            directory.path(),
            &source,
            &CaptureCancellation::default(),
            screenshots(70),
            || true
        )
        .await
        .unwrap(),
        sink::CommitOutcome::Committed
    );
    let saved = store::get(&pool, &created.memory_id).await.unwrap();
    assert_eq!(saved.details.title, incoming.title);
    assert_eq!(saved.details.fetched_at, incoming.fetched_at);
    let raw: String = sqlx::query_scalar(
        "SELECT expected_details_json FROM link_capture_jobs WHERE memory_id=$1",
    )
    .bind(&created.memory_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let queued: LinkDetails = serde_json::from_str(&raw).unwrap();
    assert_eq!(queued.title, None);
    assert_eq!(queued.fetched_at, None);
    assert_eq!(queued.screenshots, saved.details.screenshots);
    reservation.release_after_cleanup();
    assert!(matches!(
        super::queue::next(&pool, true).await.unwrap(),
        super::queue::NextWork::Changed(_)
    ));
    assert_eq!(
        store::get(&pool, &created.memory_id)
            .await
            .unwrap()
            .job
            .unwrap()
            .fetch_state,
        LinkJobState::Disabled
    );
}

async fn local_link(pool: &sqlx::SqlitePool, capture_supported: bool) -> String {
    store::create_with_capture_support(
        pool,
        CreateLinkInput {
            url: "https://example.com/recovery".into(),
            request_id: None,
            space_id: None,
        },
        capture_supported,
    )
    .await
    .unwrap()
    .memory_id
}

#[tokio::test]
async fn an_explicit_prepared_pair_recovers_the_current_disabled_capture_without_new_generations() {
    for unsupported in [false, true] {
        let pool = crate::testing::migrated_pool(std::path::Path::new(":memory:")).await;
        let directory = tempfile::tempdir().unwrap();
        let id = local_link(&pool, !unsupported).await;
        let source = OrdinarySource::load(&pool, &id).await.unwrap();
        if !unsupported {
            queue::disable(
                &pool,
                source.request(),
                Some(queue::Stage::Capture),
                None,
                Some(super::capture::INSECURE_PAGE),
            )
            .await
            .unwrap();
        }
        let source = OrdinarySource::load(&pool, &id).await.unwrap();
        assert_eq!(
            store::get(&pool, &id)
                .await
                .unwrap()
                .job
                .unwrap()
                .capture_state,
            LinkJobState::Disabled
        );
        assert_eq!(
            sink::commit_prepared(
                &pool,
                directory.path(),
                &source,
                &CaptureCancellation::default(),
                screenshots(60),
                || true
            )
            .await
            .unwrap(),
            sink::CommitOutcome::Committed
        );
        let job = store::get(&pool, &id).await.unwrap().job.unwrap();
        assert_eq!(job.job_id, source.request().job_id);
        assert_eq!(job.fetch_generation, source.request().fetch_generation);
        assert_eq!(job.capture_generation, source.request().capture_generation);
        assert_eq!(job.capture_state, LinkJobState::Ready);
        assert_eq!(job.fetch_state, LinkJobState::Pending);
        assert!(job.disabled_reason.is_none());
        assert!(job.last_error.is_none());
    }
}

#[tokio::test]
async fn prepared_recovery_keeps_fetch_retry_budget_and_obeys_shared_error_precedence() {
    for capture_disabled in [false, true] {
        let pool = crate::testing::migrated_pool(std::path::Path::new(":memory:")).await;
        let directory = tempfile::tempdir().unwrap();
        let id = local_link(&pool, true).await;
        let source = OrdinarySource::load(&pool, &id).await.unwrap();
        if capture_disabled {
            queue::disable(
                &pool,
                source.request(),
                Some(queue::Stage::Capture),
                None,
                Some(super::capture::INSECURE_PAGE),
            )
            .await
            .unwrap();
        }
        queue::retry(
            &pool,
            source.request(),
            queue::Stage::Fetch,
            "Page details retry",
        )
        .await
        .unwrap();
        let before = store::get(&pool, &id).await.unwrap().job.unwrap();
        let source = OrdinarySource::load(&pool, &id).await.unwrap();
        assert_eq!(
            sink::commit_prepared(
                &pool,
                directory.path(),
                &source,
                &CaptureCancellation::default(),
                screenshots(60),
                || true
            )
            .await
            .unwrap(),
            sink::CommitOutcome::Committed
        );
        let after = store::get(&pool, &id).await.unwrap().job.unwrap();
        assert_eq!(after.fetch_state, LinkJobState::Retry);
        assert_eq!(after.capture_state, LinkJobState::Ready);
        assert_eq!(after.attempts, before.attempts);
        assert_eq!(after.retry_at, before.retry_at);
        assert!(after.disabled_reason.is_none());
        assert_eq!(
            after.last_error,
            if capture_disabled {
                None
            } else {
                before.last_error
            }
        );
    }
}

#[tokio::test]
async fn a_prepared_capture_preserves_disabled_fetch_metadata() {
    for capture_disabled in [false, true] {
        let pool = crate::testing::migrated_pool(std::path::Path::new(":memory:")).await;
        let directory = tempfile::tempdir().unwrap();
        let id = local_link(&pool, true).await;
        let source = OrdinarySource::load(&pool, &id).await.unwrap();
        queue::retry(
            &pool,
            source.request(),
            queue::Stage::Fetch,
            "Page details retry",
        )
        .await
        .unwrap();
        queue::disable(
            &pool,
            source.request(),
            Some(queue::Stage::Fetch),
            Some(LinkDisabledReason::NonHtml),
            Some("Page details unavailable"),
        )
        .await
        .unwrap();
        if capture_disabled {
            queue::disable(
                &pool,
                source.request(),
                Some(queue::Stage::Capture),
                Some(LinkDisabledReason::UnsupportedPlatform),
                Some("Screenshot unavailable"),
            )
            .await
            .unwrap();
        }
        let before = store::get(&pool, &id).await.unwrap().job.unwrap();
        let source = OrdinarySource::load(&pool, &id).await.unwrap();
        assert_eq!(
            sink::commit_prepared(
                &pool,
                directory.path(),
                &source,
                &CaptureCancellation::default(),
                screenshots(60),
                || true
            )
            .await
            .unwrap(),
            sink::CommitOutcome::Committed
        );
        let after = store::get(&pool, &id).await.unwrap().job.unwrap();
        assert_eq!(after.fetch_state, LinkJobState::Disabled);
        assert_eq!(after.capture_state, LinkJobState::Ready);
        assert_eq!(after.attempts, before.attempts);
        assert_eq!(after.retry_at, before.retry_at);
        assert_eq!(after.disabled_reason, before.disabled_reason);
        assert_eq!(after.last_error, before.last_error);
    }
}

#[tokio::test]
async fn privacy_still_refuses_a_new_trusted_pair_on_a_current_source() {
    let pool = crate::testing::migrated_pool(std::path::Path::new(":memory:")).await;
    let directory = tempfile::tempdir().unwrap();
    let id = local_link(&pool, true).await;
    let source = OrdinarySource::load(&pool, &id).await.unwrap();
    settings::set_enabled(&pool, false).await.unwrap();
    let before = serde_json::to_value(store::get(&pool, &id).await.unwrap()).unwrap();
    assert_eq!(
        sink::commit_prepared(
            &pool,
            directory.path(),
            &source,
            &CaptureCancellation::default(),
            screenshots(60),
            || true
        )
        .await
        .unwrap(),
        sink::CommitOutcome::NotAdmitted
    );
    assert_eq!(
        serde_json::to_value(store::get(&pool, &id).await.unwrap()).unwrap(),
        before
    );
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
}

#[tokio::test]
async fn partial_job_baselines_discard_but_real_database_failure_stays_an_error() {
    for raw in [None, Some("{")] {
        let pool = crate::testing::migrated_pool(std::path::Path::new(":memory:")).await;
        let directory = tempfile::tempdir().unwrap();
        let id = local_link(&pool, true).await;
        sqlx::query("UPDATE link_capture_jobs SET expected_details_json=$2 WHERE memory_id=$1")
            .bind(&id)
            .bind(raw)
            .execute(&pool)
            .await
            .unwrap();
        let source = OrdinarySource::load(&pool, &id).await.unwrap();
        let before = serde_json::to_value(store::get(&pool, &id).await.unwrap()).unwrap();
        assert_eq!(
            sink::commit_prepared(
                &pool,
                directory.path(),
                &source,
                &CaptureCancellation::default(),
                screenshots(60),
                || true
            )
            .await
            .unwrap(),
            sink::CommitOutcome::SourceChanged
        );
        assert_eq!(
            serde_json::to_value(store::get(&pool, &id).await.unwrap()).unwrap(),
            before
        );
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
    }
    let pool = crate::testing::migrated_pool(std::path::Path::new(":memory:")).await;
    let directory = tempfile::tempdir().unwrap();
    let id = local_link(&pool, true).await;
    let source = OrdinarySource::load(&pool, &id).await.unwrap();
    pool.close().await;
    assert!(sink::commit_prepared(
        &pool,
        directory.path(),
        &source,
        &CaptureCancellation::default(),
        screenshots(60),
        || true
    )
    .await
    .is_err());
}
