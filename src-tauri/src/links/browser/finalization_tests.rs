use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use tokio::sync::{oneshot, Notify, Semaphore};

use super::*;
use crate::links::browser::AppAvailabilitySource;
use crate::links::browser::{BrowserAction, BrowserObserver};
use crate::links::capture::CaptureCancellation;
use crate::links::worker::{LinkCaptureRunner, ProducerError};

struct NativeWithProcess<N> {
    native: Arc<N>,
    _process: AppAvailabilitySource,
}

#[async_trait::async_trait]
impl<N: NativeCleanup> NativeCleanup for NativeWithProcess<N> {
    async fn close(&self) -> Result<(), BrowserError> {
        self.native.close().await
    }

    async fn relock(&self) -> Result<(), BrowserError> {
        self.native.relock().await
    }
}

fn spawn<N, F, C>(
    reservation: ManualReservation,
    native: Arc<N>,
    observer: Arc<SessionObserver>,
    pair: PairAdmission,
    commit: F,
) -> Finalization
where
    N: NativeCleanup,
    F: FnOnce(Arc<CommitAdmission>) -> C + Send + 'static,
    C: Future<Output = Result<(), BrowserError>> + Send + 'static,
{
    let process = AppAvailabilitySource::new();
    process.foreground_observed();
    let subscription = process.subscribe();
    let native = Arc::new(NativeWithProcess {
        native,
        _process: process,
    });
    super::spawn(reservation, native, observer, subscription, pair, commit)
}

struct FakeCleanup {
    started: Notify,
    release: Semaphore,
    relocked: Notify,
    relocks: AtomicUsize,
    fails: bool,
}

impl FakeCleanup {
    fn new(ready: bool, fails: bool) -> Self {
        Self {
            started: Notify::new(),
            release: Semaphore::new(usize::from(ready)),
            relocked: Notify::new(),
            relocks: AtomicUsize::new(0),
            fails,
        }
    }
}

#[async_trait::async_trait]
impl NativeCleanup for FakeCleanup {
    async fn close(&self) -> Result<(), BrowserError> {
        self.started.notify_one();
        self.release.acquire().await.unwrap().forget();
        if self.fails {
            Err(BrowserError::NativeFailure)
        } else {
            Ok(())
        }
    }
    async fn relock(&self) -> Result<(), BrowserError> {
        self.relocks.fetch_add(1, Ordering::SeqCst);
        self.relocked.notify_one();
        Ok(())
    }
}

fn observer(protected: bool) -> (BrowserSessionKey, Arc<SessionObserver>, PairAdmission) {
    let key = BrowserSessionKey {
        session_id: uuid::Uuid::new_v4().to_string(),
    };
    let observer = SessionObserver::new(key.clone(), protected);
    observer.observe(BrowserAction::AvailabilityChanged {
        key: key.clone(),
        foreground: true,
    });
    observer
        .admission()
        .reopen(observer.admission().generation())
        .unwrap();
    let pair = observer.admission().begin_pair().unwrap();
    (key, observer, pair)
}

async fn complete(
    mut result: watch::Receiver<Option<Result<(), BrowserError>>>,
) -> Result<(), BrowserError> {
    loop {
        let value = *result.borrow();
        if let Some(value) = value {
            return value;
        }
        result
            .changed()
            .await
            .map_err(|_| BrowserError::CleanupFailed)?;
    }
}

#[tokio::test]
async fn dropping_the_waiter_keeps_the_reservation_through_close_and_the_owned_commit() {
    let runner = LinkCaptureRunner::new();
    let guard = runner
        .reserve_manual(&CaptureCancellation::default())
        .await
        .unwrap();
    let (_, observer, pair) = observer(false);
    let native = Arc::new(FakeCleanup::new(false, false));
    let committed = Arc::new(Notify::new());
    let finish_commit = committed.clone();
    let (started, commit_started) = oneshot::channel();
    let ticket = spawn(
        guard,
        native.clone(),
        observer,
        pair,
        move |admission| async move {
            started.send(()).unwrap();
            finish_commit.notified().await;
            Ok(())
        },
    );
    let result = ticket.completion();
    drop(ticket);
    native.started.notified().await;
    assert!(matches!(
        runner.reserve_manual(&CaptureCancellation::default()).await,
        Err(ProducerError::Busy)
    ));
    assert!(!runner.producer_requires_restart());
    native.release.add_permits(1);
    commit_started.await.unwrap();
    assert!(matches!(
        runner.reserve_manual(&CaptureCancellation::default()).await,
        Err(ProducerError::Busy)
    ));
    committed.notify_one();
    complete(result).await.unwrap();
    let next = runner
        .reserve_manual(&CaptureCancellation::default())
        .await
        .unwrap();
    next.release_after_cleanup();
}

