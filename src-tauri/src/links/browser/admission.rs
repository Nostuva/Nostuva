use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use tokio::sync::watch;

use crate::links::capture::CaptureCancellation;

use super::BrowserError;

#[derive(Default)]
pub(super) struct CaptureAdmission {
    state: AtomicU64,
    pair: Mutex<Option<CaptureCancellation>>,
    invalidations: watch::Sender<u64>,
}

impl CaptureAdmission {
    pub fn generation(&self) -> u64 {
        self.state.load(Ordering::SeqCst) >> 2
    }

    pub fn subscribe(&self) -> watch::Receiver<u64> {
        self.invalidations.subscribe()
    }

    pub fn invalidate(&self) {
        let previous = self
            .state
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |state| {
                Some(state.saturating_add(4) & !3)
            })
            .unwrap();
        let generation = (previous.saturating_add(4) & !3) >> 2;
        let pair = self
            .pair
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone();
        if let Some(pair) = pair {
            pair.cancel();
        }
        self.invalidations
            .send_modify(|current| *current = (*current).max(generation));
    }

    pub fn close_soft(&self) {
        let previous = self
            .state
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |state| {
                Some(if state & 2 != 0 {
                    state & !1
                } else {
                    state.saturating_add(4) & !3
                })
            })
            .unwrap();
        if previous & 2 == 0 {
            if let Some(pair) = self
                .pair
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .as_ref()
            {
                pair.cancel();
            }
        }
        let generation = self.generation();
        self.invalidations
            .send_modify(|current| *current = (*current).max(generation));
    }

    pub fn reopen(&self, expected: u64) -> Result<(), BrowserError> {
        let Some(closed) = expected
            .checked_mul(4)
            .filter(|state| *state < u64::MAX - 3)
        else {
            return Err(BrowserError::CleanupFailed);
        };
        match self
            .state
            .compare_exchange(closed, closed | 1, Ordering::SeqCst, Ordering::SeqCst)
        {
            Ok(_) => Ok(()),
            Err(current) if current == closed | 1 => Ok(()),
            Err(_) => Err(BrowserError::Stale),
        }
    }

    pub fn begin_pair(self: &Arc<Self>) -> Result<PairAdmission, BrowserError> {
        let observed = self.state.load(Ordering::SeqCst);
        if observed & 1 == 0 {
            return Err(BrowserError::Busy);
        }
        let cancellation = CaptureCancellation::default();
        {
            let mut pair = self.pair.lock().unwrap_or_else(|error| error.into_inner());
            if pair.is_some() {
                return Err(BrowserError::Busy);
            }
            *pair = Some(cancellation.clone());
        }
        // Publishing before rechecking makes invalidation either prevent this pair or cancel its token.
        if self.state.load(Ordering::SeqCst) != observed {
            cancellation.cancel();
            self.pair
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .take();
            return Err(BrowserError::Stale);
        }
        Ok(PairAdmission {
            owner: self.clone(),
            state: observed,
            cancellation,
        })
    }
}

pub(super) struct PairAdmission {
    owner: Arc<CaptureAdmission>,
    state: u64,
    cancellation: CaptureCancellation,
}

impl PairAdmission {
    pub fn cancellation(&self) -> CaptureCancellation {
        self.cancellation.clone()
    }

    pub fn mark_returned(&self) -> Result<(), BrowserError> {
        self.owner
            .state
            .compare_exchange(
                self.state,
                self.state | 2,
                Ordering::SeqCst,
                Ordering::SeqCst,
            )
            .map(|_| ())
            .or_else(|current| {
                if current >> 2 == self.state >> 2 && current & 2 != 0 {
                    Ok(())
                } else {
                    Err(BrowserError::Stale)
                }
            })
    }

    pub fn check(&self) -> Result<(), BrowserError> {
        if self.cancellation.is_cancelled() || self.owner.generation() != self.state >> 2 {
            Err(BrowserError::Stale)
        } else {
            Ok(())
        }
    }
}

