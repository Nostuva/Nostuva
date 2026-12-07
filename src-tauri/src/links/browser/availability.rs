use std::sync::{Arc, Mutex, Weak};

use super::admission::CaptureAdmission;

use tokio::sync::{broadcast, watch};

use super::deadline::SessionDeadline;
use super::observer::{AvailabilityState, AVAILABILITY_RESOLUTION};
use super::BrowserError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AppAvailabilityEpoch(u64);

type Snapshot = super::observer::Availability;

impl Snapshot {
    fn advance(&mut self, background: bool) {
        let epoch = self.epoch.checked_add(1);
        let generation = self
            .background_generation
            .checked_add(u64::from(background));
        if self.exhausted || epoch.is_none() || generation.is_none() {
            self.exhausted = true;
            self.state = AvailabilityState::Background;
            self.unresolved = None;
            return;
        }
        self.epoch = epoch.unwrap();
        self.background_generation = generation.unwrap();
    }

    fn observe(&mut self, foreground: bool) {
        let expired = self.unresolved.is_some_and(|deadline| deadline.expired());
        self.advance(!foreground || expired);
        if !self.exhausted {
            self.state = if foreground {
                AvailabilityState::Foreground
            } else {
                AvailabilityState::Background
            };
            self.unresolved = None;
        }
    }
}

#[derive(Clone)]
pub struct AppAvailabilitySource {
    pub(super) current: Arc<watch::Sender<Snapshot>>,
    transitions: Arc<broadcast::Sender<Snapshot>>,
    admissions: Arc<Mutex<Vec<Weak<CaptureAdmission>>>>,
}

