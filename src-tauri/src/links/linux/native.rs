use gtk::glib;
use gtk::prelude::*;
use tokio::sync::{oneshot, watch};
use webkit2gtk::{DownloadExt, SettingsExt, WebContextExt, WebViewExt};
use webkit2gtk::{LoadEvent, SnapshotOptions, SnapshotRegion, WebContext, WebView};
use zeroize::Zeroizing;

use super::super::capture::{
    CaptureCancellation, CaptureOutput, CaptureRequest, CapturedScreenshot,
};
use super::super::model::ScreenshotRole;
use super::admission::NavigationAdmission;
use super::policy::{fail, secure_view, PageState, PendingPolicies};

struct NativeView {
    window: gtk::OffscreenWindow,
    view: WebView,
    state: watch::Sender<PageState>,
    lifetime: CaptureCancellation,
    pending: PendingPolicies,
    closed: bool,
    admission: NavigationAdmission,
}

impl NativeView {
    fn new(
        role: ScreenshotRole,
        url: &str,
        admission: NavigationAdmission,
    ) -> Result<Self, String> {
        let context = WebContext::new_ephemeral();
        if !context.is_ephemeral() {
            return Err("Linux capture requires ephemeral website storage".into());
        }
        context.connect_download_started(|_, download| download.cancel());
        let view = WebView::with_context(&context);
        let Some(settings) = WebViewExt::settings(&view) else {
            view.terminate_web_process();
            return Err("Linux capture settings unavailable".into());
        };
        configure(&settings);
        let window = gtk::OffscreenWindow::new();
        let (width, height) = role.css_size();
        window.set_default_size(width as i32, height as i32);
        window.set_accept_focus(false);
        window.set_focus_on_map(false);
        view.set_size_request(width as i32, height as i32);
        window.add(&view);
        let state = watch::Sender::new(PageState::requested(url));
        let lifetime = CaptureCancellation::default();
        let pending = secure_view(&view, state.clone(), lifetime.clone(), admission.clone());
        observe(&view, &state);
        window.show_all();
        Ok(Self {
            window,
            view,
            state,
            lifetime,
            pending,
            closed: false,
            admission,
        })
    }

    async fn finish(mut self) {
        self.lifetime.cancel();
        self.view.stop_loading();
        let pending = self.pending.borrow_mut().drain(..).collect::<Vec<_>>();
        for completion in pending {
            let _ = completion.await;
        }
        self.view.terminate_web_process();
        unsafe {
            self.window.destroy();
        }
        self.closed = true;
        drop(self);
        let (send, receive) = oneshot::channel();
        glib::idle_add_local_once(move || {
            let _ = send.send(());
        });
        let _ = receive.await;
    }
}

impl Drop for NativeView {
    fn drop(&mut self) {
        if self.closed {
            return;
        }
        self.lifetime.cancel();
        self.view.stop_loading();
        unsafe {
            self.window.destroy();
        }
    }
}

pub(super) fn configure(settings: &webkit2gtk::Settings) {
    settings.set_enable_developer_extras(false);
    settings.set_enable_dns_prefetching(false);
    settings.set_enable_html5_database(false);
    settings.set_enable_html5_local_storage(false);
    settings.set_enable_page_cache(false);
    settings.set_allow_file_access_from_file_urls(false);
    settings.set_allow_universal_access_from_file_urls(false);
    settings.set_allow_top_navigation_to_data_urls(false);
    settings.set_javascript_can_access_clipboard(false);
    settings.set_javascript_can_open_windows_automatically(false);
    settings.set_allow_modal_dialogs(false);
    settings.set_enable_fullscreen(false);
    settings.set_media_playback_requires_user_gesture(true);
    settings.set_enable_media_stream(false);
    settings.set_enable_webrtc(false);
    settings.set_enable_media(false);
    settings.set_enable_write_console_messages_to_stdout(false);
}

pub(super) fn observe(view: &WebView, state: &watch::Sender<PageState>) {
    let load_state = state.clone();
    view.connect_load_changed(move |view, event| {
        load_state.send_modify(|state| {
            state.settled = event == LoadEvent::Finished;
            if event == LoadEvent::Committed
                && view
                    .uri()
                    .is_some_and(|url| super::super::validation::page_url(&url).is_ok())
            {
                state.has_document = true;
            }
            if matches!(event, LoadEvent::Committed | LoadEvent::Redirected) {
                state.requires_https |= view.uri().is_some_and(|url| {
                    super::super::validation::page_url(&url)
                        .is_ok_and(|url| url.scheme() == "https")
                });
            }
        });
    });
    let failure_state = state.clone();
    view.connect_load_failed(move |_, _, _, error| {
        let recoverable = {
            let state = failure_state.borrow();
            state.prepared
                && (state.has_document
                    || error.matches(webkit2gtk::NetworkError::Cancelled)
                    || error.matches(webkit2gtk::PolicyError::FrameLoadInterruptedByPolicyChange))
        };
        if !recoverable {
            fail(&failure_state, "Linux capture could not load the page");
        }
        true
    });
    let failure_state = state.clone();
    view.connect_load_failed_with_tls_errors(move |_, _, _, _| {
        fail(
            &failure_state,
            "Linux capture refused an invalid TLS certificate",
        );
        true
    });
    let failure_state = state.clone();
    view.connect_web_process_terminated(move |_, _| {
        fail(&failure_state, "Linux capture web process stopped");
    });
}

