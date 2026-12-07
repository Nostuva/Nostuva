use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{Mutex, Notify, OwnedMutexGuard};

use crate::links::capture::CaptureCancellation;

const HANDOVER_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProducerError {
    Busy,
    RequiresRestart,
    Cancelled,
}

#[derive(Default)]
struct ProducerState {
    reserved: AtomicBool,
    quarantined: AtomicBool,
}

pub(super) struct ProducerOwner {
    slot: Arc<Mutex<()>>,
    state: Arc<ProducerState>,
    wake: Arc<Notify>,
}

impl ProducerOwner {
    pub fn new(wake: Arc<Notify>) -> Self {
        Self {
            slot: Arc::new(Mutex::new(())),
            state: Arc::new(ProducerState::default()),
            wake,
        }
    }

    pub fn automatic_available(&self) -> bool {
        !self.state.reserved.load(Ordering::SeqCst)
            && !self.state.quarantined.load(Ordering::SeqCst)
    }

    pub fn requires_restart(&self) -> bool {
        self.state.quarantined.load(Ordering::SeqCst)
    }

    pub fn quarantine(&self) {
        self.state.quarantined.store(true, Ordering::SeqCst);
        self.wake.notify_one();
    }

    pub fn reserve(&self) -> Result<ManualAdmission, ProducerError> {
        if self.state.quarantined.load(Ordering::SeqCst) {
            return Err(ProducerError::RequiresRestart);
        }
        self.state
            .reserved
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .map_err(|_| ProducerError::Busy)?;
        Ok(ManualAdmission {
            slot: self.slot.clone(),
            state: self.state.clone(),
            wake: self.wake.clone(),
            transferred: false,
        })
    }

    pub async fn automatic(&self) -> Option<AutomaticReservation> {
        if !self.automatic_available() {
            return None;
        }
        let slot = self.slot.clone().lock_owned().await;
        if !self.automatic_available() {
            return None;
        }
        Some(AutomaticReservation(ProducerLease {
            state: self.state.clone(),
            wake: self.wake.clone(),
            _slot: slot,
            manual: false,
            requires_cleanup: false,
        }))
    }
}

pub(super) struct ManualAdmission {
    slot: Arc<Mutex<()>>,
    state: Arc<ProducerState>,
    wake: Arc<Notify>,
    transferred: bool,
}

impl ManualAdmission {
    pub async fn acquire(
        mut self,
        cancellation: &CaptureCancellation,
    ) -> Result<ManualReservation, ProducerError> {
        let slot = tokio::select! {
            biased;
            _ = cancellation.cancelled() => return Err(ProducerError::Cancelled),
            slot = tokio::time::timeout(
                HANDOVER_TIMEOUT,
                self.slot.clone().lock_owned(),
            ) => match slot {
                Ok(slot) => slot,
                Err(_) => {
                    self.state.quarantined.store(true, Ordering::SeqCst);
                    return Err(ProducerError::RequiresRestart);
                }
            },
        };
        if self.state.quarantined.load(Ordering::SeqCst) {
            return Err(ProducerError::RequiresRestart);
        }
        if cancellation.is_cancelled() {
            return Err(ProducerError::Cancelled);
        }
        self.transferred = true;
        Ok(ManualReservation(ProducerLease {
            state: self.state.clone(),
            wake: self.wake.clone(),
            _slot: slot,
            manual: true,
            requires_cleanup: true,
        }))
    }
}

impl Drop for ManualAdmission {
    fn drop(&mut self) {
        if !self.transferred {
            self.state.reserved.store(false, Ordering::SeqCst);
            self.wake.notify_one();
        }
    }
}

struct ProducerLease {
    state: Arc<ProducerState>,
    wake: Arc<Notify>,
    _slot: OwnedMutexGuard<()>,
    manual: bool,
    requires_cleanup: bool,
}

impl Drop for ProducerLease {
    fn drop(&mut self) {
        if self.requires_cleanup {
            self.state.quarantined.store(true, Ordering::SeqCst);
        }
        if self.manual {
            self.state.reserved.store(false, Ordering::SeqCst);
        }
        self.wake.notify_one();
    }
}

pub struct ManualReservation(ProducerLease);

impl ManualReservation {
    pub fn release_after_cleanup(mut self) {
        self.0.requires_cleanup = false;
    }
}

pub(super) struct AutomaticReservation(ProducerLease);

impl AutomaticReservation {
    pub fn started(&mut self) {
        self.0.requires_cleanup = true;
    }

    pub fn release_after_cleanup(mut self) {
        self.0.requires_cleanup = false;
    }
}
