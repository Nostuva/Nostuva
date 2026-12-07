use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::{watch, Notify};

use super::capture::{CaptureAdapter, CaptureCancellation};
use super::{process, queue};

mod producer;

#[cfg(test)]
mod producer_tests;

pub use producer::{ManualReservation, ProducerError};

#[derive(Clone, Copy, Default)]
struct Context {
    online: bool,
    foreground: bool,
}

pub struct LinkCaptureRunner {
    context: watch::Sender<Context>,
    privacy_invalidations: watch::Sender<u64>,
    wake: Arc<Notify>,
    producer: producer::ProducerOwner,
    adapter: Mutex<Option<Arc<dyn CaptureAdapter>>>,
    active: Mutex<Option<CaptureCancellation>>,
    started: AtomicBool,
    switch_allowed: AtomicBool,
    native_available: AtomicBool,
}

impl LinkCaptureRunner {
    pub fn new() -> Self {
        let wake = Arc::new(Notify::new());
        Self {
            context: watch::Sender::new(Context::default()),
            privacy_invalidations: watch::Sender::new(0),
            wake: wake.clone(),
            producer: producer::ProducerOwner::new(wake),
            adapter: Mutex::new(None),
            active: Mutex::new(None),
            started: AtomicBool::new(false),
            switch_allowed: AtomicBool::new(true),
            native_available: AtomicBool::new(true),
        }
    }

    pub fn register_adapter(&self, adapter: Arc<dyn CaptureAdapter>) {
        self.cancel();
        *self
            .adapter
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = Some(adapter);
        self.wake();
    }

    pub fn wake(&self) {
        self.wake.notify_one();
    }

    pub fn native_available(&self) -> bool {
        self.native_available.load(Ordering::SeqCst)
    }

    pub fn set_native_available(&self, available: bool) {
        self.native_available.store(available, Ordering::SeqCst);
        if !available {
            self.cancel();
        }
        self.wake();
    }

    pub fn allows_work(&self, enabled: bool) -> bool {
        self.native_work_enabled(enabled) && self.producer.automatic_available()
    }

    fn native_work_enabled(&self, enabled: bool) -> bool {
        enabled
            && self.switch_allowed.load(Ordering::SeqCst)
            && self.native_available()
            && !self.producer.requires_restart()
    }

    pub fn producer_requires_restart(&self) -> bool {
        self.producer.requires_restart()
    }

    pub async fn reserve_manual(
        &self,
        cancellation: &CaptureCancellation,
    ) -> Result<ManualReservation, ProducerError> {
        let admission = self.producer.reserve()?;
        self.cancel();
        self.wake();
        admission.acquire(cancellation).await
    }

    pub fn quarantine_producer(&self) {
        self.producer.quarantine();
        self.cancel();
        self.wake();
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.switch_allowed.store(enabled, Ordering::SeqCst);
        if !enabled {
            self.privacy_invalidations.send_modify(|generation| {
                *generation = generation.saturating_add(1);
            });
            self.cancel();
        }
        self.wake();
    }

    pub fn subscribe_privacy_invalidations(&self) -> watch::Receiver<u64> {
        self.privacy_invalidations.subscribe()
    }

    pub fn cancel(&self) {
        if let Some(active) = self
            .active
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .as_ref()
        {
            active.cancel();
        }
    }

    pub fn set_context(&self, online: bool, foreground: bool) {
        if !online || !foreground {
            self.cancel();
        }
        self.context.send_replace(Context { online, foreground });
        self.wake();
    }

    fn adapter(&self) -> Option<Arc<dyn CaptureAdapter>> {
        self.adapter_for_platform(super::capture::platform_supports_capture())
    }

    fn adapter_for_platform(&self, supported: bool) -> Option<Arc<dyn CaptureAdapter>> {
        self.adapter
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
            .filter(|_| supported)
    }

    fn set_active(&self, cancellation: Option<CaptureCancellation>) {
        *self
            .active
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = cancellation;
    }
}

pub fn start(app: AppHandle) {
    let runner = app.state::<LinkCaptureRunner>();
    if runner.started.swap(true, Ordering::SeqCst) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        loop {
            if let Err(error) = run(app.clone()).await {
                log::error!("Link capture worker will retry: {error}");
            }
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
    });
}

