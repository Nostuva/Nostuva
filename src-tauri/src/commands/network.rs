use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use tauri::{AppHandle, Manager, State};

use crate::db;
use crate::network::policy::{NetworkPolicy, NetworkState};
use crate::network::preferences;
use crate::network::transfer::{Transfer, TransferKind};

#[derive(Default)]
pub struct HeldTransfers(Mutex<HashMap<TransferKind, Transfer>>);

fn network_policy(app: &AppHandle) -> Result<Arc<NetworkPolicy>, String> {
    app.try_state::<Arc<NetworkPolicy>>()
        .map(|policy| policy.inner().clone())
        .ok_or_else(|| "The network policy is not ready yet".to_string())
}

#[tauri::command]
pub async fn get_network_state(app: AppHandle) -> Result<NetworkState, String> {
    Ok(network_policy(&app)?.state())
}

#[tauri::command]
pub async fn set_only_on_wifi(app: AppHandle, only_on_wifi: bool) -> Result<NetworkState, String> {
    let policy = network_policy(&app)?;
    preferences::set_only_on_wifi(&db::get_pool(&app)?, only_on_wifi).await?;
    policy.set_only_on_wifi(only_on_wifi);
    log::info!(
        "Only on Wi-Fi is now {}",
        if only_on_wifi { "on" } else { "off" }
    );
    Ok(policy.state())
}

#[tauri::command]
pub async fn use_mobile_data_once(app: AppHandle, kind: TransferKind) -> Result<bool, String> {
    let granted = network_policy(&app)?.allow_mobile_data_once(kind);
    log::info!("Use mobile data once for {kind:?}: granted={granted}");
    Ok(granted)
}

#[tauri::command]
pub async fn acquire_transfer(
    app: AppHandle,
    held: State<'_, HeldTransfers>,
    kind: TransferKind,
) -> Result<(), String> {
    let transfer = network_policy(&app)?.begin(kind);
    transfer.until_allowed().await;
    held.0.lock().unwrap().insert(kind, transfer);
    Ok(())
}

#[tauri::command]
pub async fn release_transfer(
    held: State<'_, HeldTransfers>,
    kind: TransferKind,
) -> Result<(), String> {
    held.0.lock().unwrap().remove(&kind);
    Ok(())
}
