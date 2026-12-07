use super::*;

struct HoldCase {
    runner: LinkCaptureRunner,
    reservation: Option<ManualReservation>,
    key: BrowserSessionKey,
    observer: Arc<SessionObserver>,
    pair: Option<PairAdmission>,
    native: Arc<FakeCleanup>,
    process: AppAvailabilitySource,
}

impl HoldCase {
    async fn new(protected: bool) -> Self {
        let runner = LinkCaptureRunner::new();
        let reservation = runner
            .reserve_manual(&CaptureCancellation::default())
            .await
            .unwrap();
        let (key, observer, pair) = observer(protected);
        let process = AppAvailabilitySource::new();
        process.foreground_observed();
        Self {
            runner,
            reservation: Some(reservation),
            key,
            observer,
            pair: Some(pair),
            native: Arc::new(FakeCleanup::new(false, false)),
            process,
        }
    }

    fn start<F, C>(&mut self, commit: F) -> Finalization
    where
        F: FnOnce(Arc<CommitAdmission>) -> C + Send + 'static,
        C: Future<Output = Result<(), BrowserError>> + Send + 'static,
    {
        super::super::spawn(
            self.reservation.take().unwrap(),
            self.native.clone(),
            self.observer.clone(),
            self.process.subscribe(),
            self.pair.take().unwrap(),
            commit,
        )
    }

    fn assert_discarded(&self) {
        assert_eq!(self.native.relocks.load(Ordering::SeqCst), 1);
        assert!(self.runner.allows_work(true));
        assert!(!self.runner.producer_requires_restart());
    }
}

#[tokio::test]
async fn normal_process_close_waits_for_foreground_then_commits_for_both_kinds() {
    for protected in [false, true] {
        let mut case = HoldCase::new(protected).await;
        let called = Arc::new(AtomicBool::new(false));
        let committed = called.clone();
        let ticket = case.start(move |admission| async move {
            admission.check()?;
            committed.store(true, Ordering::SeqCst);
            Ok(())
        });
        case.native.started.notified().await;
        let epoch = case.process.availability_unresolved();
        case.native.release.add_permits(1);
        tokio::time::sleep(Duration::from_millis(30)).await;
        assert!(!called.load(Ordering::SeqCst));
        assert!(case.process.resolve(epoch, true));
        ticket.wait().await.unwrap();
        assert!(called.load(Ordering::SeqCst));
        assert_eq!(case.native.relocks.load(Ordering::SeqCst), 0);
        assert!(case.runner.allows_work(true));
    }
}

