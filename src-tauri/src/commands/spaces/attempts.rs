use once_cell::sync::Lazy;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::AppHandle;
use tauri_plugin_store::StoreExt;

pub(crate) const MAX_FAILURES: u32 = 5;
pub(crate) const COOLDOWN_MS: i64 = 180_000;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct AttemptState {
    pub(crate) failures: u32,
    pub(crate) blocked_until_ms: i64,
}

impl AttemptState {
    pub(crate) fn begin(&mut self, now_ms: i64) -> Result<(), String> {
        if self.blocked_until_ms > now_ms {
            let wait_secs = ((self.blocked_until_ms - now_ms) as f64 / 1000.0).ceil() as i64;
            return Err(format!(
                "Too many failed attempts. Retry in {}s.",
                wait_secs.max(1)
            ));
        }
        if self.blocked_until_ms > 0 {
            self.failures = 0;
            self.blocked_until_ms = 0;
        }
        self.failures += 1;
        if self.failures >= MAX_FAILURES {
            self.blocked_until_ms = now_ms + COOLDOWN_MS;
            self.failures = 0;
        }
        Ok(())
    }

    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }

    pub(crate) fn rejection_message(&self, now_ms: i64) -> String {
        if self.blocked_until_ms > now_ms {
            return "Too many failed attempts. Retry in 3 minutes.".to_string();
        }
        let remaining = MAX_FAILURES - self.failures;
        format!(
            "Invalid password ({} attempt{} remaining).",
            remaining,
            if remaining == 1 { "" } else { "s" }
        )
    }
}

static ATTEMPT_STATE: Lazy<Mutex<AttemptState>> = Lazy::new(|| Mutex::new(AttemptState::default()));

const STORE_FILE: &str = "security.json";
const KEY_FAILURES: &str = "auth_failures";
const KEY_BLOCKED_UNTIL: &str = "auth_blocked_until_ms";

fn save_attempt_state(app: &AppHandle, state: &AttemptState) {
    if let Ok(store) = app.store(STORE_FILE) {
        store.set(KEY_FAILURES, state.failures);
        store.set(KEY_BLOCKED_UNTIL, state.blocked_until_ms);
        if let Err(e) = store.save() {
            log::warn!("[attempts] failed to persist attempt state: {}", e);
        }
    }
}

fn load_attempt_state_from_store(app: &AppHandle) -> AttemptState {
    let Ok(store) = app.store(STORE_FILE) else {
        return AttemptState::default();
    };
    let failures = store
        .get(KEY_FAILURES)
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as u32;
    let blocked_until_ms = store
        .get(KEY_BLOCKED_UNTIL)
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    AttemptState {
        failures,
        blocked_until_ms,
    }
}

pub fn init_attempt_state(app: &AppHandle) {
    let loaded = load_attempt_state_from_store(app);
    if let Ok(mut s) = ATTEMPT_STATE.lock() {
        *s = loaded;
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub(crate) struct AttemptTicket<'a> {
    app: &'a AppHandle,
}

impl AttemptTicket<'_> {
    pub(crate) fn succeeded(self) {
        let Ok(mut state) = ATTEMPT_STATE.lock() else {
            return;
        };
        state.clear();
        save_attempt_state(self.app, &state);
    }

    pub(crate) fn rejected(self) -> String {
        match ATTEMPT_STATE.lock() {
            Ok(state) => state.rejection_message(now_ms()),
            Err(_) => "Invalid password".to_string(),
        }
    }
}

pub(crate) fn begin_attempt(app: &AppHandle) -> Result<AttemptTicket<'_>, String> {
    let mut state = ATTEMPT_STATE
        .lock()
        .map_err(|_| "Attempt state lock poisoned".to_string())?;
    state.begin(now_ms())?;
    save_attempt_state(app, &state);
    Ok(AttemptTicket { app })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fifth_attempt_still_runs_and_the_sixth_is_refused() {
        let mut state = AttemptState::default();
        for _ in 0..MAX_FAILURES {
            assert!(state.begin(1_000).is_ok());
        }
        let refusal = state.begin(1_001).unwrap_err();
        assert!(refusal.contains("Retry in"));
    }

    #[test]
    fn attempts_started_together_all_count_before_any_of_them_finishes() {
        let mut state = AttemptState::default();
        let started: Vec<_> = (0..10).map(|_| state.begin(5_000)).collect();
        assert_eq!(started.iter().filter(|result| result.is_ok()).count(), 5);
        assert_eq!(started.iter().filter(|result| result.is_err()).count(), 5);
    }

    #[test]
    fn a_success_clears_the_count() {
        let mut state = AttemptState::default();
        for _ in 0..4 {
            state.begin(0).unwrap();
        }
        state.clear();
        assert_eq!(state, AttemptState::default());
        assert!(state.begin(1).is_ok());
    }

    #[test]
    fn the_cooldown_ends_and_a_fresh_set_of_attempts_starts() {
        let mut state = AttemptState::default();
        for _ in 0..MAX_FAILURES {
            state.begin(0).unwrap();
        }
        assert!(state.begin(COOLDOWN_MS - 1).is_err());
        assert!(state.begin(COOLDOWN_MS + 1).is_ok());
        assert_eq!(state.failures, 1);
    }
}