pub(super) async fn capture_pair(
    request: CaptureRequest,
    cancellation: CaptureCancellation,
    filter_dir: std::path::PathBuf,
) -> Result<CaptureOutput, String> {
    capture_with_admission(
        request,
        cancellation,
        filter_dir,
        NavigationAdmission::default(),
    )
    .await
}

async fn capture_with_admission(
    request: CaptureRequest,
    cancellation: CaptureCancellation,
    filter_dir: std::path::PathBuf,
    admission: NavigationAdmission,
) -> Result<CaptureOutput, String> {
    cancellation.check()?;
    let url = request.url.clone();
    let admission_check = admission.clone();
    let resolver = tauri::async_runtime::spawn(async move { admission_check.check(&url).await });
    tokio::select! {
        biased;
        _ = cancellation.cancelled() => return Err("Link capture cancelled".into()),
        result = resolver => { result.map_err(|_| "Capture admission failed")??; }
    }
    let mut screenshots = Vec::with_capacity(2);
    for role in ScreenshotRole::ALL {
        cancellation.check()?;
        let native = NativeView::new(role, &request.url, admission.clone())?;
        let result = async {
            let manager = native
                .view
                .user_content_manager()
                .ok_or("Linux capture content manager unavailable")?;
            super::filter::install(&manager, &filter_dir, &native.admission).await?;
            cancellation.check()?;
            native.view.load_uri(&request.url);
            capture_shot(&native, role, &cancellation).await
        }
        .await;
        native.finish().await;
        screenshots.push(result?);
    }
    cancellation.check()?;
    Ok(CaptureOutput {
        screenshots,
        rendered_page: None,
    })
}

async fn capture_shot(
    native: &NativeView,
    role: ScreenshotRole,
    cancellation: &CaptureCancellation,
) -> Result<CapturedScreenshot, String> {
    wait_ready(native.state.subscribe(), cancellation).await?;
    snapshot_view(&native.view, &native.state, role, cancellation).await
}

pub(super) async fn snapshot_view(
    view: &WebView,
    state: &watch::Sender<PageState>,
    role: ScreenshotRole,
    cancellation: &CaptureCancellation,
) -> Result<CapturedScreenshot, String> {
    cancellation.check()?;
    let final_url = view.uri().ok_or("Linux capture has no final page URL")?;
    super::super::validation::page_url(&final_url)?;
    let cancellable = gtk::gio::Cancellable::new();
    let (send, mut receive) = oneshot::channel();
    view.snapshot(
        SnapshotRegion::Visible,
        SnapshotOptions::NONE,
        Some(&cancellable),
        move |result| {
            let _ = send.send(result);
        },
    );
    let surface = tokio::select! {
        biased;
        _ = cancellation.cancelled() => {
            cancellable.cancel();
            let _ = receive.await;
            return Err("Link capture cancelled".into());
        }
        _ = glib::timeout_future_seconds(15) => {
            cancellable.cancel();
            let _ = receive.await;
            return Err("Linux capture snapshot timed out".into());
        }
        result = &mut receive => result.map_err(|_| "Linux snapshot callback stopped")?
            .map_err(|_| "Linux capture snapshot failed")?,
    };
    cancellation.check()?;
    if let Some(error) = state.borrow().failure.clone() {
        return Err(error);
    }
    let surface =
        cairo::ImageSurface::try_from(surface).map_err(|_| "Linux snapshot has no pixels")?;
    let mut bytes = Zeroizing::new(Vec::new());
    surface
        .write_to_png(&mut *bytes)
        .map_err(|_| "Linux snapshot PNG encoding failed")?;
    Ok(CapturedScreenshot {
        role,
        bytes,
        mime_type: "image/png".into(),
        width: surface.width() as u32,
        height: surface.height() as u32,
    })
}

pub(super) async fn wait_ready(
    mut state: watch::Receiver<PageState>,
    cancellation: &CaptureCancellation,
) -> Result<(), String> {
    let deadline = glib::timeout_future_seconds(35);
    tokio::pin!(deadline);
    loop {
        cancellation.check()?;
        let current = state.borrow_and_update().clone();
        if let Some(error) = current.failure {
            return Err(error);
        }
        tokio::select! {
            biased;
            _ = cancellation.cancelled() => return Err("Link capture cancelled".into()),
            _ = &mut deadline => return Err("Linux capture page timed out".into()),
            result = state.changed() => result.map_err(|_| "Linux capture state closed")?,
            _ = glib::timeout_future_seconds(2), if current.settled => return Ok(()),
        }
    }
}

#[cfg(all(test, feature = "link-capture-native-tests"))]
pub async fn capture_fixture_origin(
    request: CaptureRequest,
    cancellation: CaptureCancellation,
    filter_dir: std::path::PathBuf,
) -> Result<CaptureOutput, String> {
    let admission = NavigationAdmission::fixture(&request.url)?;
    capture_with_admission(request, cancellation, filter_dir, admission).await
}

#[cfg(all(test, feature = "link-capture-native-tests"))]
#[path = "native_tests.rs"]
pub(super) mod tests;
