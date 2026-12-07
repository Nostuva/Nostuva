mod download;
mod manifest;

use download::{download_with_retry, partial_progress, sibling, DownloadProgress};
use manifest::{ModelGroup, GROUPS};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::network::policy::NetworkPolicy;
use crate::network::transfer::{Transfer, TransferKind};

#[derive(Default)]
pub struct ModelDownloads {
    operation: tokio::sync::Mutex<()>,
    cancel: tokio::sync::Notify,
    progress: Mutex<Option<DownloadProgress>>,
    error: Mutex<Option<String>>,
}

#[derive(serde::Serialize)]
pub struct ModelDownloadStatus {
    requested: bool,
    active: bool,
    progress: Option<DownloadProgress>,
    error: Option<String>,
}

fn requested_path(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    Ok(app
        .path()
        .app_data_dir()
        .map_err(|error| error.to_string())?
        .join("models/download-requested"))
}

#[tauri::command]
pub async fn get_model_download_state(
    app: AppHandle,
    state: State<'_, ModelDownloads>,
) -> Result<ModelDownloadStatus, String> {
    let progress = match state.progress.lock().unwrap().clone() {
        Some(progress) => Some(progress),
        None => partial_download(&app)?,
    };
    Ok(ModelDownloadStatus {
        requested: requested_path(&app)?.exists(),
        active: state.operation.try_lock().is_err(),
        progress,
        error: state.error.lock().unwrap().clone(),
    })
}

#[derive(Clone, serde::Serialize)]
pub struct ModelFileStatus {
    pub name: String,
    pub present: bool,
    pub size_bytes: Option<u64>,
    pub download_bytes: Option<u64>,
}

#[derive(Clone, serde::Serialize)]
pub struct ModelGroupStatus {
    pub name: String,
    pub files: Vec<ModelFileStatus>,
    pub all_present: bool,
}

fn app_data(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    app.path()
        .app_data_dir()
        .map_err(|e| format!("Failed to resolve app data dir: {}", e))
}

fn group_dir(app: &AppHandle, group: &ModelGroup) -> Result<std::path::PathBuf, String> {
    Ok(app_data(app)?.join(group.directory))
}

pub fn embedding_model_dir(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    group_dir(app, &manifest::EMBEDDING_GROUP)
}

pub fn ocr_model_dir(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    group_dir(app, &manifest::OCR_GROUP)
}

#[cfg(feature = "captions")]
pub fn caption_model_dir(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    group_dir(app, &manifest::CAPTION_GROUP)
}

async fn until_cancelled<T>(
    cancel: &tokio::sync::Notify,
    work: impl std::future::Future<Output = T>,
) -> Option<T> {
    tokio::select! {
        result = work => Some(result),
        _ = cancel.notified() => None,
    }
}

async fn settle_cancellation(
    app: &AppHandle,
    state: &ModelDownloads,
    outcome: Option<Result<(), String>>,
) -> Result<(), String> {
    if let Some(result) = outcome {
        return result;
    }
    *state.progress.lock().unwrap() = None;
    *state.error.lock().unwrap() = None;
    match tokio::fs::remove_file(requested_path(app)?).await {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.to_string()),
    }
    let _ = app.emit("model:download:cancelled", ());
    log::info!("model download cancelled; partial files are kept for the next start");
    Ok(())
}

#[tauri::command]
pub fn cancel_model_download(state: State<'_, ModelDownloads>) {
    state.cancel.notify_waiters();
}

#[tauri::command]
pub async fn ensure_models(
    app: AppHandle,
    state: State<'_, ModelDownloads>,
    policy: State<'_, Arc<NetworkPolicy>>,
) -> Result<(), String> {
    let _operation = state.operation.lock().await;
    let transfer = policy.begin(TransferKind::ModelDownload);
    let outcome = until_cancelled(&state.cancel, run_downloads(&app, &state, &transfer)).await;
    settle_cancellation(&app, &state, outcome).await
}

async fn run_downloads(
    app: &AppHandle,
    state: &ModelDownloads,
    transfer: &Transfer,
) -> Result<(), String> {
    *state.error.lock().unwrap() = None;
    let result = download_models(app, state, transfer).await;
    if let Err(error) = &result {
        *state.error.lock().unwrap() = Some(error.clone());
        let _ = app.emit("model:download:failed", error);
        log::error!("Model download paused: {error}");
    }
    result
}

