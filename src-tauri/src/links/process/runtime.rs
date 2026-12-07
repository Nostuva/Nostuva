use std::path::PathBuf;
use std::sync::Arc;

use sqlx::SqlitePool;
use tauri::AppHandle;

use super::super::browser::AutomaticCapturePolicy;
use super::super::capture::{CaptureAdapter, CaptureCancellation, CaptureOutput, CaptureRequest};
use super::super::queue::PendingJob;

#[async_trait::async_trait]
pub(in crate::links) trait JobRuntime: Sync {
    fn directory(&self) -> Result<PathBuf, String>;
    fn download_dir(&self) -> Result<PathBuf, String>;
    fn capture_supported(&self) -> Option<bool>;
    fn requires_https(&self) -> bool;
    fn changed(&self, memory_id: &str);
    async fn analysis(
        &self,
        pool: &SqlitePool,
        job: &PendingJob,
        screenshots: bool,
    ) -> Result<(), String>;
    async fn promoted(
        &self,
        pool: &SqlitePool,
        memory_id: &str,
        mime_type: &str,
    ) -> Result<(), String>;
    async fn capture(
        &self,
        request: CaptureRequest,
        policy: AutomaticCapturePolicy,
        cancellation: CaptureCancellation,
    ) -> Result<CaptureOutput, String>;
}

pub(super) struct AppRuntime<'a> {
    pub app: &'a AppHandle,
    pub adapter: Option<Arc<dyn CaptureAdapter>>,
}

#[async_trait::async_trait]
impl JobRuntime for AppRuntime<'_> {
    fn directory(&self) -> Result<PathBuf, String> {
        crate::db::get_attachments_dir(self.app)
    }
    fn download_dir(&self) -> Result<PathBuf, String> {
        use tauri::Manager;
        self.app
            .path()
            .app_cache_dir()
            .map(|directory| directory.join("link-downloads"))
            .map_err(|error| error.to_string())
    }
    fn capture_supported(&self) -> Option<bool> {
        self.adapter.as_ref().map(|adapter| adapter.supported())
    }
    fn requires_https(&self) -> bool {
        self.adapter
            .as_ref()
            .is_some_and(|adapter| adapter.requires_https())
    }
    fn changed(&self, memory_id: &str) {
        super::super::worker::changed(self.app, memory_id);
    }
    async fn analysis(
        &self,
        pool: &SqlitePool,
        job: &PendingJob,
        screenshots: bool,
    ) -> Result<(), String> {
        super::analysis(self.app, pool, job, screenshots).await
    }
    async fn promoted(
        &self,
        pool: &SqlitePool,
        memory_id: &str,
        mime_type: &str,
    ) -> Result<(), String> {
        super::promoted_analysis(self.app, pool, memory_id, mime_type).await
    }
    async fn capture(
        &self,
        request: CaptureRequest,
        policy: AutomaticCapturePolicy,
        cancellation: CaptureCancellation,
    ) -> Result<CaptureOutput, String> {
        self.adapter
            .as_ref()
            .ok_or("No native capture adapter")?
            .capture(self.app.clone(), request, policy, cancellation)
            .await
    }
}