async fn run(app: AppHandle) -> Result<(), String> {
    let pool = crate::db::get_pool(&app)?;
    let runner = app.state::<LinkCaptureRunner>();
    let native = app.state::<crate::sync::foreground::AppForeground>();
    let policy = app.state::<Arc<crate::network::policy::NetworkPolicy>>();
    let mut context = runner.context.subscribe();
    let mut foreground = native.subscribe();
    let mut network = policy.subscribe_state();
    let mut permitted_before = false;
    let mut dns = nostuva_page_details::subscribe_dns_availability();
    let mut deferred = std::collections::VecDeque::<queue::Deferral>::new();
    loop {
        let enabled = runner.native_work_enabled(queue::enabled(&pool).await?);
        let permitted = permits(*context.borrow(), *foreground.borrow(), &policy, enabled);
        if permitted && !permitted_before {
            queue::renew_session(&pool).await?;
        }
        permitted_before = permitted;
        if permitted && runner.producer.automatic_available() {
            let adapter = runner.adapter();
            let job = match queue::next(&pool, adapter.is_some()).await? {
                queue::NextWork::Job(job) => Some(job),
                queue::NextWork::Changed(memory_id) => {
                    changed(&app, &memory_id);
                    continue;
                }
                queue::NextWork::Idle => None,
            };
            if let Some(job) = job {
                let Some(mut reservation) = runner.producer.automatic().await else {
                    continue;
                };
                let request = job.request.clone();
                let cancellation = CaptureCancellation::default();
                // Register before admission recheck so reservation either cancels or prevents this job.
                runner.set_active(Some(cancellation.clone()));
                let enabled = runner.allows_work(queue::enabled(&pool).await?);
                if !permits(*context.borrow(), *foreground.borrow(), &policy, enabled) {
                    runner.set_active(None);
                    continue;
                }
                reservation.started();
                let work = process::run(&app, &pool, job, adapter, cancellation.clone());
                tokio::pin!(work);
                let result = loop {
                    tokio::select! {
                        result = &mut work => break result,
                        _ = context.changed() => {},
                        _ = foreground.changed() => {},
                        _ = network.changed() => {},
                        _ = runner.wake.notified() => {},
                    }
                    let enabled = match queue::enabled(&pool).await {
                        Ok(enabled) => enabled,
                        Err(error) => {
                            cancellation.cancel();
                            let _ = work.await;
                            if cancellation.has_cleanup_failed() {
                                runner.quarantine_producer();
                            }
                            reservation.release_after_cleanup();
                            runner.set_active(None);
                            return Err(error);
                        }
                    };
                    let enabled = runner.native_work_enabled(enabled);
                    let permitted =
                        permits(*context.borrow(), *foreground.borrow(), &policy, enabled);
                    if !permitted || !runner.producer.automatic_available() {
                        if !permitted {
                            permitted_before = false;
                        }
                        cancellation.cancel();
                        break work.await;
                    }
                };
                if cancellation.has_cleanup_failed() {
                    runner.quarantine_producer();
                }
                reservation.release_after_cleanup();
                runner.set_active(None);
                if let Ok(process::ProcessOutcome::Deferred(Some(ticket))) = &result {
                    deferred.retain(|item| item.until > chrono::Utc::now().timestamp_millis());
                    if deferred.len() == 1024 {
                        deferred.pop_front();
                    }
                    deferred.push_back(ticket.clone());
                }
                if let Err(error) = result {
                    if !cancellation.is_cancelled() {
                        log::warn!("Link capture job={} failed: {error}", request.job_id);
                        if let Some(current) = queue::reload(&pool, &request.job_id).await? {
                            let stage = if current.fetch {
                                Some(queue::Stage::Fetch)
                            } else if current.capture {
                                Some(queue::Stage::Capture)
                            } else {
                                None
                            };
                            if let Some(stage) = stage {
                                queue::retry(&pool, &request, stage, &error).await?;
                            }
                        }
                    }
                }
                if let super::capture::CaptureTarget::Ordinary { memory_id } = request.target {
                    changed(&app, &memory_id);
                }
                continue;
            }
        }
        let retry = if permitted && runner.producer.automatic_available() {
            queue::next_retry(&pool, runner.adapter().is_some()).await?
        } else {
            None
        };
        let delay = retry
            .map(|at| {
                Duration::from_millis(
                    at.saturating_sub(chrono::Utc::now().timestamp_millis())
                        .max(0) as u64,
                )
            })
            .unwrap_or(Duration::from_secs(5));
        tokio::select! {
            _ = dns.changed() => {
                for ticket in deferred.drain(..) {
                    queue::resume_deferred(&pool, &ticket).await?;
                }
            },
            _ = runner.wake.notified() => {},
            _ = context.changed() => {},
            _ = foreground.changed() => {},
            _ = network.changed() => {},
            _ = tokio::time::sleep(delay) => {},
        }
    }
}

fn permits(
    context: Context,
    foreground: bool,
    policy: &crate::network::policy::NetworkPolicy,
    enabled: bool,
) -> bool {
    context.online
        && context.foreground
        && foreground
        && enabled
        && policy.allowed_now()
        && policy.network() != crate::network::kind::NetworkKind::Offline
}

