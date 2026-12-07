use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use tokio::sync::oneshot;

use super::admission::PairAdmission;
use super::finalization::{self, NativeCleanup};
use super::observer::SessionObserver;
use super::{AppAvailabilitySource, BrowserError, BrowserObserver, BrowserSessionKey};
use crate::links::capture::{CaptureCancellation, CaptureOutput};
use crate::links::worker::ManualReservation;
use crate::links::{images, model::CreateLinkInput, queue, sink, store};

type Closed = oneshot::Sender<Result<(), BrowserError>>;

pub(crate) struct Library {
    pool: sqlx::SqlitePool,
    job: queue::PendingJob,
    memory_id: String,
    directory: PathBuf,
}

pub(crate) async fn library(directory: PathBuf, url: String) -> Library {
    let pool = crate::testing::migrated_pool(&directory.join("library.db")).await;
    let created = store::create(
        &pool,
        CreateLinkInput {
            url,
            request_id: None,
            space_id: None,
        },
    )
    .await
    .unwrap();
    let job = match queue::next(&pool, true).await.unwrap() {
        queue::NextWork::Job(job) => job,
        _ => panic!("native hold fixture needs its capture job"),
    };
    Library {
        pool,
        job,
        memory_id: created.memory_id,
        directory,
    }
}

pub(crate) struct Harness {
    observer: Arc<SessionObserver>,
    pair: Mutex<Option<PairAdmission>>,
    process: AppAvailabilitySource,
    subscription: Mutex<Option<super::availability::AppAvailabilitySubscription>>,
}

impl Harness {
    pub fn new(key: BrowserSessionKey, process: AppAvailabilitySource) -> Arc<Self> {
        Arc::new(Self {
            observer: SessionObserver::new(key, false),
            pair: Mutex::new(None),
            process,
            subscription: Mutex::new(None),
        })
    }

    pub fn observer(&self) -> Arc<dyn BrowserObserver> {
        self.observer.clone()
    }

    pub fn begin_pair(&self) -> CaptureCancellation {
        self.observer
            .admission()
            .reopen(self.observer.admission().generation())
            .unwrap();
        let subscription = self.process.subscribe();
        subscription
            .bind_admission(self.observer.admission())
            .unwrap();
        *self.subscription.lock().unwrap() = Some(subscription);
        let pair = self.observer.admission().begin_pair().unwrap();
        let cancellation = pair.cancellation();
        *self.pair.lock().unwrap() = Some(pair);
        cancellation
    }

    pub async fn finish(
        self: Arc<Self>,
        reservation: ManualReservation,
        output: CaptureOutput,
        library: Library,
        close: oneshot::Sender<Closed>,
    ) -> Result<String, BrowserError> {
        let pair = self.pair.lock().unwrap().take().unwrap();
        pair.mark_returned()?;
        let subscription = self.subscription.lock().unwrap().take().unwrap();
        let Library {
            pool,
            job,
            memory_id,
            directory,
        } = library;
        let native = Arc::new(CloseBridge {
            request: Mutex::new(Some(close)),
        });
        let writing_pool = pool.clone();
        finalization::spawn(
            reservation,
            native,
            self.observer.clone(),
            subscription,
            pair,
            move |admission| async move {
                let screenshots = tokio::task::spawn_blocking(move || {
                    output
                        .screenshots
                        .into_iter()
                        .map(images::screenshot)
                        .collect::<Result<Vec<_>, _>>()
                })
                .await
                .map_err(|_| BrowserError::NativeFailure)?
                .map_err(|_| BrowserError::NativeFailure)?;
                match sink::commit_guarded(
                    &writing_pool,
                    &directory.join("attachments"),
                    &job.request,
                    &CaptureCancellation::default(),
                    &job.expected,
                    sink::Update::Screenshots(screenshots),
                    || admission.check().is_ok(),
                )
                .await
                .map_err(|_| BrowserError::NativeFailure)?
                {
                    sink::CommitOutcome::Committed => Ok(()),
                    _ => Err(BrowserError::Stale),
                }
            },
        )
        .wait()
        .await?;
        let stored = store::get(&pool, &memory_id).await.unwrap();
        assert_eq!(stored.details.screenshots.len(), 2);
        pool.close().await;
        Ok(memory_id)
    }
}

struct CloseBridge {
    request: Mutex<Option<oneshot::Sender<Closed>>>,
}

#[async_trait::async_trait]
impl NativeCleanup for CloseBridge {
    async fn close(&self) -> Result<(), BrowserError> {
        let request = self
            .request
            .lock()
            .unwrap()
            .take()
            .ok_or(BrowserError::CleanupFailed)?;
        let (send, result) = oneshot::channel();
        request
            .send(send)
            .map_err(|_| BrowserError::CleanupFailed)?;
        result.await.map_err(|_| BrowserError::CleanupFailed)?
    }

    async fn relock(&self) -> Result<(), BrowserError> {
        Err(BrowserError::CleanupFailed)
    }
}