#[tokio::test]
async fn failed_native_close_discards_the_commit_and_requires_restart() {
    let runner = LinkCaptureRunner::new();
    let guard = runner
        .reserve_manual(&CaptureCancellation::default())
        .await
        .unwrap();
    let (_, observer, pair) = observer(true);
    let native = Arc::new(FakeCleanup::new(true, true));
    let called = Arc::new(AtomicBool::new(false));
    let callback_called = called.clone();
    let result = spawn(
        guard,
        native.clone(),
        observer.clone(),
        pair,
        move |admission| async move {
            callback_called.store(true, Ordering::SeqCst);
            Ok(())
        },
    )
    .wait()
    .await;
    assert_eq!(result, Err(BrowserError::CleanupFailed));
    assert!(!called.load(Ordering::SeqCst));
    assert!(runner.producer_requires_restart());
    assert_eq!(native.relocks.load(Ordering::SeqCst), 1);
    assert!(observer.pages().borrow().is_none());
}

#[tokio::test(start_paused = true)]
async fn close_timeout_never_runs_the_commit_or_releases_a_usable_reservation() {
    let runner = LinkCaptureRunner::new();
    let guard = runner
        .reserve_manual(&CaptureCancellation::default())
        .await
        .unwrap();
    let (_, observer, pair) = observer(false);
    let native = Arc::new(FakeCleanup::new(false, false));
    let called = Arc::new(AtomicBool::new(false));
    let callback_called = called.clone();
    let result = spawn(guard, native, observer, pair, move |admission| async move {
        callback_called.store(true, Ordering::SeqCst);
        Ok(())
    })
    .wait()
    .await;
    assert_eq!(result, Err(BrowserError::CleanupFailed));
    assert!(!called.load(Ordering::SeqCst));
    assert!(runner.producer_requires_restart());
}

#[tokio::test]
async fn normal_close_unresolved_then_foreground_preserves_the_returned_pair() {
    let runner = LinkCaptureRunner::new();
    let guard = runner
        .reserve_manual(&CaptureCancellation::default())
        .await
        .unwrap();
    let (key, observer, pair) = observer(false);
    let native = Arc::new(FakeCleanup::new(false, false));
    let ticket = spawn(
        guard,
        native.clone(),
        observer.clone(),
        pair,
        move |admission| async move {
            admission.check()?;
            Ok(())
        },
    );
    native.started.notified().await;
    observer.observe(BrowserAction::AvailabilityUnresolved { key: key.clone() });
    observer.observe(BrowserAction::AvailabilityChanged {
        key,
        foreground: true,
    });
    native.release.add_permits(1);
    ticket.wait().await.unwrap();
    assert!(!runner.producer_requires_restart());
    assert!(observer.pages().borrow().is_none());
    assert!(runner.allows_work(true));
}

#[tokio::test]
async fn protected_background_relocks_while_close_is_still_pending_and_skips_commit() {
    let runner = LinkCaptureRunner::new();
    let guard = runner
        .reserve_manual(&CaptureCancellation::default())
        .await
        .unwrap();
    let (key, observer, pair) = observer(true);
    let native = Arc::new(FakeCleanup::new(false, false));
    let called = Arc::new(AtomicBool::new(false));
    let callback_called = called.clone();
    let ticket = spawn(
        guard,
        native.clone(),
        observer.clone(),
        pair,
        move |admission| async move {
            callback_called.store(true, Ordering::SeqCst);
            Ok(())
        },
    );
    native.started.notified().await;
    observer.observe(BrowserAction::AvailabilityChanged {
        key,
        foreground: false,
    });
    native.relocked.notified().await;
    assert_eq!(native.relocks.load(Ordering::SeqCst), 1);
    assert!(!called.load(Ordering::SeqCst));
    native.release.add_permits(1);
    assert_eq!(ticket.wait().await, Err(BrowserError::Cancelled));
    assert!(!called.load(Ordering::SeqCst));
    assert!(!runner.producer_requires_restart());
}

