use sqlx::Row;
use tauri::{AppHandle, Emitter, Manager};

use crate::structs::sync::{DeviceIdentityResponse, LinkedDeviceResponse};
use crate::sync::devices::{self, RemovedDevice};
use crate::sync::engine::SyncEngine;
use crate::sync::keystore::{self, SyncSecretsStatus};
use crate::sync::preferences;
use crate::sync::state::{SyncManagedState, SyncStatusResponse};
use crate::sync::transport::config::{RelayConfig, TransportConfig};
use crate::sync::transport::persisted;
use crate::{db, identity, secrets, sync};

pub(crate) const SECRET_STORE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

pub(crate) async fn within_secret_store_timeout<T: Send + 'static>(
    task: impl std::future::Future<Output = T> + Send + 'static,
) -> Option<T> {
    let blocking =
        tauri::async_runtime::spawn_blocking(move || tauri::async_runtime::block_on(task));
    tokio::time::timeout(SECRET_STORE_TIMEOUT, blocking)
        .await
        .ok()?
        .ok()
}

async fn read_sync_secrets_status(app: &AppHandle) -> Result<SyncSecretsStatus, String> {
    let pool = db::get_pool(app)?;
    let store = match secrets::app_store(app) {
        Ok(store) => store,
        Err(error) => {
            log::warn!("Secret store unavailable: {error}");
            return Ok(SyncSecretsStatus::StoreUnavailable);
        }
    };
    within_secret_store_timeout(async move {
        keystore::sync_secrets_status(&pool, store.as_ref()).await
    })
    .await
    .unwrap_or_else(|| {
        log::warn!("Secret store did not answer in time");
        Ok(SyncSecretsStatus::StoreUnavailable)
    })
}

#[tauri::command]
pub async fn sync_secrets_status(app: AppHandle) -> Result<SyncSecretsStatus, String> {
    read_sync_secrets_status(&app).await
}

#[tauri::command]
pub async fn recover_sync_secrets(app: AppHandle, seed_phrase: String) -> Result<(), String> {
    let pool = db::get_pool(&app)?;
    let store = secrets::app_store(&app)?;
    let outcome = within_secret_store_timeout(async move {
        identity::recovery::recover_sync_secrets(&pool, store.as_ref(), &seed_phrase).await
    })
    .await
    .ok_or("The system keyring didn't answer in time. Unlock it and try again.")?;
    outcome
        .inspect(|_| log::info!("Sync secrets restored from the recovery phrase"))
        .inspect_err(|error| log::warn!("Sync secrets recovery rejected: {error:?}"))
        .map_err(String::from)
}

#[tauri::command]
pub async fn generate_seed_phrase() -> Result<String, String> {
    identity::seed::generate_seed_phrase()
}

#[tauri::command]
pub async fn initialize_device(
    app: AppHandle,
    seed_phrase: String,
    device_name: String,
    joining: Option<bool>,
) -> Result<DeviceIdentityResponse, String> {
    log::info!("Initializing device identity");
    let created = identity::initialize_identity(&app, &seed_phrase, &device_name).await?;
    if joining == Some(true) {
        let pool = db::get_pool(&app)?;
        crate::app_meta::write_meta(&pool, identity::PHRASE_JOIN_PENDING, "1").await?;
        sync::snapshots::expect_duplicate_review(&pool).await?;
    }
    Ok(created)
}

#[tauri::command]
pub async fn phrase_join_pending(app: AppHandle) -> Result<bool, String> {
    let pool = db::get_pool(&app)?;
    Ok(crate::app_meta::read_meta(&pool, identity::PHRASE_JOIN_PENDING)
        .await?
        .is_some())
}

/// The device this one joined with a code, named from pairing, until it first connects.
#[tauri::command]
pub async fn get_inviting_device(
    app: AppHandle,
) -> Result<Option<devices::InvitingDevice>, String> {
    devices::inviting_device(&db::get_pool(&app)?).await
}

