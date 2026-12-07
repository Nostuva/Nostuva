#[cfg(target_os = "android")]
mod android;
#[cfg(all(debug_assertions, desktop))]
mod debug_override;
pub mod gate;
pub mod http;
pub mod kind;
#[cfg(target_os = "linux")]
mod linux;
pub mod policy;
pub mod preferences;
pub mod transfer;

use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::watch;

use kind::NetworkKind;
use policy::NetworkPolicy;

pub async fn install(app: &AppHandle) {
    let pool = crate::db::get_pool(app).ok();
    let only_on_wifi = match &pool {
        Some(pool) => preferences::only_on_wifi(pool).await,
        None => preferences::default_only_on_wifi(),
    };
    let readings = start_detection().await;
    let supported = readings.is_some();
    let policy = Arc::new(NetworkPolicy::new(only_on_wifi, supported));
    if let Some(readings) = readings {
        policy.set_network(*readings.borrow());
        tauri::async_runtime::spawn(follow(readings, policy.clone()));
    }
    tauri::async_runtime::spawn(announce(app.clone(), policy.subscribe_state()));
    log::debug!(
        "Network policy: only_on_wifi={only_on_wifi}, detection={}, network={:?}",
        if supported { "on" } else { "unavailable" },
        policy.network()
    );
    app.manage(policy);
}

async fn announce(app: AppHandle, mut states: watch::Receiver<policy::NetworkState>) {
    while states.changed().await.is_ok() {
        let state = states.borrow_and_update().clone();
        let _ = app.emit("network:state", state);
    }
}

async fn follow(mut readings: watch::Receiver<NetworkKind>, policy: Arc<NetworkPolicy>) {
    while readings.changed().await.is_ok() {
        let kind = *readings.borrow_and_update();
        log::info!("Network is now {kind:?}");
        policy.set_network(kind);
    }
}

#[cfg(all(debug_assertions, desktop))]
async fn start_detection() -> Option<watch::Receiver<NetworkKind>> {
    if let Some(readings) = debug_override::start() {
        return Some(readings);
    }
    start_platform_detection().await
}

#[cfg(not(all(debug_assertions, desktop)))]
async fn start_detection() -> Option<watch::Receiver<NetworkKind>> {
    start_platform_detection().await
}

#[cfg(target_os = "android")]
async fn start_platform_detection() -> Option<watch::Receiver<NetworkKind>> {
    android::start()
        .inspect_err(|error| log::warn!("Network detection is unavailable: {error}"))
        .ok()
}

#[cfg(target_os = "linux")]
async fn start_platform_detection() -> Option<watch::Receiver<NetworkKind>> {
    linux::start()
        .await
        .inspect_err(|error| log::info!("Network detection is unavailable: {error}"))
        .ok()
}

#[cfg(not(any(target_os = "android", target_os = "linux")))]
async fn start_platform_detection() -> Option<watch::Receiver<NetworkKind>> {
    None
}
