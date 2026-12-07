#[cfg(any(target_os = "android", test))]
mod alarm_payload;
#[cfg(target_os = "android")]
pub mod android_alarms;
pub mod commands;
pub mod delivery;
pub mod engine;
pub mod notifications;
pub mod os_alarms;
pub mod recurrence;

use tauri::{AppHandle, Manager};

use crate::db;

pub use engine::{start_scheduler, SchedulerManagedState};
pub use os_alarms::OsAlarms;

pub async fn sync_os_alarms(app: &AppHandle) {
    let Some(alarms) = app.try_state::<OsAlarms>() else {
        return;
    };
    let pool = match db::get_pool(app) {
        Ok(pool) => pool,
        Err(e) => {
            log::warn!("Skipping OS alarm sync: {e}");
            return;
        }
    };
    let attachments_dir = db::get_attachments_dir(app).ok();
    if let Err(e) = alarms
        .reconcile(&pool, attachments_dir.as_deref(), engine::now_millis())
        .await
    {
        log::warn!("OS alarm sync failed: {e}");
    }
}

pub async fn sync_os_alarms_for_new_schedule(app: &AppHandle) {
    sync_os_alarms(app).await;
    if let Some(alarms) = app.try_state::<OsAlarms>() {
        alarms.request_exact_alarms_if_denied();
    }
}
