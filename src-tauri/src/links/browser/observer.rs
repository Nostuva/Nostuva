use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::watch;

use crate::links::capture::CaptureCancellation;

use super::admission::CaptureAdmission;
use super::availability::{AppAvailabilitySource, AppAvailabilitySubscription};
use super::deadline::SessionDeadline;
use super::{BrowserAction, BrowserError, BrowserObserver, BrowserPageState, BrowserSessionKey};

pub(super) const AVAILABILITY_RESOLUTION: Duration = Duration::from_millis(200);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AvailabilityState {
    Unknown,
    Foreground,
    Background,
    Unresolved,
}

#[derive(Clone, Copy)]
pub(super) struct Availability {
    pub state: AvailabilityState,
    pub unresolved: Option<SessionDeadline>,
    pub background_generation: u64,
    pub unresolved_generation: u64,
    pub epoch: u64,
    pub exhausted: bool,
    pub observed_at: SessionDeadline,
}

impl Default for Availability {
    fn default() -> Self {
        Self {
            state: AvailabilityState::Unknown,
            unresolved: None,
            background_generation: 0,
            unresolved_generation: 0,
            epoch: 0,
            exhausted: false,
            observed_at: SessionDeadline::new(Duration::ZERO),
        }
    }
}

impl Availability {
    pub fn resolution_remaining(&self) -> Option<Duration> {
        self.unresolved.map(|deadline| deadline.remaining())
    }
}

#[derive(Clone)]
pub(super) struct CaptureIntent {
    pub sequence: u64,
    pub admission_generation: u64,
    pub page: BrowserPageState,
}

impl CaptureIntent {
    pub fn matches(&self, current: &BrowserPageState, admission_generation: u64) -> bool {
        self.admission_generation == admission_generation
            && self.page.key == current.key
            && self.page.document_generation == current.document_generation
            && self.page.viewed_url == current.viewed_url
            && !current.loading
    }
}

#[derive(Clone, Copy)]
pub(super) struct EnrollmentIntent {
    pub sequence: u64,
    pub enabled: bool,
}

pub(super) struct SessionObserver {
    key: BrowserSessionKey,
    protected: bool,
    admission: Arc<CaptureAdmission>,
    cancellation: CaptureCancellation,
    page: watch::Sender<Option<BrowserPageState>>,
    page_order: Mutex<()>,
    availability: AppAvailabilitySource,
    view_closed: AtomicBool,
    failure: watch::Sender<Option<BrowserError>>,
    relock: watch::Sender<bool>,
    captures: watch::Sender<Option<CaptureIntent>>,
    enrollments: watch::Sender<Option<EnrollmentIntent>>,
}

impl SessionObserver {
    pub fn new(key: BrowserSessionKey, protected: bool) -> Arc<Self> {
        Arc::new(Self {
            key,
            protected,
            admission: Arc::new(CaptureAdmission::default()),
            cancellation: CaptureCancellation::default(),
            page: watch::Sender::new(None),
            page_order: Mutex::new(()),
            availability: AppAvailabilitySource::new(),
            view_closed: AtomicBool::new(false),
            failure: watch::Sender::new(None),
            relock: watch::Sender::new(false),
            captures: watch::Sender::new(None),
            enrollments: watch::Sender::new(None),
        })
    }

    pub fn admission(&self) -> &Arc<CaptureAdmission> {
        &self.admission
    }
    pub fn cancellation(&self) -> CaptureCancellation {
        self.cancellation.clone()
    }
    pub fn pages(&self) -> watch::Receiver<Option<BrowserPageState>> {
        self.page.subscribe()
    }
    pub fn availability(&self) -> watch::Receiver<Availability> {
        self.availability.receiver()
    }
    pub fn availability_subscription(&self) -> AppAvailabilitySubscription {
        self.availability.subscribe()
    }
    pub fn view_closed(&self) {
        self.view_closed.store(true, Ordering::SeqCst);
    }
    pub fn failures(&self) -> watch::Receiver<Option<BrowserError>> {
        self.failure.subscribe()
    }

    pub fn captures(&self) -> watch::Receiver<Option<CaptureIntent>> {
        self.captures.subscribe()
    }
    pub fn enrollments(&self) -> watch::Receiver<Option<EnrollmentIntent>> {
        self.enrollments.subscribe()
    }

    pub fn relock_requests(&self) -> watch::Receiver<bool> {
        self.relock.subscribe()
    }

    pub fn is_protected(&self) -> bool {
        self.protected
    }

    pub fn request_relock(&self) {
        if self.protected {
            self.relock.send_replace(true);
            self.fail(BrowserError::Cancelled);
        }
    }

    pub fn clear_after_finalization(&self) {
        self.admission.invalidate();
        self.cancellation.cancel();
        self.page.send_replace(None);
        self.captures.send_replace(None);
        self.enrollments.send_replace(None);
    }

