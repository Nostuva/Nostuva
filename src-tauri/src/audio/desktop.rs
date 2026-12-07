use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use tauri::AppHandle;
use zeroize::Zeroizing;

use super::encoder::OpusOggEncoder;
use super::resample::{to_mono_48k, TARGET_SAMPLE_RATE};
use super::session::{Reading, RecordedFile, RecordedOutput, Recorder, RecordingSink};
use super::source::{self, AudioFormat, FrameReceiver, MicCaptureHandle, PcmFrame};

pub use source::list_input_devices;

pub struct DesktopRecorder {
    sink: RecordingSink,
    title: Option<String>,
    format: AudioFormat,
    frame_rx: FrameReceiver,
    frames: Vec<PcmFrame>,
    captured_samples: u64,
    paused: Arc<AtomicBool>,
    capture: Option<MicCaptureHandle>,
}

pub fn start(
    _app: &AppHandle,
    device_id: Option<String>,
    sink: RecordingSink,
    title: Option<String>,
) -> Result<Box<dyn Recorder>, String> {
    let devices = list_input_devices().unwrap_or_default();
    if devices.is_empty() {
        return Err("No microphone found. Connect one and try again.".to_string());
    }
    let device_name = device_id.and_then(|id| {
        devices
            .into_iter()
            .find(|(candidate, _)| candidate == &id)
            .map(|(_, name)| name)
    });
    let (frame_tx, frame_rx) = FrameReceiver::channel();
    let paused = Arc::new(AtomicBool::new(false));
    let (format, capture) = MicCaptureHandle::start(device_name, frame_tx, paused.clone())?;
    Ok(Box::new(DesktopRecorder {
        sink,
        title,
        format,
        frame_rx,
        frames: Vec::new(),
        captured_samples: 0,
        paused,
        capture: Some(capture),
    }))
}

fn peak_of(frames: &[PcmFrame]) -> f32 {
    let loudest = frames
        .iter()
        .flat_map(|frame| frame.samples.iter())
        .map(|sample| sample.unsigned_abs())
        .max()
        .unwrap_or(0);
    loudest as f32 / 32768.0
}

impl DesktopRecorder {
    fn elapsed_ms(&self) -> i64 {
        let per_second = self.format.sample_rate as u64 * self.format.channels.max(1) as u64;
        (self.captured_samples * 1000 / per_second.max(1)) as i64
    }

    fn drain(&mut self) -> f32 {
        let fresh = self.frame_rx.drain();
        self.captured_samples += fresh
            .iter()
            .map(|frame| frame.samples.len() as u64)
            .sum::<u64>();
        let peak = peak_of(&fresh);
        self.frames.extend(fresh);
        peak
    }

    fn stop_capture(&mut self) {
        if let Some(capture) = self.capture.take() {
            capture.stop();
        }
    }
}

impl Recorder for DesktopRecorder {
    fn pause(&mut self) -> Result<(), String> {
        self.paused.store(true, Ordering::Release);
        Ok(())
    }

    fn resume(&mut self) -> Result<(), String> {
        self.paused.store(false, Ordering::Release);
        Ok(())
    }

    fn read(&mut self) -> Result<Reading, String> {
        let peak = self.drain();
        Ok(Reading {
            peak,
            elapsed_ms: self.elapsed_ms(),
        })
    }

    fn finish(mut self: Box<Self>) -> Result<RecordedFile, String> {
        self.stop_capture();
        self.drain();

        let interleaved: Vec<i16> = self
            .frames
            .iter()
            .flat_map(|frame| frame.samples.iter().copied())
            .collect();
        let mono = to_mono_48k(&interleaved, self.format.channels, self.format.sample_rate);
        let duration_ms = (mono.len() as u64 * 1000 / TARGET_SAMPLE_RATE as u64) as i64;

        let frame = PcmFrame {
            samples: mono,
            channels: 1,
            sample_rate: TARGET_SAMPLE_RATE,
        };
        let output = match &self.sink {
            RecordingSink::File(path) => {
                let mut encoder = OpusOggEncoder::create(
                    path,
                    1,
                    TARGET_SAMPLE_RATE,
                    self.title.as_deref(),
                    Some("Nostuva"),
                )?;
                encoder.encode_frames(&[frame])?;
                encoder.finalize()?;
                RecordedOutput::File(path.clone())
            }
            RecordingSink::Memory => {
                let mut encoder =
                    OpusOggEncoder::with_writer(Vec::new(), 1, TARGET_SAMPLE_RATE, None, None)?;
                encoder.encode_frames(&[frame])?;
                RecordedOutput::Memory(Zeroizing::new(encoder.finish_stream()?))
            }
        };

        Ok(RecordedFile {
            output,
            duration_ms,
            sample_rate: TARGET_SAMPLE_RATE,
            channels: 1,
        })
    }

    fn cancel(mut self: Box<Self>) {
        self.stop_capture();
        if let RecordingSink::File(path) = &self.sink {
            let _ = std::fs::remove_file(path);
        }
    }
}