pub(crate) fn changed(app: &AppHandle, memory_id: &str) {
    let _ = app.emit("links:changed", serde_json::json!({"memoryId":memory_id}));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::network::{kind::NetworkKind, policy::NetworkPolicy};

    struct NoCapture;

    #[async_trait::async_trait]
    impl CaptureAdapter for NoCapture {
        async fn capture(
            &self,
            _: AppHandle,
            _: super::super::capture::CaptureRequest,
            _: super::super::browser::AutomaticCapturePolicy,
            _: CaptureCancellation,
        ) -> Result<super::super::capture::CaptureOutput, String> {
            panic!("unsupported platform must never dispatch capture")
        }
    }

    #[test]
    fn details_only_platform_ignores_future_adapter_registration_without_blocking_fetch() {
        let runner = LinkCaptureRunner::new();
        runner.register_adapter(Arc::new(NoCapture));
        assert!(runner.adapter_for_platform(true).is_some());
        assert!(runner.adapter_for_platform(false).is_none());
        assert!(runner.native_available());
        assert!(runner.allows_work(true));
    }

    #[tokio::test]
    async fn android_recovered_capture_job_cannot_reach_registered_native_adapter() {
        let runner = LinkCaptureRunner::new();
        runner.register_adapter(Arc::new(NoCapture));
        let adapter =
            runner.adapter_for_platform(super::super::capture::capture_supported_on("android"));
        assert!(adapter.is_none());

        let pool = crate::testing::migrated_pool(std::path::Path::new(":memory:")).await;
        let created = super::super::store::create_with_capture_support(
            &pool,
            super::super::model::CreateLinkInput {
                url: "https://example.com/recovered".into(),
                request_id: None,
                space_id: None,
            },
            true,
        )
        .await
        .unwrap();
        sqlx::query("UPDATE link_capture_jobs SET fetch_state = 'ready', capture_state = 'pending' WHERE memory_id = $1")
            .bind(&created.memory_id)
            .execute(&pool)
            .await
            .unwrap();
        let recovered = queue::reload(&pool, &created.job.unwrap().job_id)
            .await
            .unwrap()
            .unwrap();
        assert!(!recovered.fetch);
        assert!(recovered.capture);
        assert!(matches!(
            queue::next(&pool, adapter.is_some()).await.unwrap(),
            queue::NextWork::Idle
        ));
        assert!(runner.allows_work(true));
    }

    #[test]
    fn capture_requires_open_visible_online_context_and_allowed_network() {
        let policy = NetworkPolicy::new(false, true);
        policy.set_network(NetworkKind::Wifi);
        for bits in 0..16 {
            let context = Context {
                online: bits & 1 != 0,
                foreground: bits & 2 != 0,
            };
            assert_eq!(
                permits(context, bits & 4 != 0, &policy, bits & 8 != 0),
                bits == 15
            );
        }
        let context = Context {
            online: true,
            foreground: true,
        };
        policy.set_network(NetworkKind::Offline);
        assert!(!permits(context, true, &policy, true));
        policy.set_only_on_wifi(true);
        policy.set_network(NetworkKind::Cellular);
        assert!(!permits(context, true, &policy, true));
        policy.set_network(NetworkKind::Ethernet);
        assert!(permits(context, true, &policy, true));
    }

    #[test]
    fn offline_background_and_privacy_cancel_active_work_immediately() {
        let runner = LinkCaptureRunner::new();
        for action in 0..3 {
            let cancellation = CaptureCancellation::default();
            runner.set_active(Some(cancellation.clone()));
            match action {
                0 => runner.set_context(false, true),
                1 => runner.set_context(true, false),
                _ => runner.set_enabled(false),
            }
            assert!(cancellation.is_cancelled());
        }
        runner.set_context(true, true);
        runner.set_enabled(true);
        assert!(runner
            .active
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .is_cancelled());
    }

    #[test]
    fn native_focus_gate_survives_frontend_updates_and_recovery_cannot_revive_old_work() {
        let runner = LinkCaptureRunner::new();
        runner.set_context(true, true);
        let interrupted = CaptureCancellation::default();
        runner.set_active(Some(interrupted.clone()));
        runner.set_native_available(false);
        assert!(interrupted.is_cancelled());
        runner.set_context(true, true);
        runner.set_enabled(true);
        assert!(!runner.native_available());
        assert!(!runner.allows_work(true));
        assert!(runner.context.borrow().online);
        assert!(runner.context.borrow().foreground);
        runner.set_active(None);
        runner.set_native_available(true);
        assert!(runner.allows_work(true));
        assert!(interrupted.is_cancelled());
        assert!(!runner.allows_work(false));
        runner.set_enabled(false);
        assert!(!runner.allows_work(true));
    }
}