#[tokio::test]
async fn a_closed_view_needs_no_foreground_callback_when_the_process_is_foreground() {
    let mut case = HoldCase::new(true).await;
    let ticket = case.start(|admission| async move { admission.check() });
    case.native.started.notified().await;
    case.observer
        .observe(BrowserAction::AvailabilityUnresolved {
            key: case.key.clone(),
        });
    case.native.release.add_permits(1);
    ticket.wait().await.unwrap();
    assert_eq!(case.native.relocks.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn unresolved_expiry_discards_and_relocks_before_releasing_the_reservation() {
    let mut case = HoldCase::new(true).await;
    let ticket = case.start(|_| async { panic!("an expired pair cannot commit") });
    case.native.started.notified().await;
    case.process.availability_unresolved();
    case.native.release.add_permits(1);
    tokio::time::timeout(Duration::from_secs(2), ticket.wait())
        .await
        .unwrap()
        .unwrap_err();
    case.assert_discarded();
}

#[tokio::test]
async fn real_background_and_a_quick_out_and_back_both_discard_and_relock() {
    for return_to_foreground in [false, true] {
        let mut case = HoldCase::new(true).await;
        let ticket = case.start(|_| async { panic!("a background generation cannot commit") });
        case.native.started.notified().await;
        case.process.background_observed();
        if return_to_foreground {
            case.process.foreground_observed();
        }
        case.native.release.add_permits(1);
        assert_eq!(ticket.wait().await, Err(BrowserError::Cancelled));
        case.assert_discarded();
    }
}

#[tokio::test]
async fn foreground_unresolved_flips_never_extend_the_first_hold_deadline() {
    let mut case = HoldCase::new(true).await;
    let ticket = case.start(|_| async { panic!("an expired flapping hold cannot commit") });
    case.native.started.notified().await;
    case.process.availability_unresolved();
    tokio::time::sleep(Duration::from_millis(120)).await;
    case.process.foreground_observed();
    case.process.availability_unresolved();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(case.native.relocks.load(Ordering::SeqCst), 1);
    case.native.release.add_permits(1);
    assert_eq!(ticket.wait().await, Err(BrowserError::Cancelled));
    case.assert_discarded();
}

#[tokio::test]
async fn lagged_ordered_transitions_fail_closed_even_when_latest_truth_is_foreground() {
    let mut case = HoldCase::new(true).await;
    let ticket = case.start(|_| async { panic!("a lagged stream cannot commit") });
    case.native.started.notified().await;
    for _ in 0..40 {
        case.process.availability_unresolved();
        case.process.foreground_observed();
    }
    case.native.release.add_permits(1);
    assert_eq!(ticket.wait().await, Err(BrowserError::Cancelled));
    case.assert_discarded();
}

#[tokio::test]
async fn privacy_lock_relock_and_page_invalidations_during_a_hold_are_irreversible() {
    for event in 0..4 {
        let mut case = HoldCase::new(true).await;
        let ticket = case.start(|_| async { panic!("an invalidated hold cannot commit") });
        case.native.started.notified().await;
        case.process.availability_unresolved();
        match event {
            0 => case.observer.fail(BrowserError::Cancelled),
            1 => case
                .observer
                .observe(BrowserAction::CloseRequested(case.key.clone())),
            2 => case.observer.request_relock(),
            _ => case.observer.observe(BrowserAction::PageChanged(
                crate::links::browser::BrowserPageState {
                    key: case.key.clone(),
                    viewed_url: "https://example.com/changed".into(),
                    document_generation: 2,
                    can_go_back: true,
                    loading: false,
                },
            )),
        }
        case.process.foreground_observed();
        case.native.release.add_permits(1);
        assert!(ticket.wait().await.is_err());
        case.assert_discarded();
    }
}

#[tokio::test]
async fn unresolved_after_transaction_admission_refuses_the_next_check_even_after_foreground() {
    let mut case = HoldCase::new(true).await;
    let (send, started) = oneshot::channel();
    let resume = Arc::new(Notify::new());
    let wait = resume.clone();
    let ticket = case.start(move |admission| async move {
        admission.check()?;
        send.send(()).unwrap();
        wait.notified().await;
        assert!(admission.check().is_err());
        Err(BrowserError::Stale)
    });
    case.native.release.add_permits(1);
    started.await.unwrap();
    case.process.availability_unresolved();
    case.process.foreground_observed();
    resume.notify_one();
    assert_eq!(ticket.wait().await, Err(BrowserError::Stale));
    case.assert_discarded();
}

#[tokio::test]
async fn an_ordinary_pair_with_unknown_initial_process_truth_cannot_commit() {
    let mut case = HoldCase::new(false).await;
    case.process = AppAvailabilitySource::new();
    let ticket = case.start(|_| async { panic!("unknown truth cannot commit") });
    case.process.foreground_observed();
    case.native.release.add_permits(1);
    assert_eq!(ticket.wait().await, Err(BrowserError::Cancelled));
    assert_eq!(case.native.relocks.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn unresolved_after_sql_mutation_rolls_back_the_job_attachments_and_payload() {
    use crate::links::{model::CreateLinkInput, queue, shared_tests, sink, store};
    let mut case = HoldCase::new(false).await;
    let pool = crate::testing::migrated_pool(std::path::Path::new(":memory:")).await;
    let directory = tempfile::tempdir().unwrap();
    let created = store::create(
        &pool,
        CreateLinkInput {
            url: "https://example.com/hold".into(),
            request_id: None,
            space_id: None,
        },
    )
    .await
    .unwrap();
    let job = match queue::next(&pool, true).await.unwrap() {
        queue::NextWork::Job(job) => job,
        _ => panic!("capture job missing"),
    };
    let before = store::get(&pool, &created.memory_id).await.unwrap();
    let writing_pool = pool.clone();
    let path = directory.path().to_owned();
    let process = case.process.clone();
    let checks = Arc::new(AtomicUsize::new(0));
    let observed_checks = checks.clone();
    let ticket = case.start(move |admission| async move {
        let result = sink::commit_guarded(
            &writing_pool,
            &path,
            &job.request,
            &CaptureCancellation::default(),
            &job.expected,
            shared_tests::pair(90),
            || {
                if observed_checks.fetch_add(1, Ordering::SeqCst) == 3 {
                    process.availability_unresolved();
                    process.foreground_observed();
                }
                admission.check().is_ok()
            },
        )
        .await
        .unwrap();
        assert_eq!(result, sink::CommitOutcome::NotAdmitted);
        Err(BrowserError::Stale)
    });
    case.native.release.add_permits(1);
    assert_eq!(ticket.wait().await, Err(BrowserError::Stale));
    assert_eq!(checks.load(Ordering::SeqCst), 4);
    let after = store::get(&pool, &created.memory_id).await.unwrap();
    assert_eq!(after.details, before.details);
    assert_eq!(
        serde_json::to_value(after.job).unwrap(),
        serde_json::to_value(before.job).unwrap()
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM attachments")
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );
    fn remaining_files(directory: &std::path::Path) -> Vec<std::path::PathBuf> {
        std::fs::read_dir(directory)
            .unwrap()
            .flat_map(|entry| {
                let entry = entry.unwrap();
                if entry.file_type().unwrap().is_dir() {
                    remaining_files(&entry.path())
                } else {
                    vec![entry.path()]
                }
            })
            .collect()
    }
    assert!(remaining_files(directory.path()).is_empty());
}

#[tokio::test]
async fn resolved_focus_history_before_the_pair_neither_poisons_nor_overflows_the_close_hold() {
    let mut case = HoldCase::new(true).await;
    drop(case.pair.take());
    let subscription = case.process.subscribe();
    for _ in 0..40 {
        case.process.availability_unresolved();
        case.process.foreground_observed();
    }
    tokio::time::sleep(Duration::from_millis(220)).await;
    subscription
        .bind_admission(case.observer.admission())
        .unwrap();
    let pair = case.observer.admission().begin_pair().unwrap();
    let ticket = super::super::spawn(
        case.reservation.take().unwrap(),
        case.native.clone(),
        case.observer.clone(),
        subscription,
        pair,
        |admission| async move { admission.check() },
    );
    case.native.started.notified().await;
    let epoch = case.process.availability_unresolved();
    case.native.release.add_permits(1);
    assert!(case.process.resolve(epoch, true));
    ticket.wait().await.unwrap();
    assert_eq!(case.native.relocks.load(Ordering::SeqCst), 0);
    assert!(case.runner.allows_work(true));
}
