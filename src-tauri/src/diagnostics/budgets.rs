use serde::Deserialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

static APP_STARTED: OnceLock<Instant> = OnceLock::new();
static DASHBOARD_RECORDED: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    DashboardPaint,
    SearchResults,
    MemoryOpen,
    AttachmentRange,
}

impl Operation {
    pub fn code(self) -> u64 {
        match self {
            Self::DashboardPaint => 0,
            Self::SearchResults => 1,
            Self::MemoryOpen => 2,
            Self::AttachmentRange => 3,
        }
    }

    pub fn threshold(self) -> Duration {
        Duration::from_micros(match self {
            Self::DashboardPaint => 4_336_494,
            Self::SearchResults => 566_000,
            Self::MemoryOpen => 406_000,
            Self::AttachmentRange => return range_threshold(0),
        })
    }
}

fn range_threshold(bytes: usize) -> Duration {
    let extra_bytes = bytes.saturating_sub(65_536) as u128;
    let p95_us = 7_048 + (1_814 * extra_bytes).div_ceil(1_048_576);
    Duration::from_micros((2 * p95_us).min(u64::MAX as u128) as u64)
}

pub fn app_started() {
    APP_STARTED.get_or_init(Instant::now);
}

pub fn record(operation: Operation, elapsed: Duration) {
    record_with_budget(operation, elapsed, operation.threshold(), 0);
}

fn record_with_budget(operation: Operation, elapsed: Duration, budget: Duration, bytes: usize) {
    let elapsed_us = elapsed.as_micros().min(u64::MAX as u128) as u64;
    let budget_us = budget.as_micros().min(u64::MAX as u128) as u64;
    let bytes = bytes as u64;
    let operation = operation.code();
    if elapsed_us > budget_us {
        tracing::event!(name: "performance budget exceeded", target: "app_lib::diagnostics::budget", tracing::Level::WARN, operation, elapsed_us, budget_us, bytes, budget_breach = true);
    } else {
        tracing::event!(name: "operation completed", target: "app_lib::diagnostics::budget", tracing::Level::DEBUG, operation, elapsed_us, budget_us, bytes);
    }
}

pub struct BudgetGuard {
    operation: Operation,
    started: Instant,
    bytes: usize,
}

impl BudgetGuard {
    pub fn start(operation: Operation) -> Self {
        tracing::event!(name: "operation started", target: "app_lib::diagnostics::budget", tracing::Level::TRACE, operation = operation.code());
        Self {
            operation,
            started: Instant::now(),
            bytes: 0,
        }
    }

    pub fn set_bytes(&mut self, bytes: usize) {
        self.bytes = bytes;
    }
}

impl Drop for BudgetGuard {
    fn drop(&mut self) {
        let budget = if matches!(self.operation, Operation::AttachmentRange) {
            range_threshold(self.bytes)
        } else {
            self.operation.threshold()
        };
        record_with_budget(self.operation, self.started.elapsed(), budget, self.bytes);
    }
}

#[tauri::command]
pub fn record_frontend_timing(operation: Operation, elapsed_ms: f64) -> Result<(), String> {
    if matches!(operation, Operation::AttachmentRange)
        || !elapsed_ms.is_finite()
        || !(0.0..=3_600_000.0).contains(&elapsed_ms)
    {
        return Err("Invalid frontend timing".into());
    }
    let elapsed = if matches!(operation, Operation::DashboardPaint) {
        if DASHBOARD_RECORDED.swap(true, Ordering::AcqRel) {
            return Ok(());
        }
        APP_STARTED.get_or_init(Instant::now).elapsed()
    } else {
        Duration::from_secs_f64(elapsed_ms / 1000.0)
    };
    record(operation, elapsed);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn range_budget_scales_with_actual_bytes_and_cannot_overflow() {
        assert_eq!(range_threshold(0), Duration::from_micros(14_096));
        assert_eq!(range_threshold(65_536), Duration::from_micros(14_096));
        assert_eq!(range_threshold(262_144), Duration::from_micros(14_778));
        assert_eq!(range_threshold(1_048_576), Duration::from_micros(17_498));
        assert_eq!(range_threshold(2_097_152), Duration::from_micros(21_126));
        assert!(range_threshold(usize::MAX) >= range_threshold(2_097_152));
    }

    #[test]
    fn large_range_within_its_size_scaled_budget_stays_in_ram() {
        let dir = tempfile::tempdir().unwrap();
        let (subscriber, recorder) = super::super::recorder_tests::pipeline(dir.path());
        tracing::subscriber::with_default(subscriber, || {
            let mut guard = BudgetGuard::start(Operation::AttachmentRange);
            guard.set_bytes(3 * 1024 * 1024);
            let elapsed = range_threshold(guard.bytes) - Duration::from_millis(2);
            assert!(elapsed > Operation::AttachmentRange.threshold());
            guard.started = Instant::now() - elapsed;
            drop(guard);
        });
        assert!(!dir.path().join("flight.log").exists());
        let text = recorder.lock().unwrap().buffered_text();
        assert!(text.contains("operation completed operation=attachment_range"));
        assert!(text.contains("bytes=3145728"));
    }

    #[test]
    fn large_range_over_its_size_scaled_budget_warns_once() {
        let dir = tempfile::tempdir().unwrap();
        let (subscriber, _) = super::super::recorder_tests::pipeline(dir.path());
        tracing::subscriber::with_default(subscriber, || {
            let mut guard = BudgetGuard::start(Operation::AttachmentRange);
            guard.set_bytes(3 * 1024 * 1024);
            guard.started =
                Instant::now() - range_threshold(guard.bytes) - Duration::from_millis(1);
            drop(guard);
        });
        let text = std::fs::read_to_string(dir.path().join("flight.log")).unwrap();
        assert_eq!(text.matches("performance budget exceeded").count(), 1);
        assert!(text.contains("bytes=3145728 budget_breach=true"));
    }
}