/// A device of the account answered, or the person chose to set up anyway.
#[tauri::command]
pub async fn finish_phrase_join(app: AppHandle) -> Result<(), String> {
    sqlx::query("DELETE FROM app_meta WHERE key = $1")
        .bind(identity::PHRASE_JOIN_PENDING)
        .execute(&db::get_pool(&app)?)
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn has_device_identity(app: AppHandle) -> Result<bool, String> {
    identity::has_identity(&app).await
}

#[tauri::command]
pub async fn get_device_info(app: AppHandle) -> Result<Option<DeviceIdentityResponse>, String> {
    identity::get_device_identity(&app).await
}

#[tauri::command]
pub async fn get_linked_devices(app: AppHandle) -> Result<Vec<LinkedDeviceResponse>, String> {
    let pool = db::get_pool(&app)?;

    // Get current device index for comparison
    let current_index: Option<i64> =
        sqlx::query("SELECT device_index FROM device_identity WHERE id = 1")
            .fetch_optional(&pool)
            .await
            .map_err(|e| format!("Failed to query device identity: {e}"))?
            .map(|r| r.get("device_index"));

    let rows = sqlx::query(
        "SELECT device_index, device_name, device_platform, device_pub, last_seen_at, added_at \
         FROM account_devices ORDER BY device_index ASC",
    )
    .fetch_all(&pool)
    .await
    .map_err(|e| format!("Failed to query devices: {e}"))?;

    let devices = rows
        .iter()
        .map(|row| {
            let device_index = row.get::<i64, _>("device_index") as u32;
            let device_pub_bytes: Vec<u8> = row.get("device_pub");
            LinkedDeviceResponse {
                device_index,
                device_name: row.get("device_name"),
                device_platform: row.get("device_platform"),
                device_pub_hex: hex::encode(&device_pub_bytes),
                last_seen_at: row.get("last_seen_at"),
                added_at: row.get("added_at"),
                is_current: current_index == Some(device_index as i64),
            }
        })
        .collect();

    Ok(devices)
}

#[tauri::command]
pub async fn remove_device(app: AppHandle, device_index: u32) -> Result<(), String> {
    let pool = db::get_pool(&app)?;
    let removed = devices::remove_remote_device(&pool, device_index).await?;
    log::info!("Removed device with index {device_index}");
    let device =
        sync::versions::DeviceId::parse(&removed.device_pub_hex).map_err(|e| e.to_string())?;
    let state = app.state::<SyncManagedState>();
    if let Some(engine) = state.engine.lock().await.as_ref() {
        engine.disconnect_device(&device).await;
    }
    let _ = app.emit("sync:devices", ());
    Ok(())
}

#[tauri::command]
pub async fn get_removed_devices(app: AppHandle) -> Result<Vec<RemovedDevice>, String> {
    devices::removed_devices(&db::get_pool(&app)?).await
}

#[tauri::command]
pub async fn allow_removed_device(app: AppHandle, device_pub_hex: String) -> Result<(), String> {
    devices::allow_removed_device(&db::get_pool(&app)?, &device_pub_hex).await?;
    let _ = app.emit("sync:devices", ());
    Ok(())
}

#[tauri::command]
pub async fn start_sync(app: AppHandle) -> Result<(), String> {
    // Verify identity exists before starting sync
    if !identity::has_identity(&app).await? {
        return Err(
            "Sync needs an account on this device. Create one or join with a code first."
                .to_string(),
        );
    }

    let state = app.state::<SyncManagedState>();
    let mut engine_guard = state.engine.lock().await;

    if engine_guard.is_some() {
        return Ok(()); // Already running
    }

    match read_sync_secrets_status(&app).await? {
        SyncSecretsStatus::Ok | SyncSecretsStatus::NoIdentity => {}
        SyncSecretsStatus::NeedsSeed => {
            return Err("Sync needs your recovery phrase to unlock this device's keys.".to_string())
        }
        SyncSecretsStatus::StoreUnavailable => {
            return Err("Sync needs a system keyring, and none is available.".to_string())
        }
    }

    let engine = SyncEngine::start(app.clone()).await?;
    *engine_guard = Some(engine);
    drop(engine_guard);
    preferences::set_enabled(&db::get_pool(&app)?, true).await?;
    log::info!("Sync started");
    Ok(())
}

pub async fn resume_sync_if_enabled(app: &AppHandle) {
    let Ok(pool) = db::get_pool(app) else { return };
    if !preferences::is_enabled(&pool).await {
        return;
    }
    if let Err(error) = start_sync(app.clone()).await {
        log::warn!("Sync was on but could not resume: {error}");
    }
}

const ENGINE_STOP_LIMIT: std::time::Duration = std::time::Duration::from_secs(8);

pub(crate) async fn stop_running_engine(app: &AppHandle) {
    let state = app.state::<SyncManagedState>();
    let running = state.engine.lock().await.take();
    if let Some(engine) = running {
        engine.stop();
        engine.wait_stopped(ENGINE_STOP_LIMIT).await;
        log::info!("Sync stopped");
    }
}

#[tauri::command]
pub async fn stop_sync(app: AppHandle) -> Result<(), String> {
    stop_running_engine(&app).await;
    preferences::set_enabled(&db::get_pool(&app)?, false).await
}

#[tauri::command]
pub async fn get_sync_status(app: AppHandle) -> Result<SyncStatusResponse, String> {
    let state = app.state::<SyncManagedState>();
    let engine_guard = state.engine.lock().await;

    match engine_guard.as_ref() {
        Some(engine) => Ok(engine.status().await),
        None => {
            drop(engine_guard);
            let pool = db::get_pool(&app)?;
            Ok(SyncStatusResponse {
                state: "stopped".to_string(),
                pending_count: crate::sync::engine::count_unsynced_resources(&pool).await?,
                conflict_count: crate::sync::engine::count_open_conflicts(&pool).await?,
                last_synced_at: preferences::load_last_synced_at(&pool).await,
                ..Default::default()
            })
        }
    }
}

#[tauri::command]
pub async fn get_sync_relay(app: AppHandle) -> Result<RelayConfig, String> {
    let pool = db::get_pool(&app)?;
    Ok(persisted::load_stored_config(&pool)
        .await
        .unwrap_or_default()
        .relay)
}

#[tauri::command]
pub async fn set_sync_relay(app: AppHandle, relay: RelayConfig) -> Result<(), String> {
    relay.relay_urls().map_err(|e| e.to_string())?;
    let pool = db::get_pool(&app)?;
    persisted::save_config(&pool, &TransportConfig { relay }).await
}

#[tauri::command]
pub async fn trigger_sync(app: AppHandle) -> Result<(), String> {
    let state = app.state::<SyncManagedState>();
    let engine_guard = state.engine.lock().await;

    match engine_guard.as_ref() {
        Some(engine) => {
            engine.trigger();
            Ok(())
        }
        None => Err("Sync engine is not running".to_string()),
    }
}

fn snapshot_place(app: &AppHandle) -> Result<sync::snapshots::SnapshotPlace, String> {
    Ok(sync::snapshots::SnapshotPlace::beside(
        &db::get_attachments_dir(app)?,
    ))
}

#[tauri::command]
pub async fn list_sync_snapshots(
    app: AppHandle,
) -> Result<Vec<sync::snapshots::SnapshotEntry>, String> {
    let pool = db::get_pool(&app)?;
    sync::snapshots::prune(&pool, &snapshot_place(&app)?, sync::snapshots::now_millis()).await;
    sync::snapshots::list(&pool).await
}

#[tauri::command]
pub async fn delete_sync_snapshots(app: AppHandle) -> Result<usize, String> {
    sync::snapshots::delete_all(&db::get_pool(&app)?, &snapshot_place(&app)?).await
}

/// Stages the safety copy for the next launch, turns sync off and, when asked, removes the
/// device the copy was taken for (in the restored library).
#[tauri::command]
pub async fn restore_sync_snapshot(
    app: AppHandle,
    id: String,
    remove_device: bool,
) -> Result<(), String> {
    if crate::commands::backup::restore::pending_exists(&app)? {
        return Err("A restore is already pending. Close and reopen the app first.".to_string());
    }
    stop_running_engine(&app).await;
    let pool = db::get_pool(&app)?;
    preferences::set_enabled(&pool, false).await?;
    let config = app.path().app_config_dir().map_err(|e| e.to_string())?;
    let staged = sync::snapshots::prepare_restore(
        &pool,
        &snapshot_place(&app)?,
        &id,
        &config,
        remove_device,
    )
    .await?;
    crate::commands::backup::restore::stage(&app, staged.path())?;
    log::info!("Safety copy staged for the next launch");
    Ok(())
}

#[tauri::command]
pub async fn sync_without_safety_copy(
    app: AppHandle,
    device_pub_hex: String,
) -> Result<(), String> {
    let device_pub = hex::decode(&device_pub_hex).map_err(|_| "Unknown device".to_string())?;
    sync::snapshots::skip(&db::get_pool(&app)?, &device_pub).await?;
    if let Some(engine) = app.state::<SyncManagedState>().engine.lock().await.as_ref() {
        if let Ok(device) = <[u8; 32]>::try_from(device_pub.as_slice()) {
            engine.question_answered(&device).await;
        }
        engine.trigger();
    }
    Ok(())
}

#[tauri::command]
pub async fn forget_unpaired_identity(app: AppHandle) -> Result<(), String> {
    stop_running_engine(&app).await;
    identity::forget_unpaired_identity(&db::get_pool(&app)?).await?;
    log::info!("Forgot a phrase join that found no device of its account");
    Ok(())
}

#[tauri::command]
pub async fn list_duplicates(app: AppHandle) -> Result<sync::duplicates::DuplicateReview, String> {
    sync::duplicates::review(&db::get_pool(&app)?).await
}

/// Returns the tags the kept memory gained, so the frontend can run their behaviours.
#[tauri::command]
pub async fn merge_duplicate_memories(
    app: AppHandle,
    keep_id: String,
    other_id: String,
) -> Result<Vec<String>, String> {
    let now = identity::now_millis()?;
    let pool = db::get_pool(&app)?;
    let gained = sync::duplicates::combine_into(&pool, &keep_id, &other_id, now).await?;
    // The merge is committed; reporting a failure here would skip the tag behaviours.
    if let Err(error) = app
        .state::<crate::vectors::VectorIndex>()
        .remove_memory(&other_id)
    {
        log::warn!("Merged a duplicate but couldn't drop it from search: {error}");
    }
    crate::scheduler::sync_os_alarms(&app).await;
    Ok(gained)
}

#[tauri::command]
pub async fn merge_duplicate_spaces(
    app: AppHandle,
    keep_id: String,
    other_id: String,
) -> Result<(), String> {
    sync::duplicates::merge_spaces(&db::get_pool(&app)?, &keep_id, &other_id).await
}

#[tauri::command]
pub async fn finish_duplicate_review(app: AppHandle) -> Result<(), String> {
    sync::duplicates::finish(&db::get_pool(&app)?).await
}
