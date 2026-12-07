use std::sync::{Arc, Mutex};

use tokio::sync::watch;

use crate::links::browser::{AppAvailabilityEpoch, AppAvailabilitySource};

#[derive(Clone, Copy)]
pub(super) struct Reading {
    pub active: bool,
    pub locked: bool,
}

#[derive(Clone, Copy)]
pub(super) struct ReadTicket {
    revision: u64,
    focus: u64,
}

#[derive(Default)]
struct Facts {
    known: bool,
    ever_known: bool,
    active: bool,
    locked: bool,
    saw_locked: bool,
    lock_pending: bool,
    sleeping: bool,
    required_focus: Option<u64>,
    lock_focus: Option<u64>,
    revision: u64,
    focus: u64,
    exhausted: bool,
    pending: Option<AppAvailabilityEpoch>,
    reported: Option<bool>,
}

impl Facts {
    fn advance(&mut self) {
        match self.revision.checked_add(1) {
            Some(next) => self.revision = next,
            None => self.exhausted = true,
        }
    }

    fn require_focus(&mut self) {
        match self.focus.checked_add(1) {
            Some(next) => self.required_focus = Some(next),
            None => self.exhausted = true,
        }
    }

    fn allows_foreground(&self) -> bool {
        self.known
            && self.active
            && !self.locked
            && !self.lock_pending
            && !self.sleeping
            && self.required_focus.is_none()
            && !self.exhausted
    }
}

pub(super) struct NativeGate {
    source: AppAvailabilitySource,
    facts: Mutex<Facts>,
    changed: watch::Sender<u64>,
    refresh: watch::Sender<u64>,
    #[cfg(all(test, feature = "link-capture-native-tests"))]
    trace: Mutex<Trace>,
}

#[cfg(all(test, feature = "link-capture-native-tests"))]
#[derive(Clone, serde::Serialize)]
pub(super) struct Emission {
    pub(super) kind: &'static str,
    pub(super) elapsed_ms: f64,
    pub(super) epoch: Option<String>,
    pub(super) accepted: Option<bool>,
}

#[cfg(all(test, feature = "link-capture-native-tests"))]
struct Trace {
    started: std::time::Instant,
    emissions: Vec<Emission>,
    overflow: bool,
}

impl NativeGate {
    pub fn new(source: AppAvailabilitySource) -> Arc<Self> {
        Arc::new(Self {
            source,
            facts: Mutex::new(Facts::default()),
            changed: watch::Sender::new(0),
            refresh: watch::Sender::new(0),
            #[cfg(all(test, feature = "link-capture-native-tests"))]
            trace: Mutex::new(Trace {
                started: std::time::Instant::now(),
                emissions: Vec::new(),
                overflow: false,
            }),
        })
    }

    #[cfg(all(test, feature = "link-capture-native-tests"))]
    pub fn record(
        &self,
        kind: &'static str,
        epoch: Option<AppAvailabilityEpoch>,
        accepted: Option<bool>,
    ) {
        let mut trace = self.trace.lock().unwrap_or_else(|error| error.into_inner());
        if trace.emissions.len() >= 512 {
            trace.overflow = true;
            return;
        }
        let elapsed_ms = trace.started.elapsed().as_secs_f64() * 1000.0;
        trace.emissions.push(Emission {
            kind,
            elapsed_ms,
            epoch: epoch.map(|epoch| format!("{epoch:?}")),
            accepted,
        });
    }

    #[cfg(all(test, feature = "link-capture-native-tests"))]
    pub fn emissions(&self) -> (Vec<Emission>, bool) {
        let trace = self.trace.lock().unwrap_or_else(|error| error.into_inner());
        (trace.emissions.clone(), trace.overflow)
    }

    pub fn changes(&self) -> watch::Receiver<u64> {
        self.changed.subscribe()
    }

    pub fn refreshes(&self) -> watch::Receiver<u64> {
        self.refresh.subscribe()
    }

    fn notify(&self) {
        self.changed
            .send_modify(|value| *value = value.saturating_add(1));
    }

    pub fn ticket(&self) -> ReadTicket {
        let facts = self.facts.lock().unwrap_or_else(|error| error.into_inner());
        ReadTicket {
            revision: facts.revision,
            focus: facts.focus,
        }
    }

    pub fn focus_regained(&self) {
        let mut facts = self.facts.lock().unwrap_or_else(|error| error.into_inner());
        match facts.focus.checked_add(1) {
            Some(next) => facts.focus = next,
            None => {
                facts.exhausted = true;
                self.publish_background(&mut facts);
            }
        }
        drop(facts);
        self.refresh
            .send_modify(|value| *value = value.saturating_add(1));
    }

    pub fn reading(&self, ticket: ReadTicket, reading: Reading) -> bool {
        let mut facts = self.facts.lock().unwrap_or_else(|error| error.into_inner());
        if facts.exhausted || facts.revision != ticket.revision {
            return false;
        }
        let was_locked = facts.locked;
        if reading.locked {
            facts.saw_locked = true;
        }
        let fresh_focus = facts
            .required_focus
            .is_some_and(|required| ticket.focus >= required);
        let fresh_lock_focus = facts
            .lock_focus
            .is_some_and(|required| ticket.focus >= required);
        if !reading.locked
            && (was_locked || (!facts.saw_locked && fresh_lock_focus && reading.active))
        {
            facts.lock_pending = false;
            facts.lock_focus = None;
        }
        if !reading.locked && reading.active && fresh_focus {
            facts.required_focus = None;
        }
        facts.known = true;
        facts.ever_known = true;
        facts.active = reading.active;
        facts.locked = reading.locked;
        if !facts.allows_foreground() {
            self.publish_background(&mut facts);
        }
        drop(facts);
        self.notify();
        true
    }