#[tokio::test]
async fn an_unconfirmed_commit_quarantines_even_after_confirmed_native_close() {
    let runner = LinkCaptureRunner::new();
    let guard = runner
        .reserve_manual(&CaptureCancellation::default())
        .await
        .unwrap();
    let (_, observer, pair) = observer(false);
    let native = Arc::new(FakeCleanup::new(true, false));
    let result = spawn(guard, native, observer, pair, |admission| async {
        Err(BrowserError::CleanupFailed)
    })
    .wait()
    .await;
    assert_eq!(result, Err(BrowserError::CleanupFailed));
    assert!(runner.producer_requires_restart());
}

#[tokio::test]
async fn protected_background_during_commit_relocks_before_the_reservation_can_release() {
    let runner = LinkCaptureRunner::new();
    let guard = runner
        .reserve_manual(&CaptureCancellation::default())
        .await
        .unwrap();
    let (key, observer, pair) = observer(true);
    let native = Arc::new(FakeCleanup::new(true, false));
    let finish_commit = Arc::new(Notify::new());
    let commit_wait = finish_commit.clone();
    let (started, commit_started) = oneshot::channel();
    let process = AppAvailabilitySource::new();
    process.foreground_observed();
    let ticket = super::spawn(
        guard,
        native.clone(),
        observer.clone(),
        process.subscribe(),
        pair,
        move |admission| async move {
            started.send(()).unwrap();
            commit_wait.notified().await;
            Err(BrowserError::Stale)
        },
    );
    commit_started.await.unwrap();
    observer.observe(BrowserAction::AvailabilityChanged {
        key,
        foreground: false,
    });
    assert!(!observer.cancellation().is_cancelled());
    assert_eq!(native.relocks.load(Ordering::SeqCst), 0);
    process.background_observed();
    tokio::time::timeout(Duration::from_secs(2), native.relocked.notified())
        .await
        .unwrap();
    assert_eq!(native.relocks.load(Ordering::SeqCst), 1);
    assert!(matches!(
        runner.reserve_manual(&CaptureCancellation::default()).await,
        Err(ProducerError::Busy)
    ));
    finish_commit.notify_one();
    assert_eq!(ticket.wait().await, Err(BrowserError::Stale));
    assert!(!runner.producer_requires_restart());
    assert!(runner.allows_work(true));
}

struct SlowRelock {
    started: Notify,
    release: Semaphore,
}

#[async_trait::async_trait]
impl NativeCleanup for SlowRelock {
    async fn close(&self) -> Result<(), BrowserError> {
        Ok(())
    }
    async fn relock(&self) -> Result<(), BrowserError> {
        self.started.notify_one();
        self.release.acquire().await.unwrap().forget();
        Ok(())
    }
}

#[tokio::test]
async fn the_reservation_stays_owned_until_relock_cleanup_also_finishes() {
    let runner = LinkCaptureRunner::new();
    let guard = runner
        .reserve_manual(&CaptureCancellation::default())
        .await
        .unwrap();
    let (key, observer, pair) = observer(true);
    let native = Arc::new(SlowRelock {
        started: Notify::new(),
        release: Semaphore::new(0),
    });
    observer.observe(BrowserAction::AvailabilityChanged {
        key,
        foreground: false,
    });
    let ticket = spawn(guard, native.clone(), observer, pair, |admission| async {
        panic!("cancelled capture cannot commit")
    });
    native.started.notified().await;
    assert!(matches!(
        runner.reserve_manual(&CaptureCancellation::default()).await,
        Err(ProducerError::Busy)
    ));
    native.release.add_permits(1);
    assert_eq!(ticket.wait().await, Err(BrowserError::Cancelled));
    assert!(runner.allows_work(true));
}

#[tokio::test(start_paused = true)]
async fn unconfirmed_relock_cleanup_requires_restart_and_cannot_release_a_usable_slot() {
    let runner = LinkCaptureRunner::new();
    let guard = runner
        .reserve_manual(&CaptureCancellation::default())
        .await
        .unwrap();
    let (key, observer, pair) = observer(true);
    let native = Arc::new(SlowRelock {
        started: Notify::new(),
        release: Semaphore::new(0),
    });
    observer.observe(BrowserAction::AvailabilityChanged {
        key,
        foreground: false,
    });
    let result = spawn(guard, native, observer, pair, |admission| async {
        panic!("cancelled capture cannot commit")
    })
    .wait()
    .await;
    assert_eq!(result, Err(BrowserError::CleanupFailed));
    assert!(runner.producer_requires_restart());
}

