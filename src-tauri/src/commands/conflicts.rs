use tauri::{AppHandle, Emitter, Manager};

use super::spaces::protect::command::{dirs_for, local_device_id};
use crate::db;
use crate::sync::resolution::{
    list_plain, preview_plain, resolve_plain, Choice, ConflictEntry, ConflictPreview, Outcome, Pick,
};
use crate::vault_conflicts::{list_protected, preview_protected};
use crate::vault_session::{SessionEpoch, SESSIONS};
use crate::vault_write::{resolve_protected, WriteContext};
use crate::vectors::VectorIndex;

fn readable(error: impl std::fmt::Display) -> String {
    log::warn!("[conflicts] {error}");
    error.to_string()
}

#[tauri::command]
pub async fn list_sync_conflicts(app: AppHandle) -> Result<Vec<ConflictEntry>, String> {
    let pool = db::get_pool(&app)?;
    let device = local_device_id(&pool).await?;
    let mut entries = list_plain(&pool, &device).await.map_err(readable)?;
    entries.extend(
        list_protected(&pool, &SESSIONS, &device)
            .await
            .map_err(readable)?,
    );
    Ok(entries)
}

#[tauri::command(rename_all = "camelCase")]
pub async fn preview_sync_conflict(
    app: AppHandle,
    conflict_id: String,
    space_id: Option<String>,
    epoch: Option<u64>,
) -> Result<ConflictPreview, String> {
    let pool = db::get_pool(&app)?;
    let device = local_device_id(&pool).await?;
    match space_id {
        Some(space_id) => preview_protected(
            &pool,
            &dirs_for(&app)?.attachments,
            &SESSIONS,
            &device,
            &space_id,
            epoch.map(SessionEpoch),
            &conflict_id,
        )
        .await
        .map_err(readable),
        None => preview_plain(&pool, &device, &conflict_id)
            .await
            .map_err(readable),
    }
}

#[tauri::command(rename_all = "camelCase")]
pub async fn resolve_sync_conflict(
    app: AppHandle,
    conflict_id: String,
    expected_local_version_id: String,
    expected_remote_version_id: String,
    choice: Choice,
    space_id: Option<String>,
    epoch: Option<u64>,
) -> Result<Outcome, String> {
    let pool = db::get_pool(&app)?;
    let device = local_device_id(&pool).await?;
    let pick = Pick {
        conflict_id: &conflict_id,
        expected_local: &expected_local_version_id,
        expected_remote: &expected_remote_version_id,
        choice,
    };
    let outcome = match space_id {
        Some(space_id) => {
            let dirs = dirs_for(&app)?;
            let context = WriteContext {
                pool: &pool,
                dirs: &dirs,
                device: &device,
            };
            resolve_protected(
                &context,
                &SESSIONS,
                &space_id,
                epoch.map(SessionEpoch),
                pick,
            )
            .await
        }
        None => resolve_plain(&pool, &device, pick).await,
    }
    .map_err(readable)?;
    if let Outcome::Resolved { resolution } = &outcome {
        forget_deleted_memory(&app, resolution.deleted_memory, &resolution.memory_id);
        crate::scheduler::sync_os_alarms(&app).await;
        let _ = app.emit("sync:applied", ());
    }
    Ok(outcome)
}

fn forget_deleted_memory(app: &AppHandle, deleted: bool, memory_id: &str) {
    if !deleted {
        return;
    }
    if let Some(vectors) = app.try_state::<VectorIndex>() {
        if let Err(error) = vectors.remove_memory(memory_id) {
            log::warn!("Could not drop {memory_id} from the search index: {error}");
        }
    }
}
