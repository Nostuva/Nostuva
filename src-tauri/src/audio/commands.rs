use std::fs;
use std::path::PathBuf;

use tauri::{AppHandle, Manager};
use uuid::Uuid;

use super::platform;
use super::session::{
    RecordedOutput, RecordingManagedState, RecordingSession, RecordingSink, SealedTarget,
};
use crate::commands::ingest;
use crate::db;
use crate::enrichment;
use crate::structs::{AudioDeviceInfo, JobType, VoiceRecordingResult};

fn recordings_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = db::get_local_data_dir(app)?.join("recordings");
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create recordings dir: {e}"))?;
    Ok(dir)
}

fn fresh_recording_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = recordings_dir(app)?;
    for stale in fs::read_dir(&dir).into_iter().flatten().flatten() {
        let _ = fs::remove_file(stale.path());
    }
    Ok(dir.join(format!("{}.opus", Uuid::new_v4().as_simple())))
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SealedRecording {
    space_id: String,
    epoch: Option<u64>,
}

pub async fn cancel_sealed_recording(app: &AppHandle, space_id: Option<&str>) {
    let state = app.state::<RecordingManagedState>();
    let mut guard = state.session.lock().await;
    let sealed_here = guard
        .as_ref()
        .and_then(|session| session.sealed_space())
        .is_some_and(|sealed| space_id.is_none_or(|id| id == sealed));
    if !sealed_here {
        return;
    }
    if let Some(session) = guard.take() {
        let _ = tauri::async_runtime::spawn_blocking(move || session.cancel()).await;
        log::info!("A protected voice recording ended because its space locked");
    }
}

#[tauri::command]
pub async fn list_audio_input_devices() -> Result<Vec<AudioDeviceInfo>, String> {
    Ok(platform::list_input_devices()?
        .into_iter()
        .map(|(id, name)| AudioDeviceInfo { id, name })
        .collect())
}

#[tauri::command]
pub async fn start_voice_recording(
    app: AppHandle,
    source: String,
    device_id: Option<String>,
    title: Option<String>,
    sealed: Option<SealedRecording>,
) -> Result<(), String> {
    if source != "microphone" {
        return Err(format!("Unsupported recording source: {source}"));
    }

    let state = app.state::<RecordingManagedState>();
    let mut guard = state.session.lock().await;
    if guard.is_some() {
        return Err("A recording session is already active".to_string());
    }

    let target = match sealed {
        Some(sealed) => {
            crate::commands::spaces::vault_commands::require_open_session(
                &sealed.space_id,
                sealed.epoch,
            )?;
            Some(SealedTarget {
                space_id: sealed.space_id,
                epoch: sealed.epoch,
            })
        }
        None => None,
    };
    let title = if target.is_some() { None } else { title };
    let sink = if target.is_some() {
        RecordingSink::Memory
    } else {
        RecordingSink::File(fresh_recording_path(&app)?)
    };
    let recorder = {
        let app = app.clone();
        let title = title.clone();
        tauri::async_runtime::spawn_blocking(move || platform::start(&app, device_id, sink, title))
        .await
        .map_err(|e| format!("Recording start task failed: {e}"))??
    };

    *guard = Some(RecordingSession::start(
        app.clone(),
        recorder,
        &source,
        title,
        target,
    ));
    log::info!("Voice recording started (source={source})");
    Ok(())
}

#[tauri::command]
pub async fn pause_voice_recording(app: AppHandle) -> Result<(), String> {
    let state = app.state::<RecordingManagedState>();
    let guard = state.session.lock().await;
    guard
        .as_ref()
        .ok_or_else(|| "No active recording session".to_string())?
        .pause()
}

#[tauri::command]
pub async fn resume_voice_recording(app: AppHandle) -> Result<(), String> {
    let state = app.state::<RecordingManagedState>();
    let guard = state.session.lock().await;
    guard
        .as_ref()
        .ok_or_else(|| "No active recording session".to_string())?
        .resume()
}

#[tauri::command]
pub async fn stop_voice_recording(app: AppHandle) -> Result<VoiceRecordingResult, String> {
    let state = app.state::<RecordingManagedState>();
    let mut guard = state.session.lock().await;
    let session = guard
        .take()
        .ok_or_else(|| "No active recording session".to_string())?;

    let finished = tauri::async_runtime::spawn_blocking(move || session.finish())
        .await
        .map_err(|e| format!("Recording stop task failed: {e}"))??;
    if finished.sealed.is_some() {
        let duration_ms = finished.file.duration_ms;
        let memory_id =
            crate::commands::spaces::vault_commands::seal_voice_note(&app, finished).await?;
        log::info!("Protected voice note sealed duration_ms={duration_ms}");
        return Ok(VoiceRecordingResult {
            memory_id,
            attachment_id: String::new(),
            duration_ms,
        });
    }
    let RecordedOutput::File(path) = &finished.file.output else {
        return Err("The recording was not written".to_string());
    };
    let path = path.clone();
    let bytes = fs::read(&path).map_err(|e| format!("Failed to read recording file: {e}"))?;

    let pool = db::get_pool(&app)?;
    let saved = ingest::finalize_voice_recording(
        &app,
        &pool,
        &bytes,
        &ingest::VoiceRecordingMeta {
            duration_ms: finished.file.duration_ms,
            sample_rate: finished.file.sample_rate,
            channels: finished.file.channels,
            source: &finished.source_kind,
            waveform: &finished.waveform,
        },
        finished.title,
    )
    .await?;
    let _ = fs::remove_file(&path);

    if enrichment::analysis_enabled() {
        if let Err(e) =
            enrichment::create_jobs(&pool, &saved.memory_id, &[JobType::Transcription]).await
        {
            log::warn!(
                "Failed to queue transcription job for {}: {e}",
                saved.memory_id
            );
        }
    }

    log::info!(
        "Voice recording finalized memory={} duration_ms={} bytes={}",
        saved.memory_id,
        finished.file.duration_ms,
        bytes.len()
    );
    Ok(VoiceRecordingResult {
        memory_id: saved.memory_id,
        attachment_id: saved.attachment_id,
        duration_ms: finished.file.duration_ms,
    })
}

#[tauri::command]
pub async fn cancel_voice_recording(app: AppHandle) -> Result<(), String> {
    let state = app.state::<RecordingManagedState>();
    let mut guard = state.session.lock().await;
    if let Some(session) = guard.take() {
        tauri::async_runtime::spawn_blocking(move || session.cancel())
            .await
            .map_err(|e| format!("Recording cancel task failed: {e}"))?;
        log::info!("Voice recording cancelled");
    }
    Ok(())
}
