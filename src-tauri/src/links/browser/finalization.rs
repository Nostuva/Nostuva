use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::watch;

use crate::links::capture::CaptureTarget;
use crate::links::worker::ManualReservation;

use super::admission::PairAdmission;
use super::availability::AppAvailabilitySubscription;
use super::commit_hold::CommitAdmission;
use super::observer::SessionObserver;
use super::{
    BrowserAdapter, BrowserError, BrowserSessionKey, BrowserSessionRequest,
    BROWSER_TEARDOWN_SECONDS,
};

#[async_trait::async_trait]
pub(super) trait NativeCleanup: Send + Sync + 'static {
    async fn close(&self) -> Result<(), BrowserError>;
    async fn relock(&self) -> Result<(), BrowserError>;
}

pub(super) struct AdapterCleanup {
    app: tauri::AppHandle,
    adapter: Arc<dyn BrowserAdapter>,
    key: BrowserSessionKey,
    target: CaptureTarget,
}

impl AdapterCleanup {
    pub fn new(
        app: tauri::AppHandle,
        adapter: Arc<dyn BrowserAdapter>,
        request: &BrowserSessionRequest,
    ) -> Self {
        Self {
            app,
            adapter,
            key: request.key().clone(),
            target: request.source().target.clone(),
        }
    }
}

#[async_trait::async_trait]
impl NativeCleanup for AdapterCleanup {
    async fn close(&self) -> Result<(), BrowserError> {
        self.adapter.close(self.app.clone(), self.key.clone()).await
    }

    async fn relock(&self) -> Result<(), BrowserError> {
        let CaptureTarget::Protected {
            space_id,
            session_epoch,
            ..
        } = &self.target
        else {
            return Ok(());
        };
        let space_id = space_id.clone();
        let epoch = crate::vault_session::SessionEpoch(*session_epoch);
        tokio::task::spawn_blocking(move || {
            crate::vault_session::SESSIONS.release_if_current(&space_id, Some(epoch));
        })
        .await
        .map_err(|_| BrowserError::CleanupFailed)
    }
}

pub(super) struct Finalization {
    completion: watch::Receiver<Option<Result<(), BrowserError>>>,
}

impl Finalization {
    pub fn completion(&self) -> watch::Receiver<Option<Result<(), BrowserError>>> {
        self.completion.clone()
    }

    pub async fn wait(mut self) -> Result<(), BrowserError> {
        loop {
            let result = *self.completion.borrow();
            if let Some(result) = result {
                return result;
            }
            if self.completion.changed().await.is_err() {
                return Err(BrowserError::CleanupFailed);
            }
        }
    }
}

pub(super) fn spawn<N, F, C>(
    reservation: ManualReservation,
    native: Arc<N>,
    observer: Arc<SessionObserver>,
    availability: AppAvailabilitySubscription,
    pair: PairAdmission,
    commit: F,
) -> Finalization
where
    N: NativeCleanup,
    F: FnOnce(Arc<CommitAdmission>) -> C + Send + 'static,
    C: Future<Output = Result<(), BrowserError>> + Send + 'static,
{
    let (completion, receive) = watch::channel(None);
    let view = observer.availability_subscription();
    let admission = CommitAdmission::new(pair, observer.clone(), availability, view);
    tokio::spawn(async move {
        let lifetime = admission.clone().monitor();
        tokio::pin!(lifetime);
        let finalizing = finalize(reservation, native, observer, admission, commit);
        tokio::pin!(finalizing);
        let result = tokio::select! {
            biased;
            _ = &mut lifetime => Err(BrowserError::CleanupFailed),
            result = &mut finalizing => result,
        };
        completion.send_replace(Some(result));
    });
    Finalization {
        completion: receive,
    }
}

async fn finalize<N, F, C>(
    reservation: ManualReservation,
    native: Arc<N>,
    observer: Arc<SessionObserver>,
    admission: Arc<CommitAdmission>,
    commit: F,
) -> Result<(), BrowserError>
where
    N: NativeCleanup,
    F: FnOnce(Arc<CommitAdmission>) -> C,
    C: Future<Output = Result<(), BrowserError>>,
{
    let mut relock = observer.relock_requests();
    let mut relock_task = None;
    let initially_relock = *relock.borrow();
    if initially_relock {
        start_relock(&native, &mut relock_task);
    }
    let close = tokio::time::timeout(
        Duration::from_secs(BROWSER_TEARDOWN_SECONDS),
        native.close(),
    );
    tokio::pin!(close);
    let closed = loop {
        tokio::select! {
            result = &mut close => break matches!(result, Ok(Ok(()))),
            changed = relock.changed(), if relock_task.is_none() => {
                let requested = changed.is_ok() && *relock.borrow();
                if requested { start_relock(&native, &mut relock_task); }
            }
        }
    };
    if closed {
        admission.closed();
    }
    let failure = *observer.failures().borrow();
    let mut result = if !closed || failure == Some(BrowserError::CleanupFailed) {
        drop(commit);
        observer.fail(BrowserError::CleanupFailed);
        start_relock(&native, &mut relock_task);
        Err(BrowserError::CleanupFailed)
    } else if let Some(error) = failure {
        drop(commit);
        Err(error)
    } else {
        let commit = async {
            admission.wait_ready().await?;
            commit(admission.clone()).await
        };
        tokio::pin!(commit);
        loop {
            tokio::select! {
                result = &mut commit => break result,
                changed = relock.changed(), if relock_task.is_none() => {
                    let requested = changed.is_ok() && *relock.borrow();
                    if requested { start_relock(&native, &mut relock_task); }
                }
            }
        }
    };
    if result.is_err() && admission.check().is_err() {
        admission.discard();
        if result.is_ok() {
            result = Err(BrowserError::Cancelled);
        }
    }
    if *observer.failures().borrow() == Some(BrowserError::CleanupFailed) {
        result = Err(BrowserError::CleanupFailed);
    }
    let finally_relock = *relock.borrow();
    if finally_relock || result == Err(BrowserError::CleanupFailed) {
        start_relock(&native, &mut relock_task);
    }
    if let Some(task) = relock_task {
        match task.await {
            Ok(Ok(())) => {}
            _ => result = Err(BrowserError::CleanupFailed),
        }
    }
    if *observer.failures().borrow() == Some(BrowserError::CleanupFailed) {
        result = Err(BrowserError::CleanupFailed);
    }
    if result == Err(BrowserError::CleanupFailed) {
        observer.fail(BrowserError::CleanupFailed);
        observer.clear_after_finalization();
        drop(reservation);
    } else {
        observer.clear_after_finalization();
        reservation.release_after_cleanup();
    }
    result
}

fn start_relock<N: NativeCleanup>(
    native: &Arc<N>,
    task: &mut Option<tokio::task::JoinHandle<Result<(), BrowserError>>>,
) {
    if task.is_none() {
        let native = native.clone();
        *task = Some(tokio::spawn(async move {
            tokio::time::timeout(
                Duration::from_secs(BROWSER_TEARDOWN_SECONDS),
                native.relock(),
            )
            .await
            .unwrap_or(Err(BrowserError::CleanupFailed))
        }));
    }
}

#[cfg(test)]
#[path = "finalization_tests.rs"]
mod tests;
