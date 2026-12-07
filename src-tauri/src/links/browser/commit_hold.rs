use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use tokio::sync::{broadcast, Notify};

use super::admission::PairAdmission;
use super::availability::{AppAvailabilitySubscription, LiveAvailability};
use super::deadline::SessionDeadline;
use super::observer::{Availability, AvailabilityState, SessionObserver};
use super::BrowserError;

pub(super) struct CommitAdmission {
    pair: PairAdmission,
    observer: Arc<SessionObserver>,
    process: LiveAvailability,
    view: LiveAvailability,
    closed: AtomicBool,
    writing: AtomicBool,
    process_generation: AtomicU64,
    view_generation: AtomicU64,
    process_unresolved: AtomicBool,
    view_unresolved: AtomicBool,
    deadline: Mutex<Option<SessionDeadline>>,
    changed: Notify,
    streams: Mutex<(AppAvailabilitySubscription, AppAvailabilitySubscription)>,
}

impl CommitAdmission {
    pub fn new(
        pair: PairAdmission,
        observer: Arc<SessionObserver>,
        mut process: AppAvailabilitySubscription,
        mut view: AppAvailabilitySubscription,
    ) -> Arc<Self> {
        let bound = process.bind_admission(observer.admission());
        process.start_hold();
        view.start_hold();
        let returned = pair.mark_returned();
        let initially_foreground = process.initial.state == AvailabilityState::Foreground
            && view.initial.state == AvailabilityState::Foreground;
        let admission = Arc::new(Self {
            pair,
            observer,
            process: process.live(),
            view: view.live(),
            closed: AtomicBool::new(false),
            writing: AtomicBool::new(false),
            process_generation: AtomicU64::new(0),
            view_generation: AtomicU64::new(0),
            process_unresolved: AtomicBool::new(false),
            view_unresolved: AtomicBool::new(false),
            deadline: Mutex::new(None),
            changed: Notify::new(),
            streams: Mutex::new((process, view)),
        });
        if bound.is_err() || returned.is_err() || !initially_foreground {
            admission.discard();
        }
        admission
    }

    pub fn discard(&self) {
        self.observer.request_relock();
        self.observer.fail(BrowserError::Cancelled);
        self.changed.notify_one();
    }

    pub fn closed(&self) {
        if self.ready().is_err() {
            self.discard();
        }
        self.observer.view_closed();
        self.closed.store(true, Ordering::SeqCst);
        self.changed.notify_one();
    }

    fn observe(
        &self,
        live: &LiveAvailability,
        value: Availability,
        unresolved: &AtomicBool,
    ) -> Result<(), BrowserError> {
        live.check_snapshot(value)?;
        let was_unresolved = unresolved.swap(
            value.state == AvailabilityState::Unresolved,
            Ordering::SeqCst,
        );
        let mut first = self
            .deadline
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if value.state == AvailabilityState::Unresolved {
            self.observer.admission().close_soft();
            let deadline = value.unresolved.ok_or(BrowserError::Cancelled)?;
            if first.is_none_or(|old| deadline.observed_at() < old.observed_at()) {
                *first = Some(deadline);
            }
            if self.writing.load(Ordering::SeqCst) {
                return Err(BrowserError::Cancelled);
            }
        }
        if (was_unresolved || value.state == AvailabilityState::Unresolved)
            && first.is_some_and(|first| first.expired_when(value.observed_at))
        {
            return Err(BrowserError::Cancelled);
        }
        Ok(())
    }