impl Drop for PairAdmission {
    fn drop(&mut self) {
        self.cancellation.cancel();
        self.owner
            .pair
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn soft_close_preserves_only_a_pair_marked_returned_and_blocks_new_admission() {
        let admission = Arc::new(CaptureAdmission::default());
        let original = admission.generation();
        admission.reopen(original).unwrap();
        let pair = admission.begin_pair().unwrap();
        let native = pair.cancellation();
        pair.mark_returned().unwrap();
        admission.close_soft();
        assert!(!native.is_cancelled());
        pair.check().unwrap();
        assert!(matches!(admission.begin_pair(), Err(BrowserError::Busy)));
        admission.invalidate();
        assert!(native.is_cancelled());
        assert_eq!(pair.check(), Err(BrowserError::Stale));
        assert_eq!(admission.reopen(original), Err(BrowserError::Stale));
    }

    #[test]
    fn foreground_readmission_does_not_revive_a_pair_waiting_for_cleanup_or_commit() {
        let admission = Arc::new(CaptureAdmission::default());
        admission.reopen(admission.generation()).unwrap();
        let interrupted = admission.begin_pair().unwrap();
        admission.invalidate();
        admission.reopen(admission.generation()).unwrap();
        assert_eq!(interrupted.check(), Err(BrowserError::Stale));
        assert!(matches!(admission.begin_pair(), Err(BrowserError::Busy)));
        drop(interrupted);
        let next = admission.begin_pair().unwrap();
        next.check().unwrap();
        assert!(!next.cancellation().is_cancelled());
    }

    #[test]
    fn a_fresh_availability_result_cannot_reopen_after_a_newer_unresolved_event() {
        let admission = Arc::new(CaptureAdmission::default());
        admission.invalidate();
        let recheck_generation = admission.generation();
        admission.invalidate();
        assert_eq!(
            admission.reopen(recheck_generation),
            Err(BrowserError::Stale)
        );
        assert!(matches!(admission.begin_pair(), Err(BrowserError::Busy)));
    }

    #[test]
    fn invalidations_remain_visible_across_a_quick_background_foreground_cycle() {
        let admission = Arc::new(CaptureAdmission::default());
        let mut changes = admission.subscribe();
        admission.reopen(admission.generation()).unwrap();
        admission.invalidate();
        admission.reopen(admission.generation()).unwrap();
        assert!(changes.has_changed().unwrap());
        assert_eq!(*changes.borrow_and_update(), 1);
        admission.invalidate();
        assert_eq!(*changes.borrow(), 2);
    }
}

#[cfg(test)]
mod return_race_tests {
    use super::*;

    #[test]
    fn a_soft_close_that_wins_return_cancels_the_partial_pair_permanently() {
        let admission = Arc::new(CaptureAdmission::default());
        admission.reopen(admission.generation()).unwrap();
        let pair = admission.begin_pair().unwrap();
        admission.close_soft();
        assert_eq!(pair.mark_returned(), Err(BrowserError::Stale));
        assert!(pair.cancellation().is_cancelled());
        admission.reopen(admission.generation()).unwrap();
        assert_eq!(pair.check(), Err(BrowserError::Stale));
    }

    #[test]
    fn return_and_soft_close_are_atomic_in_both_race_orders() {
        for _ in 0..100 {
            let admission = Arc::new(CaptureAdmission::default());
            admission.reopen(admission.generation()).unwrap();
            let pair = admission.begin_pair().unwrap();
            let barrier = Arc::new(std::sync::Barrier::new(2));
            let closing = admission.clone();
            let concurrent = barrier.clone();
            let closer = std::thread::spawn(move || {
                concurrent.wait();
                closing.close_soft();
            });
            barrier.wait();
            let returned = pair.mark_returned();
            closer.join().unwrap();
            assert_eq!(returned.is_ok(), pair.check().is_ok());
            assert_eq!(returned.is_err(), pair.cancellation().is_cancelled());
        }
    }
}
