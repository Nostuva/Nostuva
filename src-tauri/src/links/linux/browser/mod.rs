mod session;
mod storage;

use std::future::Future;
use std::sync::Arc;

use tauri::{AppHandle, Manager};
use tokio::sync::oneshot;

use crate::links::browser::{
    BrowserAdapter, BrowserCapabilities, BrowserError, BrowserNetworkScope, BrowserObserver,
    BrowserPageState, BrowserPairOutput, BrowserPairRequest, BrowserProfileKey, BrowserSessionKey,
    BrowserSessionRequest, BrowserSiteInventory, NativeBrowserSite, NativeSiteTarget,
    SavedLocalHttpSupport, BROWSER_DIRECTORY,
};
use crate::links::capture::CaptureCancellation;

use super::{CancelOnDrop, LinuxCaptureAdapter};

async fn on_main<T, F, R>(app: &AppHandle, action: F) -> Result<T, BrowserError>
where
    T: Send + 'static,
    F: FnOnce() -> R + Send + 'static,
    R: Future<Output = Result<T, BrowserError>> + 'static,
{
    let (send, receive) = oneshot::channel();
    app.run_on_main_thread(move || {
        gtk::glib::MainContext::default().spawn_local(async move {
            let _ = send.send(action().await);
        });
    })
    .map_err(|_| BrowserError::NativeFailure)?;
    receive.await.map_err(|_| BrowserError::CleanupFailed)?
}

fn profiles(app: &AppHandle) -> Result<std::path::PathBuf, BrowserError> {
    Ok(app
        .path()
        .app_local_data_dir()
        .map_err(|_| BrowserError::NativeFailure)?
        .join(BROWSER_DIRECTORY)
        .join("profiles"))
}

#[async_trait::async_trait]
impl BrowserAdapter for LinuxCaptureAdapter {
    fn capabilities(&self) -> BrowserCapabilities {
        BrowserCapabilities {
            prepared_screenshots: self.supported,
            kept_profile: self.supported,
            memory_only: self.supported,
            site_inventory: if self.supported {
                BrowserSiteInventory::CookieSites
            } else {
                BrowserSiteInventory::Unavailable
            },
            saved_local_http: SavedLocalHttpSupport::Unavailable,
        }
    }

    async fn begin(
        &self,
        app: AppHandle,
        request: BrowserSessionRequest,
        cancellation: CaptureCancellation,
        observer: Arc<dyn BrowserObserver>,
    ) -> Result<(), BrowserError> {
        if !self.supported || request.network_scope() != BrowserNetworkScope::PublicOnly {
            return Err(BrowserError::Unsupported);
        }
        let profiles = profiles(&app)?;
        let filters = app
            .path()
            .app_cache_dir()
            .map_err(|_| BrowserError::NativeFailure)?
            .join("link-capture-public-filter");
        let mut cancel_on_drop = CancelOnDrop(Some(cancellation.clone()));
        let native_app = app.clone();
        let result = on_main(&app, move || {
            session::begin(
                native_app,
                request,
                cancellation,
                observer,
                profiles,
                filters,
            )
        })
        .await;
        cancel_on_drop.0 = None;
        result
    }

    async fn capture_pair(
        &self,
        app: AppHandle,
        request: BrowserPairRequest,
        cancellation: CaptureCancellation,
    ) -> Result<BrowserPairOutput, BrowserError> {
        let mut cancel_on_drop = CancelOnDrop(Some(cancellation.clone()));
        let result = on_main(&app, move || session::capture_pair(request, cancellation)).await;
        cancel_on_drop.0 = None;
        result
    }

    async fn close(&self, app: AppHandle, key: BrowserSessionKey) -> Result<(), BrowserError> {
        on_main(&app, move || session::close(key)).await
    }

    async fn pause(&self, app: AppHandle, key: BrowserSessionKey) -> Result<(), BrowserError> {
        on_main(&app, move || session::pause(key)).await
    }

    async fn resume(
        &self,
        app: AppHandle,
        key: BrowserSessionKey,
    ) -> Result<BrowserPageState, BrowserError> {
        on_main(&app, move || session::resume(key)).await
    }

    async fn list_sites(
        &self,
        app: AppHandle,
        profile: BrowserProfileKey,
    ) -> Result<Vec<NativeBrowserSite>, BrowserError> {
        if !self.supported {
            return Err(BrowserError::Unsupported);
        }
        let profiles = profiles(&app)?;
        on_main(&app, move || async move {
            storage::kept(&profiles, &profile)?.list_sites().await
        })
        .await
    }

    async fn delete_site(
        &self,
        app: AppHandle,
        profile: BrowserProfileKey,
        target: NativeSiteTarget,
    ) -> Result<(), BrowserError> {
        if !self.supported {
            return Err(BrowserError::Unsupported);
        }
        let profiles = profiles(&app)?;
        on_main(&app, move || async move {
            session::require_closed()?;
            storage::kept(&profiles, &profile)?
                .delete_site(target)
                .await
        })
        .await
    }

    async fn delete_all(
        &self,
        app: AppHandle,
        profile: BrowserProfileKey,
    ) -> Result<(), BrowserError> {
        if !self.supported {
            return Err(BrowserError::Unsupported);
        }
        let profiles = profiles(&app)?;
        on_main(&app, move || async move {
            session::require_closed()?;
            storage::kept(&profiles, &profile)?.delete_all().await
        })
        .await
    }
}