impl AppAvailabilitySource {
    pub fn new() -> Self {
        Self {
            current: Arc::new(watch::Sender::new(Snapshot::default())),
            transitions: Arc::new(broadcast::channel(32).0),
            admissions: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn publish(&self, snapshot: &mut Snapshot) {
        snapshot.observed_at = SessionDeadline::new(std::time::Duration::ZERO);
        let _ = self.transitions.send(*snapshot);
    }

    fn close_admissions(&self, hard: bool) {
        let mut admissions = self
            .admissions
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        admissions.retain(|entry| {
            let Some(admission) = entry.upgrade() else {
                return false;
            };
            if hard {
                admission.invalidate();
            } else {
                admission.close_soft();
            }
            true
        });
    }

    pub fn foreground_observed(&self) {
        self.current.send_modify(|snapshot| {
            let before = snapshot.background_generation;
            snapshot.observe(true);
            if snapshot.exhausted || snapshot.background_generation != before {
                self.close_admissions(true);
            }
            self.publish(snapshot);
        });
    }

    pub fn background_observed(&self) {
        self.current.send_modify(|snapshot| {
            snapshot.observe(false);
            self.close_admissions(true);
            self.publish(snapshot);
        });
    }

    pub fn availability_unresolved(&self) -> AppAvailabilityEpoch {
        let mut epoch = AppAvailabilityEpoch(0);
        self.current.send_modify(|snapshot| {
            snapshot.advance(false);
            self.close_admissions(snapshot.exhausted);
            if !snapshot.exhausted {
                snapshot.unresolved_generation = match snapshot.unresolved_generation.checked_add(1)
                {
                    Some(value) => value,
                    None => {
                        snapshot.exhausted = true;
                        snapshot.state = AvailabilityState::Background;
                        snapshot.unresolved = None;
                        self.close_admissions(true);
                        self.publish(snapshot);
                        return;
                    }
                };
                snapshot.state = AvailabilityState::Unresolved;
                snapshot
                    .unresolved
                    .get_or_insert_with(|| SessionDeadline::new(AVAILABILITY_RESOLUTION));
            }
            epoch = AppAvailabilityEpoch(snapshot.epoch);
            self.publish(snapshot);
        });
        epoch
    }

    pub fn resolve(&self, epoch: AppAvailabilityEpoch, foreground: bool) -> bool {
        let mut accepted = false;
        self.current.send_if_modified(|snapshot| {
            if snapshot.exhausted
                || snapshot.state != AvailabilityState::Unresolved
                || snapshot.epoch != epoch.0
            {
                return false;
            }
            if snapshot
                .unresolved
                .is_some_and(|deadline| deadline.expired())
            {
                snapshot.observe(false);
                self.close_admissions(true);
                self.publish(snapshot);
                return true;
            }
            snapshot.observe(foreground);
            if !foreground || snapshot.exhausted {
                self.close_admissions(true);
            }
            self.publish(snapshot);
            accepted = true;
            true
        });
        accepted
    }

    pub(super) fn receiver(&self) -> watch::Receiver<Snapshot> {
        self.current.subscribe()
    }

    pub(super) fn expire_unresolved(&self, deadline: SessionDeadline) -> bool {
        let mut expired = false;
        self.current.send_if_modified(|snapshot| {
            if snapshot.state != AvailabilityState::Unresolved
                || snapshot.unresolved != Some(deadline)
                || !deadline.expired()
            {
                return false;
            }
            snapshot.observe(false);
            self.close_admissions(true);
            self.publish(snapshot);
            expired = true;
            true
        });
        expired
    }

    pub(super) fn subscribe(&self) -> AppAvailabilitySubscription {
        let receiver = self.current.subscribe();
        let snapshot = receiver.borrow();
        let transitions = self.transitions.subscribe();
        let initial = *snapshot;
        drop(snapshot);
        AppAvailabilitySubscription {
            receiver,
            source: Arc::downgrade(&self.current),
            background_generation: initial.background_generation,
            initial,
            transitions,
            admissions: Arc::downgrade(&self.admissions),
        }
    }
}

impl Default for AppAvailabilitySource {
    fn default() -> Self {
        Self::new()
    }
}

pub(super) struct AppAvailabilitySubscription {
    receiver: watch::Receiver<Snapshot>,
    source: Weak<watch::Sender<Snapshot>>,
    background_generation: u64,
    pub initial: Snapshot,
    pub transitions: broadcast::Receiver<Snapshot>,
    admissions: Weak<Mutex<Vec<Weak<CaptureAdmission>>>>,
}

#[derive(Clone)]
pub(super) struct LiveAvailability {
    receiver: watch::Receiver<Snapshot>,
    source: Weak<watch::Sender<Snapshot>>,
    background_generation: u64,
}

impl AppAvailabilitySubscription {
    pub fn start_hold(&mut self) {
        let current = self.receiver.borrow();
        self.transitions = self.transitions.resubscribe();
        drop(current);
    }

    pub fn bind_admission(&self, admission: &Arc<CaptureAdmission>) -> Result<(), BrowserError> {
        let snapshot = self.receiver.borrow();
        let registrations = self.admissions.upgrade().ok_or(BrowserError::Cancelled)?;
        let mut registrations = registrations
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        registrations.retain(|entry| entry.strong_count() != 0);
        let weak = Arc::downgrade(admission);
        if !registrations.iter().any(|entry| entry.ptr_eq(&weak)) {
            if registrations.len() >= 32 {
                admission.invalidate();
                return Err(BrowserError::CleanupFailed);
            }
            registrations.push(weak);
        }
        if self.initial.state != AvailabilityState::Foreground
            || snapshot.exhausted
            || snapshot.background_generation != self.background_generation
            || matches!(
                snapshot.state,
                AvailabilityState::Unknown | AvailabilityState::Background
            )
        {
            admission.invalidate();
            return Err(BrowserError::Cancelled);
        }
        if snapshot.state == AvailabilityState::Unresolved {
            admission.close_soft();
        }
        Ok(())
    }

    pub fn updates(&self) -> watch::Receiver<Snapshot> {
        self.receiver.clone()
    }

    pub fn live(&self) -> LiveAvailability {
        LiveAvailability {
            receiver: self.receiver.clone(),
            source: self.source.clone(),
            background_generation: self.background_generation,
        }
    }
}

impl LiveAvailability {
    pub fn check_snapshot(&self, snapshot: Snapshot) -> Result<Snapshot, BrowserError> {
        if self.source.upgrade().is_none()
            || snapshot.exhausted
            || snapshot.background_generation != self.background_generation
            || matches!(
                snapshot.state,
                AvailabilityState::Unknown | AvailabilityState::Background
            )
        {
            Err(BrowserError::Cancelled)
        } else {
            Ok(snapshot)
        }
    }

    pub fn current(&self) -> Result<Snapshot, BrowserError> {
        self.check_snapshot(*self.receiver.borrow())
    }
}

#[cfg(test)]
#[path = "availability_tests.rs"]
mod tests;
