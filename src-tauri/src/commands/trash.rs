use tauri::{AppHandle, Manager};

use crate::db;
use crate::trash::{
    self, Clock, DeleteReport, RestoreReport, Selection, SystemClock, TrashEnv, TrashedMemory,
};
use crate::vectors::VectorIndex;

#[tauri::command]
pub async fn trash_memories(app: AppHandle, ids: Vec<String>) -> Result<usize, String> {
    let pool = db::get_pool(&app)?;
    let vectors = app.state::<VectorIndex>();
    let trashed = trash::trash_memories(&pool, &ids, SystemClock.now_ms()).await?;
    for id in &ids {
        vectors.remove_memory(id)?;
    }
    crate::scheduler::sync_os_alarms(&app).await;
    Ok(trashed)
}

#[tauri::command]
pub async fn restore_memories(app: AppHandle, ids: Vec<String>) -> Result<RestoreReport, String> {
    let pool = db::get_pool(&app)?;
    let vectors = app.state::<VectorIndex>();
    let report = trash::restore_memories(&pool, &vectors, &ids, SystemClock.now_ms()).await?;
    crate::scheduler::sync_os_alarms(&app).await;
    Ok(report)
}

#[tauri::command]
pub async fn delete_memories_permanently(
    app: AppHandle,
    ids: Vec<String>,
) -> Result<DeleteReport, String> {
    delete_with_app(&app, Selection::Ids(&ids)).await
}

#[tauri::command]
pub async fn empty_trash(app: AppHandle) -> Result<DeleteReport, String> {
    delete_with_app(&app, Selection::AllTrashed).await
}

#[tauri::command]
pub async fn list_trash(app: AppHandle) -> Result<Vec<TrashedMemory>, String> {
    let pool = db::get_pool(&app)?;
    trash::list_trash(&pool).await
}

#[tauri::command]
pub async fn trash_count(app: AppHandle) -> Result<i64, String> {
    let pool = db::get_pool(&app)?;
    trash::trash_count(&pool).await
}

async fn delete_with_app(
    app: &AppHandle,
    selection: Selection<'_>,
) -> Result<DeleteReport, String> {
    let pool = db::get_pool(app)?;
    let attachments_dir = db::get_attachments_dir(app)?;
    let vectors = app.state::<VectorIndex>();
    let env = TrashEnv {
        pool: &pool,
        attachments_dir: &attachments_dir,
        vectors: &vectors,
    };
    let report = trash::delete_permanently(&env, selection).await?;
    crate::scheduler::sync_os_alarms(app).await;
    Ok(report)
}