    fn drain(&self) -> Result<(), BrowserError> {
        let mut streams = self
            .streams
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let (process, view) = &mut *streams;
        let mut events = Vec::with_capacity(64);
        for (subscription, process, active) in [
            (process, true, true),
            (view, false, !self.closed.load(Ordering::SeqCst)),
        ] {
            if !active {
                continue;
            }
            for _ in 0..32 {
                match subscription.transitions.try_recv() {
                    Ok(value) => events.push((value, process)),
                    Err(broadcast::error::TryRecvError::Empty) => break,
                    Err(_) => return Err(BrowserError::Cancelled),
                }
            }
        }
        events.sort_by_key(|(value, _)| value.observed_at.observed_at());
        for (value, process) in events {
            let (live, unresolved) = if process {
                (&self.process, &self.process_unresolved)
            } else {
                (&self.view, &self.view_unresolved)
            };
            self.observe(live, value, unresolved)?;
        }
        Ok(())
    }

    fn ready(&self) -> Result<bool, BrowserError> {
        if let Err(error) = self.drain() {
            self.discard();
            return Err(error);
        }
        self.pair.check()?;
        if self.observer.cancellation().is_cancelled() {
            return Err(BrowserError::Cancelled);
        }
        let process = self.process.current()?;
        self.observe(&self.process, process, &self.process_unresolved)?;
        let mut ready = process.state == AvailabilityState::Foreground;
        if !self.closed.load(Ordering::SeqCst) {
            let view = self.view.current()?;
            self.observe(&self.view, view, &self.view_unresolved)?;
            ready &= view.state == AvailabilityState::Foreground;
        }
        if !ready
            && self
                .deadline
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .is_some_and(|deadline| deadline.expired())
        {
            return Err(BrowserError::Cancelled);
        }
        Ok(ready)
    }

    pub fn check(&self) -> Result<(), BrowserError> {
        if !self.ready()? {
            return Err(BrowserError::Cancelled);
        }
        if self.writing.load(Ordering::SeqCst) {
            let process = self.process.current()?;
            if process.unresolved_generation != self.process_generation.load(Ordering::SeqCst) {
                return Err(BrowserError::Cancelled);
            }
            if !self.closed.load(Ordering::SeqCst)
                && self.view.current()?.unresolved_generation
                    != self.view_generation.load(Ordering::SeqCst)
            {
                return Err(BrowserError::Cancelled);
            }
        }
        Ok(())
    }

    pub async fn wait_ready(&self) -> Result<(), BrowserError> {
        loop {
            let changed = self.changed.notified();
            match self.ready() {
                Ok(true) => {
                    self.process_generation.store(
                        self.process.current()?.unresolved_generation,
                        Ordering::SeqCst,
                    );
                    self.view_generation
                        .store(self.view.current()?.unresolved_generation, Ordering::SeqCst);
                    self.writing.store(true, Ordering::SeqCst);
                    return self.check();
                }
                Ok(false) => {}
                Err(error) => {
                    self.discard();
                    return Err(error);
                }
            }
            let cancellation = self.observer.cancellation();
            tokio::select! {
                _ = changed => {}
                _ = cancellation.cancelled() => return Err(BrowserError::Cancelled),
            }
        }
    }

    pub async fn monitor(self: Arc<Self>) {
        let (mut process, mut view) = {
            let streams = self
                .streams
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            (streams.0.updates(), streams.1.updates())
        };
        loop {
            if self.ready().is_err() {
                self.discard();
                std::future::pending::<()>().await;
            }
            self.changed.notify_one();
            let deadline = *self
                .deadline
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let unresolved = self
                .process
                .current()
                .is_ok_and(|value| value.state == AvailabilityState::Unresolved)
                || (!self.closed.load(Ordering::SeqCst)
                    && self
                        .view
                        .current()
                        .is_ok_and(|value| value.state == AvailabilityState::Unresolved));
            tokio::select! {
                result = process.changed() => if result.is_err() { self.discard(); },
                result = view.changed(), if !self.closed.load(Ordering::SeqCst) => if result.is_err() { self.discard(); },
                _ = async {
                    match deadline.filter(|_| unresolved) {
                        Some(deadline) => tokio::time::sleep(deadline.remaining()).await,
                        None => std::future::pending::<()>().await,
                    }
                } => {}
            }
        }
    }
}