#[tokio::test]
async fn unknown_process_availability_relocks_before_a_protected_commit_can_start() {
    let runner = LinkCaptureRunner::new();
    let guard = runner
        .reserve_manual(&CaptureCancellation::default())
        .await
        .unwrap();
    let (_, observer, pair) = observer(true);
    let native = Arc::new(FakeCleanup::new(true, false));
    let process = AppAvailabilitySource::new();
    let result = super::spawn(
        guard,
        native.clone(),
        observer,
        process.subscribe(),
        pair,
        |admission| async {
            panic!("Unknown process availability cannot admit a protected commit")
        },
    )
    .wait()
    .await;

    assert_eq!(result, Err(BrowserError::Cancelled));
    assert_eq!(native.relocks.load(Ordering::SeqCst), 1);
    assert!(runner.allows_work(true));
}

#[tokio::test]
async fn process_background_after_native_close_relocks_without_any_view_callback() {
    let runner = LinkCaptureRunner::new();
    let guard = runner
        .reserve_manual(&CaptureCancellation::default())
        .await
        .unwrap();
    let (_, observer, pair) = observer(true);
    let native = Arc::new(FakeCleanup::new(true, false));
    let process = AppAvailabilitySource::new();
    process.foreground_observed();
    let finish_commit = Arc::new(Notify::new());
    let commit_wait = finish_commit.clone();
    let (started, commit_started) = oneshot::channel();
    let ticket = super::spawn(
        guard,
        native.clone(),
        observer,
        process.subscribe(),
        pair,
        move |admission| async move {
            started.send(()).unwrap();
            commit_wait.notified().await;
            admission.check()
        },
    );
    commit_started.await.unwrap();

    process.background_observed();
    process.foreground_observed();
    native.relocked.notified().await;
    assert!(matches!(
        runner.reserve_manual(&CaptureCancellation::default()).await,
        Err(ProducerError::Busy)
    ));
    finish_commit.notify_one();

    assert_eq!(ticket.wait().await, Err(BrowserError::Stale));
    assert_eq!(native.relocks.load(Ordering::SeqCst), 1);
    assert!(runner.allows_work(true));
}

#[tokio::test]
async fn unresolved_process_availability_expires_while_only_commit_is_pending() {
    let runner = LinkCaptureRunner::new();
    let guard = runner
        .reserve_manual(&CaptureCancellation::default())
        .await
        .unwrap();
    let (_, observer, pair) = observer(true);
    let native = Arc::new(FakeCleanup::new(true, false));
    let process = AppAvailabilitySource::new();
    process.foreground_observed();
    let finish_commit = Arc::new(Notify::new());
    let commit_wait = finish_commit.clone();
    let (started, commit_started) = oneshot::channel();
    let ticket = super::spawn(
        guard,
        native.clone(),
        observer,
        process.subscribe(),
        pair,
        move |admission| async move {
            started.send(()).unwrap();
            commit_wait.notified().await;
            Err(BrowserError::Stale)
        },
    );
    commit_started.await.unwrap();

    process.availability_unresolved();
    tokio::time::timeout(Duration::from_secs(2), native.relocked.notified())
        .await
        .unwrap();
    finish_commit.notify_one();

    assert_eq!(ticket.wait().await, Err(BrowserError::Stale));
    assert_eq!(native.relocks.load(Ordering::SeqCst), 1);
    assert!(runner.allows_work(true));
}

#[tokio::test]
async fn losing_the_process_source_during_commit_relocks_without_a_view_event() {
    let runner = LinkCaptureRunner::new();
    let guard = runner
        .reserve_manual(&CaptureCancellation::default())
        .await
        .unwrap();
    let (_, observer, pair) = observer(true);
    let native = Arc::new(FakeCleanup::new(true, false));
    let process = AppAvailabilitySource::new();
    process.foreground_observed();
    let finish_commit = Arc::new(Notify::new());
    let commit_wait = finish_commit.clone();
    let (started, commit_started) = oneshot::channel();
    let ticket = super::spawn(
        guard,
        native.clone(),
        observer,
        process.subscribe(),
        pair,
        move |admission| async move {
            started.send(()).unwrap();
            commit_wait.notified().await;
            Err(BrowserError::Stale)
        },
    );
    commit_started.await.unwrap();

    drop(process);
    native.relocked.notified().await;
    finish_commit.notify_one();

    assert_eq!(ticket.wait().await, Err(BrowserError::Stale));
    assert_eq!(native.relocks.load(Ordering::SeqCst), 1);
    assert!(runner.allows_work(true));
}

#[path = "hold_tests.rs"]
mod hold;
