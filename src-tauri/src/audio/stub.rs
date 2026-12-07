use tauri::AppHandle;
use tokio::sync::Mutex;

use crate::structs::{AudioDeviceInfo, VoiceRecordingResult};

pub struct RecordingManagedState {
    pub session: Mutex<Option<()>>,
}

impl RecordingManagedState {
    pub fn new() -> Self {
        Self {
            session: Mutex::new(None),
        }
    }
}

#[cfg(target_os = "ios")]
const MSG: &str = "Voice recording is not available on iPhone yet.";
#[cfg(not(target_os = "ios"))]
const MSG: &str = "Voice recording is not available on this platform or build.";

#[tauri::command]
pub async fn list_audio_input_devices() -> Result<Vec<AudioDeviceInfo>, String> {
    Err(MSG.to_string())
}

pub async fn cancel_sealed_recording(_app: &AppHandle, _space_id: Option<&str>) {}

#[tauri::command]
pub async fn start_voice_recording(
    _app: AppHandle,
    _source: String,
    _device_id: Option<String>,
    _title: Option<String>,
    _sealed: Option<serde_json::Value>,
) -> Result<(), String> {
    Err(MSG.to_string())
}

#[tauri::command]
pub async fn pause_voice_recording(_app: AppHandle) -> Result<(), String> {
    Err(MSG.to_string())
}

#[tauri::command]
pub async fn resume_voice_recording(_app: AppHandle) -> Result<(), String> {
    Err(MSG.to_string())
}

#[tauri::command]
pub async fn stop_voice_recording(_app: AppHandle) -> Result<VoiceRecordingResult, String> {
    Err(MSG.to_string())
}

#[tauri::command]
pub async fn cancel_voice_recording(_app: AppHandle) -> Result<(), String> {
    Err(MSG.to_string())
}