    pub fn reading_with_sleep(&self, ticket: ReadTicket, reading: Reading, sleeping: bool) -> bool {
        let mut facts = self.facts.lock().unwrap_or_else(|error| error.into_inner());
        if facts.exhausted || facts.revision != ticket.revision {
            return false;
        }
        if facts.sleeping != sleeping {
            facts.advance();
            facts.sleeping = sleeping;
            facts.require_focus();
            self.publish_background(&mut facts);
            drop(facts);
            self.notify();
            return false;
        }
        drop(facts);
        self.reading(ticket, reading)
    }

    pub fn changed_values(&self, active: Option<bool>, locked: Option<bool>) {
        let mut facts = self.facts.lock().unwrap_or_else(|error| error.into_inner());
        facts.advance();
        let was_locked = facts.locked;
        if let Some(value) = active {
            facts.active = value;
        }
        if let Some(value) = locked {
            facts.locked = value;
            facts.saw_locked |= value;
            if was_locked && !value {
                facts.lock_pending = false;
                facts.lock_focus = None;
            }
        }
        if facts.exhausted
            || (facts.ever_known && !facts.allows_foreground())
            || active == Some(false)
            || locked == Some(true)
        {
            self.publish_background(&mut facts);
        }
        drop(facts);
        self.notify();
    }

    pub fn lock_requested(&self) {
        let mut facts = self.facts.lock().unwrap_or_else(|error| error.into_inner());
        facts.advance();
        facts.lock_pending = true;
        match facts.focus.checked_add(1) {
            Some(next) => facts.lock_focus = Some(next),
            None => facts.exhausted = true,
        }
        self.publish_background(&mut facts);
        drop(facts);
        self.notify();
    }

    pub fn sleep(&self, sleeping: bool) {
        let mut facts = self.facts.lock().unwrap_or_else(|error| error.into_inner());
        if facts.sleeping == sleeping {
            return;
        }
        facts.advance();
        facts.sleeping = sleeping;
        facts.require_focus();
        self.publish_background(&mut facts);
        drop(facts);
        self.notify();
    }

    pub fn unavailable(&self) {
        let mut facts = self.facts.lock().unwrap_or_else(|error| error.into_inner());
        facts.advance();
        facts.known = false;
        if facts.ever_known || facts.reported == Some(false) || facts.pending.is_some() {
            facts.require_focus();
            self.publish_background(&mut facts);
        }
        drop(facts);
        self.notify();
    }

    pub fn invalidated(&self) {
        let mut facts = self.facts.lock().unwrap_or_else(|error| error.into_inner());
        facts.advance();
        facts.known = false;
        self.publish_background(&mut facts);
        drop(facts);
        self.notify();
    }

    pub fn binding_started(&self) {
        self.unavailable();
        let mut facts = self.facts.lock().unwrap_or_else(|error| error.into_inner());
        facts.active = false;
        facts.locked = false;
        facts.saw_locked = false;
        facts.lock_pending = false;
        facts.lock_focus = None;
    }

    fn publish_background(&self, facts: &mut Facts) {
        let changed = facts.reported != Some(false) || facts.pending.is_some();
        facts.pending = None;
        facts.reported = Some(false);
        if changed {
            self.source.background_observed();
            #[cfg(all(test, feature = "link-capture-native-tests"))]
            self.record("background", None, None);
        }
    }

    pub fn observe_focus(&self, foreground: bool) -> Option<AppAvailabilityEpoch> {
        let mut facts = self.facts.lock().unwrap_or_else(|error| error.into_inner());
        if !facts.allows_foreground() {
            facts.pending = None;
            return None;
        }
        if foreground {
            if let Some(epoch) = facts.pending.take() {
                let accepted = self.source.resolve(epoch, true);
                #[cfg(all(test, feature = "link-capture-native-tests"))]
                self.record("resolve-foreground", Some(epoch), Some(accepted));
                facts.reported = Some(accepted);
                if !accepted {
                    facts.require_focus();
                }
            } else if facts.reported != Some(true) {
                self.source.foreground_observed();
                #[cfg(all(test, feature = "link-capture-native-tests"))]
                self.record("foreground", None, None);
                facts.reported = Some(true);
            }
            return None;
        }
        if facts.pending.is_some() || facts.reported == Some(false) {
            return None;
        }
        let epoch = self.source.availability_unresolved();
        #[cfg(all(test, feature = "link-capture-native-tests"))]
        self.record("unresolved", Some(epoch), None);
        facts.pending = Some(epoch);
        facts.reported = None;
        Some(epoch)
    }

    pub fn recheck(&self, epoch: AppAvailabilityEpoch, foreground: bool) -> Option<bool> {
        let mut facts = self.facts.lock().unwrap_or_else(|error| error.into_inner());
        if facts.pending != Some(epoch) {
            return None;
        }
        facts.pending = None;
        let foreground = foreground && facts.allows_foreground();
        let accepted = self.source.resolve(epoch, foreground);
        #[cfg(all(test, feature = "link-capture-native-tests"))]
        self.record(
            if foreground {
                "recheck-foreground"
            } else {
                "recheck-background"
            },
            Some(epoch),
            Some(accepted),
        );
        facts.reported = Some(accepted && foreground);
        if !accepted {
            facts.require_focus();
        }
        Some(accepted)
    }

    pub fn background(&self) {
        let mut facts = self.facts.lock().unwrap_or_else(|error| error.into_inner());
        self.publish_background(&mut facts);
    }
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