async fn download_models(
    app: &AppHandle,
    state: &ModelDownloads,
    transfer: &Transfer,
) -> Result<(), String> {
    for group in GROUPS {
        let dir = group_dir(app, group)?;
        tokio::fs::create_dir_all(&dir)
            .await
            .map_err(|e| format!("Failed to create {} dir: {}", group.name, e))?;
    }

    let requested = requested_path(app)?;
    tokio::fs::write(&requested, b"")
        .await
        .map_err(|error| error.to_string())?;
    let client = crate::network::http::client_builder()
        .connect_timeout(std::time::Duration::from_secs(30))
        .read_timeout(std::time::Duration::from_secs(60))
        .build()
        .map_err(|e| format!("Failed to create HTTP client: {}", e))?;

    for group in GROUPS {
        let dir = group_dir(app, group)?;
        for file in group.files {
            download_with_retry(
                &client,
                transfer,
                file.url,
                &dir.join(file.local),
                file.local,
                file.integrity,
                |progress| {
                    *state.progress.lock().unwrap() = Some(progress.clone());
                    let _ = app.emit("model:download:progress", progress);
                },
            )
            .await?;
        }
    }

    tokio::fs::remove_file(requested)
        .await
        .map_err(|error| error.to_string())?;
    *state.progress.lock().unwrap() = None;
    let _ = app.emit("model:download:complete", ());
    log::info!("all model files ready");
    Ok(())
}

fn partial_download(app: &AppHandle) -> Result<Option<DownloadProgress>, String> {
    for group in GROUPS {
        let dir = group_dir(app, group)?;
        if let Some(progress) = group
            .files
            .iter()
            .find_map(|file| partial_progress(&dir.join(file.local), file.local))
        {
            return Ok(Some(progress));
        }
    }
    Ok(None)
}

fn file_status(dir: &std::path::Path, file: &manifest::ModelFile) -> ModelFileStatus {
    let size_bytes = std::fs::metadata(dir.join(file.local))
        .ok()
        .map(|metadata| metadata.len());
    let present = size_bytes.is_some_and(|size| {
        file.integrity
            .map(|integrity| integrity.bytes == size)
            .unwrap_or(true)
    });
    ModelFileStatus {
        name: file.local.to_string(),
        present,
        size_bytes: size_bytes.filter(|_| present),
        download_bytes: file.integrity.map(|integrity| integrity.bytes),
    }
}

/// Return per-file presence and size for all managed model files.
#[tauri::command]
pub async fn get_model_status(app: AppHandle) -> Result<Vec<ModelGroupStatus>, String> {
    GROUPS
        .iter()
        .map(|group| {
            let dir = group_dir(&app, group)?;
            let files: Vec<ModelFileStatus> = group
                .files
                .iter()
                .map(|file| file_status(&dir, file))
                .collect();
            let all_present = files.iter().all(|file| file.present);
            Ok(ModelGroupStatus {
                name: group.name.to_string(),
                files,
                all_present,
            })
        })
        .collect()
}

#[tauri::command]
pub async fn force_redownload_models(
    app: AppHandle,
    state: State<'_, ModelDownloads>,
    policy: State<'_, Arc<NetworkPolicy>>,
) -> Result<(), String> {
    let _operation = state.operation.lock().await;
    let transfer = policy.begin(TransferKind::ModelDownload);
    let outcome = until_cancelled(&state.cancel, redownload(&app, &state, &transfer)).await;
    settle_cancellation(&app, &state, outcome).await
}

async fn redownload(
    app: &AppHandle,
    state: &ModelDownloads,
    transfer: &Transfer,
) -> Result<(), String> {
    transfer.until_allowed().await;
    *state.progress.lock().unwrap() = None;
    for group in GROUPS {
        let dir = group_dir(app, group)?;
        for file in group.files {
            let path = dir.join(file.local);
            for suffix in ["", ".part", ".part.json", ".tmp"] {
                let target = sibling(&path, suffix);
                match tokio::fs::remove_file(target).await {
                    Ok(()) => {}
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                    Err(error) => {
                        return Err(format!("Failed to delete {}{suffix}: {error}", file.local))
                    }
                }
            }
        }
    }

    log::info!("deleted all model files, re-downloading");
    run_downloads(app, state, transfer).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_model_sizes_come_from_the_manifest_without_a_download() {
        let directory = tempfile::tempdir().unwrap();
        for group in GROUPS {
            for file in group.files {
                let status = file_status(directory.path(), file);
                assert!(!status.present);
                assert_eq!(status.size_bytes, None);
                assert_eq!(
                    status.download_bytes,
                    file.integrity.map(|integrity| integrity.bytes)
                );
            }
        }
    }

    #[tokio::test]
    async fn cancel_ends_work_that_never_finishes() {
        let state = ModelDownloads::default();
        let (outcome, ()) = tokio::join!(
            until_cancelled(&state.cancel, std::future::pending::<()>()),
            async {
                tokio::task::yield_now().await;
                state.cancel.notify_waiters();
            }
        );
        assert!(outcome.is_none());
    }

    #[tokio::test]
    async fn finished_work_keeps_its_result_and_a_late_cancel_is_forgotten() {
        let state = ModelDownloads::default();
        let outcome =
            until_cancelled(&state.cancel, async { Err::<(), _>("failed".to_string()) }).await;
        assert_eq!(outcome, Some(Err("failed".to_string())));
        state.cancel.notify_waiters();
        let next = until_cancelled(&state.cancel, async { 7 }).await;
        assert_eq!(next, Some(7));
    }
}
