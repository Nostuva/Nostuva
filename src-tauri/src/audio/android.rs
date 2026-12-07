use std::io::Read;
use std::path::PathBuf;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use jni::errors::Error as JniError;
use jni::objects::{JClass, JObject, JString};
use jni::JNIEnv;
use tauri::AppHandle;

use super::session::{Reading, RecordedFile, RecordedOutput, Recorder, RecordingSink};
use zeroize::Zeroizing;
use crate::android_jni::{load_app_class, with_env};

const RECORDER_CLASS: &str = "com.nostuva.app.VoiceRecorder";
const SAMPLE_RATE: u32 = 48_000;
const PERMISSION_WAIT: Duration = Duration::from_secs(120);
const PERMISSION_POLL: Duration = Duration::from_millis(100);
const PERMISSION_GRANTED: i32 = 1;
const PERMISSION_DENIED: i32 = 2;

pub const PERMISSION_DENIED_MESSAGE: &str =
    "Microphone access is off. Allow it for Nostuva in Settings to record voice notes.";

fn with_recorder_class<T>(
    f: impl FnOnce(&mut JNIEnv, &JClass, &JObject) -> Result<T, JniError>,
) -> Result<T, String> {
    with_env(|env, context| {
        let class = load_app_class(env, context, RECORDER_CLASS)?;
        f(env, &class, context)
    })
}

fn error_text(env: &mut JNIEnv, value: JObject) -> Result<Option<String>, JniError> {
    if value.is_null() {
        return Ok(None);
    }
    Ok(Some(env.get_string(&JString::from(value))?.into()))
}

fn call_returning_error(method: &str) -> Result<(), String> {
    let error = with_recorder_class(|env, class, _| {
        let value = env
            .call_static_method(class, method, "()Ljava/lang/String;", &[])?
            .l()?;
        error_text(env, value)
    })?;
    error.map_or(Ok(()), Err)
}

fn ensure_microphone_permission() -> Result<(), String> {
    let granted = with_recorder_class(|env, class, context| {
        env.call_static_method(
            class,
            "hasPermission",
            "(Landroid/content/Context;)Z",
            &[context.into()],
        )?
        .z()
    })?;
    if granted {
        return Ok(());
    }

    with_recorder_class(|env, class, context| {
        env.call_static_method(
            class,
            "requestPermission",
            "(Landroid/app/Activity;)V",
            &[context.into()],
        )?;
        Ok(())
    })?;

    let deadline = Instant::now() + PERMISSION_WAIT;
    while Instant::now() < deadline {
        let outcome = with_recorder_class(|env, class, _| {
            env.call_static_method(class, "permissionOutcome", "()I", &[])?
                .i()
        })?;
        match outcome {
            PERMISSION_GRANTED => return Ok(()),
            PERMISSION_DENIED => return Err(PERMISSION_DENIED_MESSAGE.to_string()),
            _ => thread::sleep(PERMISSION_POLL),
        }
    }
    Err("Microphone permission was not answered in time".to_string())
}

pub fn list_input_devices() -> Result<Vec<(String, String)>, String> {
    Ok(vec![("default".to_string(), "Microphone".to_string())])
}

pub fn start(
    _app: &AppHandle,
    _device_id: Option<String>,
    sink: RecordingSink,
    _title: Option<String>,
) -> Result<Box<dyn Recorder>, String> {
    ensure_microphone_permission()?;
    match sink {
        RecordingSink::File(path) => start_to_file(path),
        RecordingSink::Memory => start_to_memory(),
    }
}

fn start_to_memory() -> Result<Box<dyn Recorder>, String> {
    let fd = with_recorder_class(|env, class, context| {
        env.call_static_method(
            class,
            "startToPipe",
            "(Landroid/content/Context;)I",
            &[context.into()],
        )?
        .i()
    })?;
    if fd < 0 {
        return Err("Could not start the microphone".to_string());
    }
    use std::os::fd::FromRawFd;
    // SAFETY: startToPipe detaches the read end of a fresh pipe and hands its ownership to us.
    let mut pipe = unsafe { std::fs::File::from_raw_fd(fd) };
    let reader = thread::spawn(move || {
        let mut bytes = Zeroizing::new(Vec::new());
        pipe.read_to_end(&mut bytes).map(|_| bytes)
    });
    Ok(Box::new(AndroidRecorder {
        output: AndroidOutput::Pipe(reader),
    }))
}

fn start_to_file(temp_path: PathBuf) -> Result<Box<dyn Recorder>, String> {
    let path = temp_path
        .to_str()
        .ok_or_else(|| "Recording path is not valid UTF-8".to_string())?
        .to_string();
    let error = with_recorder_class(|env, class, context| {
        let path = env.new_string(&path)?;
        let value = env
            .call_static_method(
                class,
                "start",
                "(Landroid/content/Context;Ljava/lang/String;)Ljava/lang/String;",
                &[context.into(), (&path).into()],
            )?
            .l()?;
        error_text(env, value)
    })?;
    if let Some(error) = error {
        let _ = std::fs::remove_file(&temp_path);
        return Err(error);
    }
    Ok(Box::new(AndroidRecorder {
        output: AndroidOutput::File(temp_path),
    }))
}

enum AndroidOutput {
    File(PathBuf),
    Pipe(JoinHandle<std::io::Result<Zeroizing<Vec<u8>>>>),
}

struct AndroidRecorder {
    output: AndroidOutput,
}

impl AndroidOutput {
    fn collect(self) -> Result<RecordedOutput, String> {
        match self {
            Self::File(path) => Ok(RecordedOutput::File(path)),
            Self::Pipe(reader) => reader
                .join()
                .map_err(|_| "The recording reader stopped".to_string())?
                .map(RecordedOutput::Memory)
                .map_err(|e| format!("The recording could not be read: {e}")),
        }
    }

    fn discard(self) {
        match self {
            Self::File(path) => {
                let _ = std::fs::remove_file(path);
            }
            Self::Pipe(reader) => {
                let _ = reader.join();
            }
        }
    }
}

fn elapsed_ms() -> Result<i64, String> {
    with_recorder_class(|env, class, _| env.call_static_method(class, "elapsedMs", "()J", &[])?.j())
}

impl Recorder for AndroidRecorder {
    fn pause(&mut self) -> Result<(), String> {
        call_returning_error("pause")
    }

    fn resume(&mut self) -> Result<(), String> {
        call_returning_error("resume")
    }

    fn read(&mut self) -> Result<Reading, String> {
        let peak = with_recorder_class(|env, class, _| {
            env.call_static_method(class, "peak", "()I", &[])?.i()
        })?;
        Ok(Reading {
            peak: (peak as f32 / 32768.0).clamp(0.0, 1.0),
            elapsed_ms: elapsed_ms()?,
        })
    }

    fn finish(self: Box<Self>) -> Result<RecordedFile, String> {
        if let Err(error) = call_returning_error("stop") {
            self.output.discard();
            return Err(error);
        }
        let duration_ms = elapsed_ms()?;
        Ok(RecordedFile {
            duration_ms,
            output: self.output.collect()?,
            sample_rate: SAMPLE_RATE,
            channels: 1,
        })
    }

    fn cancel(self: Box<Self>) {
        let _ = with_recorder_class(|env, class, _| {
            env.call_static_method(class, "cancel", "()V", &[])?;
            Ok(())
        });
        self.output.discard();
    }
}
