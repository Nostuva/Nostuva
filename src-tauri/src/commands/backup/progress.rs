use serde::Serialize;
use std::io::{self, Read};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

pub const CANCELLED: &str = "Backup cancelled";
const EVENT_INTERVAL: Duration = Duration::from_millis(120);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Snapshot,
    Checking,
    Packing,
    Verifying,
    Matching,
    Encrypting,
    Saving,
}

impl Stage {
    fn label(self) -> &'static str {
        match self {
            Stage::Snapshot => "snapshot",
            Stage::Checking => "checking",
            Stage::Packing => "packing",
            Stage::Verifying => "verifying",
            Stage::Matching => "matching",
            Stage::Encrypting => "encrypting",
            Stage::Saving => "saving",
        }
    }
}

#[derive(Clone, Serialize)]
pub struct Progress {
    pub stage: Stage,
    pub done: u64,
    pub total: u64,
}

pub trait Report: Send + Sync {
    fn report(&self, stage: Stage, done: u64, total: u64) -> Result<(), String>;
}

pub struct Silent;

impl Report for Silent {
    fn report(&self, _: Stage, _: u64, _: u64) -> Result<(), String> {
        Ok(())
    }
}

#[derive(Default)]
pub struct ExportControl {
    cancel: AtomicBool,
    running: AtomicBool,
}

impl ExportControl {
    pub fn begin(&self) -> Result<(), String> {
        if self.running.swap(true, Ordering::SeqCst) {
            return Err("A backup is already being prepared".to_string());
        }
        self.cancel.store(false, Ordering::SeqCst);
        Ok(())
    }

    pub fn finish(&self) {
        self.running.store(false, Ordering::SeqCst);
    }

    pub fn request_cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }
}

pub struct EventReport {
    app: AppHandle,
    control: Arc<ExportControl>,
    cancellable: bool,
    last: Mutex<(Stage, Instant, Instant)>,
}

impl EventReport {
    pub fn new(app: AppHandle, control: Arc<ExportControl>, cancellable: bool) -> Self {
        let now = Instant::now();
        Self {
            app,
            control,
            cancellable,
            last: Mutex::new((Stage::Snapshot, now, now)),
        }
    }
}

impl Report for EventReport {
    fn report(&self, stage: Stage, done: u64, total: u64) -> Result<(), String> {
        if self.cancellable && self.control.cancelled() {
            return Err(CANCELLED.to_string());
        }
        let now = Instant::now();
        let mut last = self.last.lock().map_err(|e| e.to_string())?;
        let (previous, stage_started, emitted) = *last;
        let changed = previous != stage;
        if changed {
            log::info!(
                "backup stage {} took {} ms",
                previous.label(),
                now.duration_since(stage_started).as_millis()
            );
        }
        let finished = total > 0 && done >= total;
        if changed || finished || now.duration_since(emitted) >= EVENT_INTERVAL {
            let _ = self.app.emit("backup:progress", Progress { stage, done, total });
            *last = (stage, if changed { now } else { stage_started }, now);
        }
        Ok(())
    }
}

pub struct Counting<R> {
    inner: R,
    report: Arc<dyn Report>,
    stage: Stage,
    done: u64,
    total: u64,
}

impl<R: Read> Counting<R> {
    pub fn new(inner: R, report: Arc<dyn Report>, stage: Stage, total: u64) -> Self {
        Self::offset(inner, report, stage, 0, total)
    }

    pub fn offset(
        inner: R,
        report: Arc<dyn Report>,
        stage: Stage,
        start: u64,
        total: u64,
    ) -> Self {
        Self {
            inner,
            report,
            stage,
            done: start,
            total,
        }
    }
}

impl<R: Read> Read for Counting<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let count = self.inner.read(buffer)?;
        self.done += count as u64;
        self.report
            .report(self.stage, self.done, self.total)
            .map_err(io::Error::other)?;
        Ok(count)
    }
}
