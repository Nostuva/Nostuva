use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tokio::sync::Mutex as AsyncMutex;

use super::waveform;

pub const LEVEL_EVENT: &str = "voice-recording-level";
const TICK: Duration = Duration::from_millis(40);

pub struct Reading {
    pub peak: f32,
    pub elapsed_ms: i64,
}

pub enum RecordingSink {
    File(PathBuf),
    Memory,
}

pub enum RecordedOutput {
    File(PathBuf),
    Memory(zeroize::Zeroizing<Vec<u8>>),
}

#[derive(Clone)]
pub struct SealedTarget {
    pub space_id: String,
    pub epoch: Option<u64>,
}

pub struct RecordedFile {
    pub output: RecordedOutput,
    pub duration_ms: i64,
    pub sample_rate: u32,
    pub channels: u16,
}

pub trait Recorder: Send {
    fn pause(&mut self) -> Result<(), String>;
    fn resume(&mut self) -> Result<(), String>;
    fn read(&mut self) -> Result<Reading, String>;
    fn finish(self: Box<Self>) -> Result<RecordedFile, String>;
    fn cancel(self: Box<Self>);
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct LevelEvent {
    peak: f32,
    elapsed_ms: i64,
    paused: bool,
}

pub struct FinishedRecording {
    pub file: RecordedFile,
    pub waveform: Vec<u8>,
    pub title: Option<String>,
    pub source_kind: String,
    pub sealed: Option<SealedTarget>,
}

type SharedRecorder = Arc<Mutex<Option<Box<dyn Recorder>>>>;

pub struct RecordingSession {
    recorder: SharedRecorder,
    paused: Arc<AtomicBool>,
    stopping: Arc<AtomicBool>,
    ticker: Option<JoinHandle<Vec<f32>>>,
    title: Option<String>,
    source_kind: String,
    sealed: Option<SealedTarget>,
}

pub struct RecordingManagedState {
    pub session: AsyncMutex<Option<RecordingSession>>,
}

impl RecordingManagedState {
    pub fn new() -> Self {
        Self {
            session: AsyncMutex::new(None),
        }
    }
}

fn lock(recorder: &SharedRecorder) -> std::sync::MutexGuard<'_, Option<Box<dyn Recorder>>> {
    recorder.lock().unwrap_or_else(|e| e.into_inner())
}

fn run_ticker(
    app: AppHandle,
    recorder: SharedRecorder,
    paused: Arc<AtomicBool>,
    stopping: Arc<AtomicBool>,
) -> Vec<f32> {
    let mut peaks = Vec::new();
    while !stopping.load(Ordering::Acquire) {
        thread::sleep(TICK);
        let reading = match lock(&recorder).as_mut() {
            Some(recorder) => recorder.read(),
            None => break,
        };
        let reading = match reading {
            Ok(reading) => reading,
            Err(error) => {
                log::warn!("Voice recording level read failed: {error}");
                continue;
            }
        };
        let is_paused = paused.load(Ordering::Acquire);
        if !is_paused {
            peaks.push(reading.peak);
        }
        let _ = app.emit(
            LEVEL_EVENT,
            LevelEvent {
                peak: if is_paused { 0.0 } else { reading.peak },
                elapsed_ms: reading.elapsed_ms,
                paused: is_paused,
            },
        );
    }
    peaks
}

impl RecordingSession {
    pub fn start(
        app: AppHandle,
        recorder: Box<dyn Recorder>,
        source_kind: &str,
        title: Option<String>,
        sealed: Option<SealedTarget>,
    ) -> Self {
        let recorder: SharedRecorder = Arc::new(Mutex::new(Some(recorder)));
        let paused = Arc::new(AtomicBool::new(false));
        let stopping = Arc::new(AtomicBool::new(false));
        let ticker = {
            let recorder = recorder.clone();
            let paused = paused.clone();
            let stopping = stopping.clone();
            thread::spawn(move || run_ticker(app, recorder, paused, stopping))
        };
        Self {
            recorder,
            paused,
            stopping,
            ticker: Some(ticker),
            title,
            source_kind: source_kind.to_string(),
            sealed,
        }
    }

    pub fn sealed_space(&self) -> Option<&str> {
        self.sealed.as_ref().map(|target| target.space_id.as_str())
    }

    pub fn pause(&self) -> Result<(), String> {
        if self.paused.load(Ordering::Acquire) {
            return Ok(());
        }
        match lock(&self.recorder).as_mut() {
            Some(recorder) => recorder.pause()?,
            None => return Err("No active recording session".to_string()),
        }
        self.paused.store(true, Ordering::Release);
        Ok(())
    }

    pub fn resume(&self) -> Result<(), String> {
        if !self.paused.load(Ordering::Acquire) {
            return Ok(());
        }
        match lock(&self.recorder).as_mut() {
            Some(recorder) => recorder.resume()?,
            None => return Err("No active recording session".to_string()),
        }
        self.paused.store(false, Ordering::Release);
        Ok(())
    }

    fn shutdown(&mut self) -> (Vec<f32>, Option<Box<dyn Recorder>>) {
        self.stopping.store(true, Ordering::Release);
        let peaks = self
            .ticker
            .take()
            .and_then(|ticker| ticker.join().ok())
            .unwrap_or_default();
        (peaks, lock(&self.recorder).take())
    }

    pub fn finish(mut self) -> Result<FinishedRecording, String> {
        let (peaks, recorder) = self.shutdown();
        let recorder = recorder.ok_or_else(|| "No active recording session".to_string())?;
        let file = recorder.finish()?;
        Ok(FinishedRecording {
            file,
            waveform: waveform::summarize(&peaks),
            title: self.title.take(),
            source_kind: self.source_kind.clone(),
            sealed: self.sealed.take(),
        })
    }

    pub fn cancel(mut self) {
        if let (_, Some(recorder)) = self.shutdown() {
            recorder.cancel();
        }
    }
}

impl Drop for RecordingSession {
    fn drop(&mut self) {
        if let (_, Some(recorder)) = self.shutdown() {
            recorder.cancel();
        }
    }
}
