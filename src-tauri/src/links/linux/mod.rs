#[cfg(all(feature = "link-capture-native-tests", not(debug_assertions)))]
compile_error!("Native capture fixture exceptions are forbidden in release builds");

mod admission;
mod browser;
mod filter;
mod lifetime;
mod native;
mod policy;

use std::sync::Arc;

use tauri::{AppHandle, Manager};
use tokio::sync::{oneshot, Mutex};

use super::capture::{CaptureAdapter, CaptureCancellation, CaptureOutput, CaptureRequest};

pub fn start(app: AppHandle) {
    lifetime::start(app);
}

pub fn stop() {
    lifetime::stop();
}

pub struct LinuxCaptureAdapter {
    supported: bool,
    gate: Arc<Mutex<()>>,
}

impl LinuxCaptureAdapter {
    pub fn new() -> Self {
        Self {
            supported: gtk::gdk::Display::default().is_some(),
            gate: Arc::new(Mutex::new(())),
        }
    }
}

struct CancelOnDrop(Option<CaptureCancellation>);

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        if let Some(cancellation) = &self.0 {
            cancellation.cancel();
        }
    }
}

#[async_trait::async_trait]
impl CaptureAdapter for LinuxCaptureAdapter {
    fn supported(&self) -> bool {
        self.supported
    }

    async fn capture(
        &self,
        app: AppHandle,
        request: CaptureRequest,
        policy: super::browser::AutomaticCapturePolicy,
        cancellation: CaptureCancellation,
    ) -> Result<CaptureOutput, String> {
        policy.require_public_disposable()?;
        if !self.supported {
            return Err("Linux capture requires a GTK display".into());
        }
        let filter_dir = app
            .path()
            .app_cache_dir()
            .map_err(|_| "Linux capture filter cache is unavailable")?
            .join("link-capture-public-filter");
        let mut cancel_on_drop = CancelOnDrop(Some(cancellation.clone()));
        let gate = self.gate.clone();
        let worker = tauri::async_runtime::spawn(async move {
            let _gate = gate.lock_owned().await;
            cancellation.check()?;
            let (send, receive) = oneshot::channel();
            app.run_on_main_thread(move || {
                gtk::glib::MainContext::default().spawn_local(async move {
                    let result = native::capture_pair(request, cancellation, filter_dir).await;
                    let _ = send.send(result);
                });
            })
            .map_err(|_| "Linux capture could not enter the GTK main thread")?;
            receive
                .await
                .map_err(|_| "Linux capture stopped before cleanup completed")?
        });
        let result = worker.await.map_err(|_| "Linux capture task failed")?;
        cancel_on_drop.0 = None;
        result
    }
}