    pub fn fail(&self, error: BrowserError) {
        if self.protected && error == BrowserError::CleanupFailed {
            self.relock.send_replace(true);
        }
        self.admission.invalidate();
        self.failure.send_modify(|failure| {
            if failure.is_none() || error == BrowserError::CleanupFailed {
                *failure = Some(error);
            }
        });
        self.cancellation.cancel();
    }

    pub fn resolve_timeout(&self, deadline: SessionDeadline) -> bool {
        let expired = self.availability.expire_unresolved(deadline);
        if expired {
            self.admission.invalidate();
            if self.protected {
                self.request_relock();
            }
        }
        expired
    }

    fn record_availability(&self, state: AvailabilityState) {
        if self.view_closed.load(Ordering::SeqCst) {
            return;
        }
        match state {
            AvailabilityState::Unresolved => {
                self.admission.close_soft();
                self.availability.availability_unresolved();
            }
            AvailabilityState::Foreground => self.availability.foreground_observed(),
            AvailabilityState::Background | AvailabilityState::Unknown => {
                self.admission.invalidate();
                self.availability.background_observed();
                self.request_relock();
            }
        }
    }

    fn record_page(&self, page: BrowserPageState) -> bool {
        if page.viewed_url.len() > 8192 {
            self.fail(BrowserError::NativeFailure);
            return false;
        }
        let capturable = crate::links::validation::page_url(&page.viewed_url).is_ok();
        let _order = self
            .page_order
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let previous = self.page.borrow().clone();
        if previous
            .as_ref()
            .is_some_and(|old| old.document_generation > page.document_generation)
        {
            return false;
        }
        let invalidates = !capturable
            || page.loading
            || previous.as_ref().is_none_or(|old| {
                old.document_generation != page.document_generation
                    || old.viewed_url != page.viewed_url
            });
        if invalidates {
            self.admission.invalidate();
        }
        self.page.send_replace(Some(page));
        true
    }

    fn record_capture(&self, page: BrowserPageState) {
        if page.viewed_url.len() > 8192 {
            self.fail(BrowserError::NativeFailure);
            return;
        }
        if !self.record_page(page.clone())
            || page.loading
            || crate::links::validation::page_url(&page.viewed_url).is_err()
            || self.availability.receiver().borrow().state != AvailabilityState::Foreground
        {
            return;
        }
        let mut exhausted = false;
        self.captures.send_modify(|intent| {
            if let Some(sequence) = intent.as_ref().map_or(0, |old| old.sequence).checked_add(1) {
                *intent = Some(CaptureIntent {
                    sequence,
                    admission_generation: self.admission.generation(),
                    page,
                });
            } else {
                exhausted = true;
            }
        });
        if exhausted {
            self.fail(BrowserError::CleanupFailed);
        }
    }

    fn record_enrollment(&self, enabled: bool) {
        if self.protected {
            self.fail(BrowserError::Unsupported);
            return;
        }
        let mut exhausted = false;
        self.enrollments.send_modify(|intent| {
            if let Some(sequence) = intent.as_ref().map_or(0, |old| old.sequence).checked_add(1) {
                *intent = Some(EnrollmentIntent { sequence, enabled });
            } else {
                exhausted = true;
            }
        });
        if exhausted {
            self.fail(BrowserError::CleanupFailed);
        }
    }
}

impl BrowserObserver for SessionObserver {
    fn observe(&self, action: BrowserAction) {
        let key = match &action {
            BrowserAction::PageChanged(page) | BrowserAction::CaptureRequested(page) => &page.key,
            BrowserAction::CloseRequested(key) => key,
            BrowserAction::AvailabilityUnresolved { key }
            | BrowserAction::AvailabilityChanged { key, .. }
            | BrowserAction::Failed { key, .. }
            | BrowserAction::EnrollmentRequested { key, .. } => key,
        };
        if *key != self.key {
            return;
        }
        if self.cancellation.is_cancelled() {
            if matches!(
                action,
                BrowserAction::Failed {
                    error: BrowserError::CleanupFailed,
                    ..
                }
            ) {
                self.fail(BrowserError::CleanupFailed);
            }
            return;
        }
        match action {
            BrowserAction::PageChanged(page) => {
                self.record_page(page);
            }
            BrowserAction::CaptureRequested(page) => self.record_capture(page),
            BrowserAction::AvailabilityUnresolved { .. } => {
                self.record_availability(AvailabilityState::Unresolved)
            }
            BrowserAction::AvailabilityChanged { foreground, .. } => {
                self.record_availability(if foreground {
                    AvailabilityState::Foreground
                } else {
                    AvailabilityState::Background
                })
            }
            BrowserAction::CloseRequested(_) => self.fail(BrowserError::Cancelled),
            BrowserAction::Failed { error, .. } => self.fail(error),
            BrowserAction::EnrollmentRequested { enabled, .. } => self.record_enrollment(enabled),
        }
    }
}

#[cfg(test)]
#[path = "observer_tests.rs"]
mod tests;
