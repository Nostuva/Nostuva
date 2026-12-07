use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream};

#[derive(Debug, Clone, Copy)]
pub struct AudioFormat {
    pub sample_rate: u32,
    pub channels: u16,
}

#[derive(Debug, Clone)]
pub struct PcmFrame {
    pub samples: Vec<i16>,
    pub channels: u16,
    pub sample_rate: u32,
}

fn f32_to_i16(sample: f32) -> i16 {
    let clamped = sample.clamp(-1.0, 1.0);
    (clamped * i16::MAX as f32) as i16
}

fn resolve_input_device(
    host: &cpal::Host,
    device_name: &Option<String>,
) -> Result<cpal::Device, String> {
    if let Some(name) = device_name {
        host.input_devices()
            .map_err(|e| format!("Failed to list input devices: {e}"))?
            .find(|d| {
                d.description()
                    .map(|description| description.name() == name)
                    .unwrap_or(false)
            })
            .ok_or_else(|| format!("Input device not found: {name}"))
    } else {
        host.default_input_device()
            .ok_or_else(|| "No default input device available".to_string())
    }
}

fn run_mic_capture(
    device_name: Option<String>,
    sink: Sender<PcmFrame>,
    stop_flag: Arc<Mutex<bool>>,
    paused: Arc<AtomicBool>,
    ready_tx: mpsc::SyncSender<Result<AudioFormat, String>>,
) {
    let host = cpal::default_host();
    let device = match resolve_input_device(&host, &device_name) {
        Ok(device) => device,
        Err(error) => {
            let _ = ready_tx.send(Err(error));
            return;
        }
    };

    let config = match device.default_input_config() {
        Ok(config) => config,
        Err(error) => {
            let _ = ready_tx.send(Err(format!("Failed to get input config: {error}")));
            return;
        }
    };

    let sample_rate = config.sample_rate();
    let channels = config.channels();
    let sample_format = config.sample_format();
    let stop_flag_cb = stop_flag.clone();
    let paused_cb = paused.clone();

    let stream: Stream = match sample_format {
        SampleFormat::F32 => {
            let sink = sink.clone();
            match device.build_input_stream(
                config.into(),
                move |data: &[f32], _| {
                    if paused_cb.load(Ordering::Acquire)
                        || *stop_flag_cb.lock().unwrap_or_else(|e| e.into_inner())
                    {
                        return;
                    }
                    let samples: Vec<i16> = data.iter().map(|&s| f32_to_i16(s)).collect();
                    let _ = sink.send(PcmFrame {
                        samples,
                        channels,
                        sample_rate,
                    });
                },
                |err| log::error!("Mic input stream error: {err}"),
                None,
            ) {
                Ok(stream) => stream,
                Err(error) => {
                    let _ = ready_tx.send(Err(format!("Failed to build input stream: {error}")));
                    return;
                }
            }
        }
        SampleFormat::I16 => {
            let sink = sink.clone();
            match device.build_input_stream(
                config.into(),
                move |data: &[i16], _| {
                    if paused_cb.load(Ordering::Acquire)
                        || *stop_flag_cb.lock().unwrap_or_else(|e| e.into_inner())
                    {
                        return;
                    }
                    let _ = sink.send(PcmFrame {
                        samples: data.to_vec(),
                        channels,
                        sample_rate,
                    });
                },
                |err| log::error!("Mic input stream error: {err}"),
                None,
            ) {
                Ok(stream) => stream,
                Err(error) => {
                    let _ = ready_tx.send(Err(format!("Failed to build input stream: {error}")));
                    return;
                }
            }
        }
        other => {
            let _ = ready_tx.send(Err(format!("Unsupported sample format: {other:?}")));
            return;
        }
    };

    if let Err(error) = stream.play() {
        let _ = ready_tx.send(Err(format!("Failed to start input stream: {error}")));
        return;
    }

    let _ = ready_tx.send(Ok(AudioFormat {
        sample_rate,
        channels,
    }));

    while !*stop_flag.lock().unwrap_or_else(|e| e.into_inner()) {
        thread::sleep(Duration::from_millis(50));
    }

    drop(stream);
}

/// Owns the cpal stream on a dedicated thread so managed state stays Send.
pub struct MicCaptureHandle {
    stop_flag: Arc<Mutex<bool>>,
    join: Option<JoinHandle<()>>,
}

impl MicCaptureHandle {
    pub fn start(
        device_name: Option<String>,
        sink: Sender<PcmFrame>,
        paused: Arc<AtomicBool>,
    ) -> Result<(AudioFormat, Self), String> {
        let stop_flag = Arc::new(Mutex::new(false));
        let stop_flag_thread = stop_flag.clone();
        let (ready_tx, ready_rx) = mpsc::sync_channel(1);

        let join = thread::spawn(move || {
            run_mic_capture(device_name, sink, stop_flag_thread, paused, ready_tx);
        });

        let format = ready_rx
            .recv()
            .map_err(|_| "Mic capture thread exited before reporting format".to_string())??;

        Ok((
            format,
            Self {
                stop_flag,
                join: Some(join),
            },
        ))
    }

    pub fn stop(mut self) {
        if let Ok(mut flag) = self.stop_flag.lock() {
            *flag = true;
        }
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

pub fn list_input_devices() -> Result<Vec<(String, String)>, String> {
    let host = cpal::default_host();
    let devices = host
        .input_devices()
        .map_err(|e| format!("Failed to enumerate input devices: {e}"))?;

    let mut result = Vec::new();
    for (index, device) in devices.enumerate() {
        let name = device
            .description()
            .map(|description| description.name().to_string())
            .unwrap_or_else(|_| format!("Input device {index}"));
        result.push((index.to_string(), name));
    }
    Ok(result)
}

pub struct FrameReceiver {
    rx: Receiver<PcmFrame>,
}

impl FrameReceiver {
    pub fn channel() -> (Sender<PcmFrame>, Self) {
        let (tx, rx) = mpsc::channel();
        (tx, Self { rx })
    }

    pub fn drain(&self) -> Vec<PcmFrame> {
        let mut frames = Vec::new();
        loop {
            match self.rx.try_recv() {
                Ok(frame) => frames.push(frame),
                Err(TryRecvError::Empty) | Err(TryRecvError::Disconnected) => break,
            }
        }
        frames
    }
}
