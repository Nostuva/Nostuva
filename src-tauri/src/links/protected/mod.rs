mod analysis;
mod images;
mod pending;

use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Manager};
use tokio::sync::watch;

use super::capture::{CaptureCancellation, CaptureRequest, CaptureTarget};
use super::model::{LinkDetails, LinkDisabledReason};
use super::worker::{LinkCaptureRunner, ProducerError};
use crate::link_details::PageError;
use crate::vault_session::{Session, SessionEpoch, SessionError, SESSIONS};
use crate::vault_write::{
    apply_link_capture_guarded, link_analysis_fingerprint, LinkCaptureContent,
    LinkCaptureReplacement, WriteContext,
};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProtectedLinkCapabilities {
    page_details: bool,
    screenshots: bool,
}

pub fn capabilities() -> ProtectedLinkCapabilities {
    ProtectedLinkCapabilities {
        page_details: cfg!(any(
            target_os = "android",
            target_os = "macos",
            target_os = "linux",
            target_os = "windows"
        )),
        screenshots: false,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureResult {
    stored: bool,
    projected: bool,
    disabled_reason: Option<LinkDisabledReason>,
}

impl CaptureResult {
    fn disabled(reason: LinkDisabledReason) -> Self {
        Self {
            stored: false,
            projected: false,
            disabled_reason: Some(reason),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureKind {
    Busy,
    RestartRequired,
    Locked,
    Changed,
    Offline,
    InvalidAddress,
    FetchFailed,
    Cancelled,
    Unavailable,
}

#[derive(Serialize)]
pub struct CaptureFailure {
    kind: FailureKind,
}

fn failure(kind: FailureKind, stage: &'static str) -> CaptureFailure {
    log::warn!("Protected link details stopped: stage={stage} kind={kind:?}");
    CaptureFailure { kind }
}

fn page_failure(error: PageError, stage: &'static str) -> CaptureFailure {
    let kind = match error {
        PageError::Busy => FailureKind::Busy,
        PageError::Cancelled => FailureKind::Cancelled,
        PageError::CleanupUnconfirmed => FailureKind::RestartRequired,
        PageError::Failed(_) => FailureKind::FetchFailed,
    };
    failure(kind, stage)
}

fn check(cancellation: &CaptureCancellation, stage: &'static str) -> Result<(), CaptureFailure> {
    cancellation
        .check()
        .map_err(|_| failure(FailureKind::Cancelled, stage))
}

struct Gates {
    privacy: watch::Receiver<u64>,
    privacy_generation: u64,
    foreground: watch::Receiver<bool>,
    policy: Arc<crate::network::policy::NetworkPolicy>,
}

impl Gates {
    fn new(app: &AppHandle) -> Self {
        let privacy = app
            .state::<LinkCaptureRunner>()
            .subscribe_privacy_invalidations();
        let privacy_generation = *privacy.borrow();
        Self {
            privacy,
            privacy_generation,
            foreground: app
                .state::<crate::sync::foreground::AppForeground>()
                .subscribe(),
            policy: app
                .state::<Arc<crate::network::policy::NetworkPolicy>>()
                .inner()
                .clone(),
        }
    }

    fn privacy_unchanged(&self) -> bool {
        !self.privacy.has_changed().unwrap_or(true)
            && *self.privacy.borrow() == self.privacy_generation
    }

    fn unchanged(&self) -> bool {
        self.privacy_unchanged()
            && *self.foreground.borrow()
            && self.policy.allowed_now()
            && self.policy.network() != crate::network::kind::NetworkKind::Offline
    }
}

struct CancelOnDrop(CaptureCancellation);

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.cancel();
    }
}

pub async fn capture(
    app: AppHandle,
    space_id: String,
    memory_id: String,
    epoch: u64,
) -> Result<CaptureResult, CaptureFailure> {
    if !capabilities().page_details {
        return Ok(CaptureResult::disabled(
            LinkDisabledReason::UnsupportedPlatform,
        ));
    }
    let session = SESSIONS
        .get(&space_id, Some(SessionEpoch(epoch)))
        .map_err(|_| failure(FailureKind::Locked, "admission"))?;
    let closed = session.closed();
    let epoch = session.epoch;
    drop(session);
    let pending = pending::reserve(&space_id, &memory_id, epoch.0)
        .map_err(|_| failure(FailureKind::Busy, "admission"))?;
    let cancellation = CaptureCancellation::default();
    let _cancel = CancelOnDrop(cancellation.clone());
    let worker = tokio::spawn(async move {
        let _pending = pending;
        let gates = Gates::new(&app);
        let pool = crate::db::get_pool(&app)
            .map_err(|_| failure(FailureKind::Unavailable, "admission"))?;
        if !super::settings::enabled(&pool)
            .await
            .map_err(|_| failure(FailureKind::Unavailable, "privacy"))?
        {
            return Ok(CaptureResult::disabled(LinkDisabledReason::Privacy));
        }
        if !gates.privacy_unchanged() {
            return Err(failure(FailureKind::Cancelled, "privacy"));
        }
        if !gates.unchanged() {
            return Err(failure(FailureKind::Offline, "availability"));
        }
        let runner = app.state::<LinkCaptureRunner>();
        let reservation = runner
            .reserve_manual(&cancellation)
            .await
            .map_err(|error| {
                failure(
                    match error {
                        ProducerError::Busy => FailureKind::Busy,
                        ProducerError::RequiresRestart => FailureKind::RestartRequired,
                        ProducerError::Cancelled => FailureKind::Cancelled,
                    },
                    "reservation",
                )
            })?;
        let outcome = finish_or_cancel(
            closed,
            &cancellation,
            gated(&app, &space_id, epoch, &memory_id, &cancellation, &gates),
        )
        .await;
        drop(gates);
        if !outcome
            .as_ref()
            .err()
            .is_some_and(|error| error.kind == FailureKind::RestartRequired)
        {
            reservation.release_after_cleanup();
        }
        outcome
    });
    worker
        .await
        .map_err(|_| failure(FailureKind::Unavailable, "worker"))?
}

async fn finish_or_cancel<T, E>(
    stopped: impl std::future::Future<Output = ()>,
    cancellation: &CaptureCancellation,
    work: impl std::future::Future<Output = Result<T, E>>,
) -> Result<T, E> {
    tokio::pin!(work);
    tokio::select! {
        biased;
        _ = stopped => { cancellation.cancel(); work.await },
        result = &mut work => result,
    }
}

async fn gated(
    app: &AppHandle,
    space_id: &str,
    epoch: SessionEpoch,
    memory_id: &str,
    cancellation: &CaptureCancellation,
    gates: &Gates,
) -> Result<CaptureResult, CaptureFailure> {
    let mut privacy = gates.privacy.clone();
    let mut foreground = gates.foreground.clone();
    let mut network = gates.policy.subscribe_state();
    if !gates.unchanged() {
        cancellation.cancel();
    }
    let work = run(app, space_id, epoch, memory_id, cancellation, gates);
    tokio::pin!(work);
    loop {
        tokio::select! {
            biased;
            _ = cancellation.cancelled() => return work.await,
            _ = privacy.changed() => { cancellation.cancel(); return work.await; },
            _ = foreground.changed() => {},
            _ = network.changed() => {},
            result = &mut work => return result,
        }
        if !gates.unchanged() {
            cancellation.cancel();
            return work.await;
        }
    }
}

// Holds no `Arc<Session>` across network or analysis, so a relock frees the key and projection.
async fn run(
    app: &AppHandle,
    space_id: &str,
    epoch: SessionEpoch,
    memory_id: &str,
    cancellation: &CaptureCancellation,
    gates: &Gates,
) -> Result<CaptureResult, CaptureFailure> {
    let (request, expected) = {
        let session = open_session(space_id, epoch, "start")?;
        request(&session, memory_id)?
    };
    check(cancellation, "fetch")?;
    let fetch = crate::link_details::PageFetchSession::public_only(&request.url, cancellation)
        .map_err(|error| page_failure(error, "admission"))?;
    let prepared = fetch_page(&fetch, cancellation).await;
    let mut prepared = match finish_network(
        prepared,
        cancellation,
        fetch.finish(),
        Duration::from_secs(10),
    )
    .await?
    {
        PreparedPage::Html(prepared) => prepared,
        PreparedPage::Plain(reason) => return Ok(CaptureResult::disabled(reason)),
    };
    let (analysis_baseline, text) = {
        let session = open_session(space_id, epoch, "analysis")?;
        let input = session
            .projection
            .get(memory_id)
            .ok_or_else(|| failure(FailureKind::Changed, "analysis"))?;
        (
            Some(link_analysis_fingerprint(&input.aggregate)),
            analysis::text_sources(&input.aggregate, &prepared),
        )
    };
    let (signals, automatic_tags) =
        match analysis::run(app, memory_id, text, &prepared, cancellation).await {
            Ok(analysis) => analysis,
            Err(_) => {
                check(cancellation, "analysis")?;
                log::warn!(
                    "Protected link details: optional analysis failed; retaining previous analysis"
                );
                (Vec::new(), Vec::new())
            }
        };
    check(cancellation, "seal")?;
    let pool = crate::db::get_pool(app).map_err(|_| failure(FailureKind::Unavailable, "seal"))?;
    let dirs = crate::commands::spaces::protect::command::dirs_for(app)
        .map_err(|_| failure(FailureKind::Unavailable, "seal"))?;
    let device = crate::commands::spaces::protect::command::local_device_id(&pool)
        .await
        .map_err(|_| failure(FailureKind::Unavailable, "seal"))?;
    let context = WriteContext {
        pool: &pool,
        dirs: &dirs,
        device: &device,
    };
    let replacement = LinkCaptureReplacement {
        content: LinkCaptureContent::Details,
        details: prepared.details,
        files: std::mem::take(&mut prepared.files),
        signals,
        automatic_tags,
        analysis_baseline,
    };
    let projection = apply_link_capture_guarded(
        &context,
        &SESSIONS,
        &request,
        &expected,
        replacement,
        cancellation,
        || {
            if gates.unchanged() {
                Ok(())
            } else {
                Err(SessionError::Stale)
            }
        },
    )
    .await
    .map_err(|_| {
        failure(
            if cancellation.is_cancelled() {
                FailureKind::Cancelled
            } else {
                FailureKind::Changed
            },
            "commit",
        )
    })?;
    Ok(CaptureResult {
        stored: true,
        projected: projection.is_some(),
        disabled_reason: None,
    })
}

fn open_session(
    space_id: &str,
    epoch: SessionEpoch,
    stage: &'static str,
) -> Result<Arc<Session>, CaptureFailure> {
    SESSIONS
        .get(space_id, Some(epoch))
        .map_err(|_| failure(FailureKind::Locked, stage))
}

async fn finish_network<T>(
    prepared: Result<T, CaptureFailure>,
    cancellation: &CaptureCancellation,
    cleanup: impl std::future::Future<Output = Result<(), PageError>>,
    timeout: Duration,
) -> Result<T, CaptureFailure> {
    let prior_failure = prepared.as_ref().err().map(|error| error.kind);
    let mut prepared = Some(prepared);
    let cleanup = tokio::time::timeout(timeout, cleanup);
    tokio::pin!(cleanup);
    let cleaned = tokio::select! {
        biased;
        _ = cancellation.cancelled() => { prepared.take(); cleanup.await },
        result = &mut cleanup => result,
    };
    let cleanup_result = cleaned
        .map_err(|_| failure(FailureKind::RestartRequired, "network_cleanup_timeout"))
        .and_then(|result| result.map_err(|error| page_failure(error, "network_cleanup")));
    if prior_failure == Some(FailureKind::RestartRequired) {
        return Err(failure(FailureKind::RestartRequired, "network_cleanup"));
    }
    if let Err(error) = cleanup_result {
        if prior_failure == Some(FailureKind::Busy) && error.kind != FailureKind::RestartRequired {
            return Err(failure(FailureKind::Busy, "network_cleanup"));
        }
        return Err(error);
    }
    prepared.ok_or_else(|| failure(FailureKind::Cancelled, "network_cleanup"))?
}

enum PreparedPage {
    Html(images::PreparedCapture),
    Plain(LinkDisabledReason),
}

async fn fetch_page(
    fetch: &crate::link_details::PageFetchSession,
    cancellation: &CaptureCancellation,
) -> Result<PreparedPage, CaptureFailure> {
    let page = tokio::select! {
        biased;
        _ = cancellation.cancelled() => return Err(failure(FailureKind::Cancelled, "fetch")),
        result = fetch.fetch() => result.map_err(|error| page_failure(error, "fetch"))?,
    };
    let page = match page {
        crate::link_details::FetchOutcome::Html(page) => page,
        crate::link_details::FetchOutcome::PlainLink(reason) => {
            return Ok(PreparedPage::Plain(match reason {
                nostuva_page_details::PlainLinkReason::PrivateAddress => {
                    LinkDisabledReason::PrivateAddress
                }
                // Protected links stay plain: downloads would need a sealed-media path.
                nostuva_page_details::PlainLinkReason::NonHtml
                | nostuva_page_details::PlainLinkReason::Media => LinkDisabledReason::NonHtml,
            }));
        }
    };
    images::prepare_details(page, fetch, cancellation)
        .await
        .map(PreparedPage::Html)
}

fn request(
    session: &Session,
    memory_id: &str,
) -> Result<(CaptureRequest, LinkDetails), CaptureFailure> {
    session
        .ensure_open()
        .map_err(|_| failure(FailureKind::Locked, "source"))?;
    let projected = session
        .projection
        .get(memory_id)
        .ok_or_else(|| failure(FailureKind::Changed, "source"))?;
    let memory = &projected.aggregate.memory;
    if memory.kind != "link" || memory.deleted_at.is_some() || projected.conflicted {
        return Err(failure(FailureKind::Changed, "source"));
    }
    let url = memory
        .source_url
        .as_deref()
        .ok_or_else(|| failure(FailureKind::InvalidAddress, "source"))?;
    super::validation::page_url(url).map_err(|_| failure(FailureKind::InvalidAddress, "source"))?;
    let expected = memory
        .payload_json
        .as_deref()
        .map(serde_json::from_str)
        .transpose()
        .map_err(|_| failure(FailureKind::Changed, "source"))?
        .unwrap_or_default();
    Ok((
        CaptureRequest {
            job_id: uuid::Uuid::new_v4().to_string(),
            target: CaptureTarget::Protected {
                space_id: session.space_id().to_string(),
                memory_id: memory_id.to_string(),
                session_epoch: session.epoch.0,
            },
            url: url.to_string(),
            fetch_generation: uuid::Uuid::new_v4().to_string(),
            capture_generation: uuid::Uuid::new_v4().to_string(),
        },
        expected,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn relock_cancels_and_awaits_work_instead_of_dropping_it() {
        let cancellation = CaptureCancellation::default();
        let (started, received) = tokio::sync::oneshot::channel();
        let (cleanup, cleaned) = tokio::sync::oneshot::channel();
        let work = async {
            started.send(()).unwrap();
            cancellation.cancelled().await;
            tokio::task::yield_now().await;
            cleanup.send(()).unwrap();
            Ok::<_, String>(42)
        };
        let stopped = async { received.await.unwrap() };
        assert_eq!(
            finish_or_cancel(stopped, &cancellation, work)
                .await
                .unwrap(),
            42
        );
        cleaned.await.unwrap();
        assert!(cancellation.is_cancelled());
    }

    #[test]
    fn page_details_are_offered_on_android_and_desktop_but_screenshots_never_are() {
        let offered = serde_json::to_value(capabilities()).unwrap();
        assert_eq!(offered["screenshots"], false);
        assert_eq!(
            offered["pageDetails"],
            cfg!(any(
                target_os = "android",
                target_os = "macos",
                target_os = "linux",
                target_os = "windows"
            ))
        );
        #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
        assert_eq!(offered["pageDetails"], true);
    }

    fn desktop_gates(
        foreground: &crate::sync::foreground::AppForeground,
        policy: Arc<crate::network::policy::NetworkPolicy>,
    ) -> (Gates, watch::Sender<u64>) {
        let (sender, privacy) = watch::channel(0u64);
        let gates = Gates {
            privacy,
            privacy_generation: 0,
            foreground: foreground.subscribe(),
            policy,
        };
        (gates, sender)
    }

    #[test]
    fn an_open_desktop_window_without_network_detection_is_never_refused_as_offline() {
        use crate::network::policy::NetworkPolicy;
        // macOS and Windows have no network detection; Wi-Fi-only must not block them.
        let foreground = crate::sync::foreground::AppForeground::new();
        let (gates, _privacy) =
            desktop_gates(&foreground, Arc::new(NetworkPolicy::new(true, false)));
        assert!(gates.unchanged());
        foreground.set(false);
        assert!(!gates.unchanged());
        foreground.set(true);
        assert!(gates.unchanged());
    }

    #[test]
    fn linux_network_detection_refuses_only_offline_or_disallowed_networks() {
        use crate::network::{kind::NetworkKind, policy::NetworkPolicy};
        let foreground = crate::sync::foreground::AppForeground::new();
        let policy = Arc::new(NetworkPolicy::new(false, true));
        let (gates, _privacy) = desktop_gates(&foreground, policy.clone());
        assert!(gates.unchanged(), "no NetworkManager reading yet");
        policy.set_network(NetworkKind::Ethernet);
        assert!(gates.unchanged());
        policy.set_network(NetworkKind::Offline);
        assert!(!gates.unchanged());
        policy.set_network(NetworkKind::Cellular);
        assert!(gates.unchanged());
        policy.set_only_on_wifi(true);
        assert!(!gates.unchanged());
    }

    #[test]
    fn a_privacy_off_on_cycle_cannot_revalidate_the_original_capture_gates() {
        use crate::network::{kind::NetworkKind, policy::NetworkPolicy};
        let (privacy, receiver) = watch::channel(0u64);
        let (_, foreground) = watch::channel(true);
        let policy = Arc::new(NetworkPolicy::new(false, true));
        policy.set_network(NetworkKind::Wifi);
        let gates = Gates {
            privacy: receiver,
            privacy_generation: 0,
            foreground,
            policy,
        };
        assert!(gates.unchanged());
        privacy.send_replace(1);
        assert!(!gates.unchanged());
        assert_eq!(*gates.privacy.borrow(), 1);
        assert!(!gates.unchanged());
    }
    #[tokio::test]
    async fn protected_page_details_refuse_private_addresses_without_connecting() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        for url in [
            format!("http://127.0.0.1:{port}/probe"),
            format!("http://0.0.0.0:{port}/probe"),
            format!("http://localhost:{port}/probe"),
            format!("http://[::1]:{port}/probe"),
            "http://192.168.1.1/".to_string(),
            "https://10.0.0.1/".to_string(),
        ] {
            let cancellation = CaptureCancellation::default();
            let fetch =
                crate::link_details::PageFetchSession::public_only(&url, &cancellation).unwrap();
            assert_eq!(
                fetch.scope(),
                nostuva_page_details::NetworkScope::PublicOnly
            );
            let outcome = fetch_page(&fetch, &cancellation).await;
            assert!(
                matches!(
                    outcome,
                    Ok(PreparedPage::Plain(LinkDisabledReason::PrivateAddress))
                ),
                "{url}"
            );
            fetch.finish().await.unwrap();
        }
        assert!(
            tokio::time::timeout(Duration::from_millis(50), listener.accept())
                .await
                .is_err(),
            "a protected fetch reached the local listener"
        );
    }

    struct DroppedPage(Arc<std::sync::atomic::AtomicBool>);

    impl Drop for DroppedPage {
        fn drop(&mut self) {
            self.0.store(true, std::sync::atomic::Ordering::SeqCst);
        }
    }

    #[tokio::test]
    async fn cancellation_drops_the_prepared_page_before_awaiting_network_cleanup() {
        let dropped = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let cancellation = CaptureCancellation::default();
        cancellation.cancel();
        let cleanup = async {
            assert!(dropped.load(std::sync::atomic::Ordering::SeqCst));
            Ok::<_, PageError>(())
        };
        let result = finish_network(
            Ok(DroppedPage(dropped.clone())),
            &cancellation,
            cleanup,
            Duration::from_secs(1),
        )
        .await;
        assert!(matches!(
            result,
            Err(CaptureFailure {
                kind: FailureKind::Cancelled
            })
        ));
    }

    #[tokio::test]
    async fn unconfirmed_cleanup_is_bounded_and_does_not_reopen_the_producer() {
        let runner = LinkCaptureRunner::new();
        let cancellation = CaptureCancellation::default();
        let reservation = runner.reserve_manual(&cancellation).await.unwrap();
        let dropped = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let result = finish_network(
            Ok(DroppedPage(dropped.clone())),
            &cancellation,
            std::future::pending::<Result<(), PageError>>(),
            Duration::from_millis(1),
        )
        .await;
        assert!(matches!(
            result,
            Err(CaptureFailure {
                kind: FailureKind::RestartRequired
            })
        ));
        assert!(dropped.load(std::sync::atomic::Ordering::SeqCst));
        drop(reservation);
        assert!(runner.producer_requires_restart());
        assert!(matches!(
            runner.reserve_manual(&CaptureCancellation::default()).await,
            Err(ProducerError::RequiresRestart)
        ));
    }

    #[tokio::test]
    async fn confirmed_cleanup_of_fetch_errors_allows_the_next_capture() {
        for error in [
            PageError::Busy,
            PageError::Cancelled,
            PageError::Failed("https://private.example.invalid/error-sentinel".into()),
        ] {
            let runner = LinkCaptureRunner::new();
            let cancellation = CaptureCancellation::default();
            let reservation = runner.reserve_manual(&cancellation).await.unwrap();
            let cleaned = std::sync::atomic::AtomicBool::new(false);
            let result = finish_network::<()>(
                Err(page_failure(error, "fetch")),
                &cancellation,
                async {
                    cleaned.store(true, std::sync::atomic::Ordering::SeqCst);
                    Ok(())
                },
                Duration::from_secs(1),
            )
            .await;
            let Err(error) = result else {
                panic!("An aborted fetch must not return a page to commit");
            };
            assert_ne!(error.kind, FailureKind::RestartRequired);
            assert!(!serde_json::to_string(&error)
                .unwrap()
                .contains("error-sentinel"));
            assert!(cleaned.load(std::sync::atomic::Ordering::SeqCst));
            reservation.release_after_cleanup();
            assert!(!runner.producer_requires_restart());
            runner
                .reserve_manual(&CaptureCancellation::default())
                .await
                .unwrap()
                .release_after_cleanup();
        }
    }

    #[tokio::test]
    async fn explicitly_unconfirmed_cleanup_quarantines_without_returning_page_data() {
        let runner = LinkCaptureRunner::new();
        let cancellation = CaptureCancellation::default();
        let reservation = runner.reserve_manual(&cancellation).await.unwrap();
        let dropped = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let result = finish_network(
            Ok(DroppedPage(dropped.clone())),
            &cancellation,
            async { Err(PageError::CleanupUnconfirmed) },
            Duration::from_secs(1),
        )
        .await;
        assert!(matches!(
            result,
            Err(CaptureFailure {
                kind: FailureKind::RestartRequired
            })
        ));
        assert!(dropped.load(std::sync::atomic::Ordering::SeqCst));
        drop(reservation);
        assert!(runner.producer_requires_restart());
    }

    #[tokio::test]
    async fn a_later_confirmed_drain_cannot_clear_an_unconfirmed_capture() {
        let result = finish_network::<()>(
            Err(page_failure(PageError::CleanupUnconfirmed, "fetch")),
            &CaptureCancellation::default(),
            async { Ok(()) },
            Duration::from_secs(1),
        )
        .await;
        assert!(matches!(
            result,
            Err(CaptureFailure {
                kind: FailureKind::RestartRequired
            })
        ));
    }
}
