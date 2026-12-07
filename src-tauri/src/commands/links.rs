use tauri::{AppHandle, Manager};

use crate::db;
use crate::links::{
    model::{CreateLinkInput, LinkMemory, UpdateLinkInput},
    store,
};

#[tauri::command]
pub async fn create_link_memory(
    app: AppHandle,
    input: CreateLinkInput,
) -> Result<LinkMemory, String> {
    let result = store::create(&db::get_pool(&app)?, input).await?;
    wake_changed(&app, &result.memory_id);
    Ok(result)
}

#[tauri::command]
pub async fn get_link_memory(app: AppHandle, memory_id: String) -> Result<LinkMemory, String> {
    store::get(&db::get_pool(&app)?, &memory_id).await
}

#[tauri::command]
pub async fn update_link_memory(
    app: AppHandle,
    input: UpdateLinkInput,
) -> Result<LinkMemory, String> {
    let result = store::update(&db::get_pool(&app)?, input).await?;
    wake_changed(&app, &result.memory_id);
    Ok(result)
}

#[tauri::command]
pub async fn request_link_capture(app: AppHandle, memory_id: String) -> Result<LinkMemory, String> {
    let result = store::request_capture(&db::get_pool(&app)?, &memory_id).await?;
    wake_changed(&app, &memory_id);
    Ok(result)
}

#[tauri::command]
pub async fn get_link_fetching_enabled(app: AppHandle) -> Result<bool, String> {
    crate::links::settings::enabled(&db::get_pool(&app)?).await
}

#[tauri::command]
pub async fn set_link_fetching_enabled(app: AppHandle, enabled: bool) -> Result<(), String> {
    let runner = app.state::<crate::links::worker::LinkCaptureRunner>();
    if !enabled {
        runner.set_enabled(false);
    }
    let pool = db::get_pool(&app)?;
    let ids = match crate::links::settings::set_enabled(&pool, enabled).await {
        Ok(ids) => ids,
        Err(error) => {
            runner.set_enabled(
                crate::links::settings::enabled(&pool)
                    .await
                    .unwrap_or(false),
            );
            return Err(error);
        }
    };
    runner.set_enabled(enabled);
    for id in ids {
        wake_changed(&app, &id);
    }
    Ok(())
}

#[tauri::command]
pub fn set_link_capture_context(app: AppHandle, online: bool, foreground: bool) {
    app.state::<crate::links::worker::LinkCaptureRunner>()
        .set_context(online, foreground);
}

#[tauri::command]
pub fn protected_link_capabilities() -> crate::links::protected::ProtectedLinkCapabilities {
    crate::links::protected::capabilities()
}

#[tauri::command]
pub async fn capture_protected_link(
    app: AppHandle,
    space_id: String,
    memory_id: String,
    epoch: u64,
) -> Result<crate::links::protected::CaptureResult, crate::links::protected::CaptureFailure> {
    crate::links::protected::capture(app, space_id, memory_id, epoch).await
}

fn wake_changed(app: &AppHandle, memory_id: &str) {
    crate::links::worker::changed(app, memory_id);
    app.state::<crate::links::worker::LinkCaptureRunner>()
        .wake();
}
