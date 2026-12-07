//! A pause shared by every cloud job, so one rate limit or setup problem doesn't fail them one by one.

use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
struct Pause {
    message: String,
    until: Option<Instant>,
}

// ponytail: one process-wide pause; per-model pauses if kinds ever use different models at once.
static PAUSE: Mutex<Option<Pause>> = Mutex::new(None);

fn active_at(pause: &mut Option<Pause>, now: Instant) -> Option<String> {
    if pause
        .as_ref()
        .is_some_and(|p| p.until.is_some_and(|until| now >= until))
    {
        *pause = None;
    }
    pause.as_ref().map(|p| p.message.clone())
}

/// Pauses cloud jobs for `retry_after`, or until the settings change when `None`.
pub fn pause(message: String, retry_after: Option<Duration>) {
    log::warn!("{message}");
    *PAUSE.lock().unwrap_or_else(|e| e.into_inner()) = Some(Pause {
        message,
        until: retry_after.map(|wait| Instant::now() + wait),
    });
}

/// The pause message while cloud jobs wait.
pub fn current() -> Option<String> {
    active_at(
        &mut PAUSE.lock().unwrap_or_else(|e| e.into_inner()),
        Instant::now(),
    )
}

/// Clears the pause because the settings were saved.
pub fn clear() {
    *PAUSE.lock().unwrap_or_else(|e| e.into_inner()) = None;
    SETTINGS_GENERATION.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    FAILURES.store(0, std::sync::atomic::Ordering::SeqCst);
}

static FAILURES: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Counts a request that reached OpenRouter and failed; returns how many failed in a row.
pub fn count_failure() -> u8 {
    FAILURES.fetch_add(1, std::sync::atomic::Ordering::SeqCst).saturating_add(1)
}

pub fn reset_failures() {
    FAILURES.store(0, std::sync::atomic::Ordering::SeqCst);
}

static SETTINGS_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Changes whenever cloud settings are saved, so a request that fails afterwards doesn't pause on stale settings.
pub fn settings_generation() -> u64 {
    SETTINGS_GENERATION.load(std::sync::atomic::Ordering::SeqCst)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_timed_pause_ends_on_its_own_and_an_open_one_waits() {
        let now = Instant::now();
        let mut pause = Some(Pause {
            message: "rate limited".into(),
            until: Some(now + Duration::from_secs(60)),
        });
        assert_eq!(active_at(&mut pause, now).as_deref(), Some("rate limited"));
        assert_eq!(active_at(&mut pause, now + Duration::from_secs(61)), None);
        assert!(pause.is_none());

        let mut open = Some(Pause {
            message: "fix settings".into(),
            until: None,
        });
        let much_later = now + Duration::from_secs(7 * 24 * 60 * 60);
        assert_eq!(active_at(&mut open, much_later).as_deref(), Some("fix settings"));
    }
}
