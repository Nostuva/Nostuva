use std::future::Future;
use std::sync::Arc;
use std::task::Poll;

use super::admission::CaptureAdmission;
use crate::links::capture::CaptureCancellation;
use crate::links::{model::CreateLinkInput, queue, shared_tests, sink, store};

#[tokio::test]
async fn availability_lost_while_waiting_for_the_transaction_preserves_the_old_pair_and_job() {
    let pool = crate::testing::migrated_pool(std::path::Path::new(":memory:")).await;
    let directory = tempfile::tempdir().unwrap();
    let created = store::create(
        &pool,
        CreateLinkInput {
            url: "https://example.com/page".into(),
            request_id: None,
            space_id: None,
        },
    )
    .await
    .unwrap();
    let job = match queue::next(&pool, true).await.unwrap() {
        queue::NextWork::Job(job) => job,
        _ => panic!("ready link"),
    };
    let before = store::get(&pool, &created.memory_id).await.unwrap();
    let admission = Arc::new(CaptureAdmission::default());
    admission.reopen(admission.generation()).unwrap();
    let pair = admission.begin_pair().unwrap();
    let output = shared_tests::pair(90);
    let cancellation = CaptureCancellation::default();
    let connection = pool.acquire().await.unwrap();
    {
        let writing = sink::commit_guarded(
            &pool,
            directory.path(),
            &job.request,
            &cancellation,
            &job.expected,
            output,
            || pair.check().is_ok(),
        );
        tokio::pin!(writing);
        std::future::poll_fn(|context| {
            assert!(writing.as_mut().poll(context).is_pending());
            Poll::Ready(())
        })
        .await;

        admission.invalidate();
        drop(connection);
        assert_eq!(writing.await.unwrap(), sink::CommitOutcome::NotAdmitted);
    }
    let after = store::get(&pool, &created.memory_id).await.unwrap();
    assert_eq!(after.details, before.details);
    assert_eq!(
        serde_json::to_value(&after.job).unwrap(),
        serde_json::to_value(&before.job).unwrap()
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM attachments")
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);

    drop(pair);
    admission.reopen(admission.generation()).unwrap();
    let fresh = admission.begin_pair().unwrap();
    assert_eq!(
        sink::commit_guarded(
            &pool,
            directory.path(),
            &job.request,
            &cancellation,
            &job.expected,
            shared_tests::pair(90),
            || fresh.check().is_ok()
        )
        .await
        .unwrap(),
        sink::CommitOutcome::Committed
    );
    assert_eq!(
        store::get(&pool, &created.memory_id)
            .await
            .unwrap()
            .details
            .screenshots
            .len(),
        2
    );
    assert_eq!(
        sink::commit_guarded(
            &pool,
            directory.path(),
            &job.request,
            &cancellation,
            &job.expected,
            shared_tests::pair(130),
            || fresh.check().is_ok(),
        )
        .await
        .unwrap(),
        sink::CommitOutcome::SourceChanged
    );
}
