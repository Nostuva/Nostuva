use std::time::{Duration, Instant, SystemTime};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ClockReading {
    steady: Instant,
    wall: SystemTime,
    suspend_elapsed: Option<Duration>,
}

impl ClockReading {
    fn now() -> Self {
        Self {
            steady: Instant::now(),
            wall: SystemTime::now(),
            suspend_elapsed: suspend_elapsed(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct SessionDeadline {
    start: ClockReading,
    budget: Duration,
}

impl SessionDeadline {
    pub fn new(budget: Duration) -> Self {
        Self {
            start: ClockReading::now(),
            budget,
        }
    }
    pub fn observed_at(&self) -> Instant {
        self.start.steady
    }
    pub fn expired_when(&self, observation: Self) -> bool {
        self.remaining_at(observation.start).is_zero()
    }
    pub fn remaining(&self) -> Duration {
        self.remaining_at(ClockReading::now())
    }
    pub fn expired(&self) -> bool {
        self.remaining().is_zero()
    }

    fn remaining_at(&self, now: ClockReading) -> Duration {
        if cfg!(any(
            target_os = "linux",
            target_os = "android",
            target_os = "macos"
        )) && self.start.suspend_elapsed.is_none()
        {
            return Duration::ZERO;
        }
        let (Some(steady), Ok(wall)) = (
            now.steady.checked_duration_since(self.start.steady),
            now.wall.duration_since(self.start.wall),
        ) else {
            return Duration::ZERO;
        };
        let suspend = match (self.start.suspend_elapsed, now.suspend_elapsed) {
            (Some(before), Some(after)) => match after.checked_sub(before) {
                Some(elapsed) => elapsed,
                None => return Duration::ZERO,
            },
            (Some(_), None) => return Duration::ZERO,
            _ => Duration::ZERO,
        };
        self.budget.saturating_sub(steady.max(wall).max(suspend))
    }
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn suspend_elapsed() -> Option<Duration> {
    let mut value = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    if unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut value) } != 0 {
        return None;
    }
    Some(Duration::new(
        value.tv_sec.try_into().ok()?,
        value.tv_nsec.try_into().ok()?,
    ))
}

#[cfg(target_os = "macos")]
fn suspend_elapsed() -> Option<Duration> {
    macos::elapsed()
}

#[cfg(not(any(target_os = "linux", target_os = "android", target_os = "macos")))]
fn suspend_elapsed() -> Option<Duration> {
    None
}

#[cfg(target_os = "macos")]
mod macos {
    use std::time::Duration;

    #[repr(C)]
    struct Timebase {
        numer: u32,
        denom: u32,
    }

    unsafe extern "C" {
        fn mach_timebase_info(info: *mut Timebase) -> i32;
        fn mach_continuous_time() -> u64;
    }

    pub(super) fn elapsed() -> Option<Duration> {
        let mut base = Timebase { numer: 0, denom: 0 };
        if unsafe { mach_timebase_info(&mut base) } != 0 || base.denom == 0 {
            return None;
        }
        let ticks = unsafe { mach_continuous_time() };
        let nanos = u128::from(ticks).checked_mul(u128::from(base.numer))? / u128::from(base.denom);
        Some(Duration::new(
            (nanos / 1_000_000_000).try_into().ok()?,
            (nanos % 1_000_000_000) as u32,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sleep_expires_even_when_steady_and_adjusted_wall_clocks_advance_less() {
        let start = ClockReading {
            steady: Instant::now(),
            wall: SystemTime::UNIX_EPOCH + Duration::from_secs(10_000),
            suspend_elapsed: Some(Duration::from_secs(100)),
        };
        let deadline = SessionDeadline {
            start,
            budget: Duration::from_secs(900),
        };
        let wake = ClockReading {
            steady: start.steady + Duration::from_secs(1),
            wall: start.wall + Duration::from_secs(1),
            suspend_elapsed: Some(Duration::from_secs(1001)),
        };
        assert_eq!(deadline.remaining_at(wake), Duration::ZERO);
    }

    #[test]
    fn backward_clocks_and_lost_suspend_clock_fail_closed() {
        let start = ClockReading {
            steady: Instant::now(),
            wall: SystemTime::UNIX_EPOCH + Duration::from_secs(10_000),
            suspend_elapsed: Some(Duration::from_secs(100)),
        };
        let deadline = SessionDeadline {
            start,
            budget: Duration::from_secs(900),
        };
        for now in [
            ClockReading {
                wall: start.wall - Duration::from_secs(1),
                ..start
            },
            ClockReading {
                suspend_elapsed: Some(Duration::from_secs(99)),
                ..start
            },
            ClockReading {
                suspend_elapsed: None,
                ..start
            },
        ] {
            assert_eq!(deadline.remaining_at(now), Duration::ZERO);
        }
        let normal = ClockReading {
            steady: start.steady + Duration::from_secs(20),
            wall: start.wall + Duration::from_secs(20),
            suspend_elapsed: Some(Duration::from_secs(120)),
        };
        assert_eq!(deadline.remaining_at(normal), Duration::from_secs(880));
    }
}
