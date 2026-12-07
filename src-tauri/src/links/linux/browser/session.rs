mod chrome;
mod pair;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use gtk::prelude::*;
use tauri::Manager;
use tokio::sync::watch;
use webkit2gtk::{
    DownloadExt, SettingsExt, WebContext, WebContextExt, WebView, WebViewExt, WebsiteDataManagerExt,
};

use crate::links::browser::{
    BrowserAction, BrowserError, BrowserObserver, BrowserPageState, BrowserPairOutput,
    BrowserPairRequest, BrowserSessionKey, BrowserSessionRequest, BrowserStorage,
};
use crate::links::capture::{CaptureCancellation, CaptureTarget};

use super::super::{admission::NavigationAdmission, native, policy};

thread_local! {
    static SESSIONS: RefCell<HashMap<String, Rc<Session>>> = RefCell::new(HashMap::new());
}

struct Session {
    request: BrowserSessionRequest,
    admission: NavigationAdmission,
    pause_epoch: Cell<u64>,
    availability_epoch: Cell<u64>,
    focus_resolution: Cell<Option<std::time::Instant>>,
    window: gtk::Window,
    view: WebView,
    page: RefCell<BrowserPageState>,
    state: watch::Sender<policy::PageState>,
    pending: policy::PendingPolicies,
    lifetime: CaptureCancellation,
    observer: Arc<dyn BrowserObserver>,
    pair_token: RefCell<Option<CaptureCancellation>>,
    pair_active: watch::Sender<bool>,
    closed: watch::Sender<bool>,
    closing: Cell<bool>,
    paused: Cell<bool>,
    foreground: Cell<bool>,
    reported_foreground: Cell<Option<bool>>,
    main_signal: RefCell<Option<(gtk::Window, gtk::glib::SignalHandlerId)>>,
}

impl Session {
    fn check(&self) -> Result<(), BrowserError> {
        if self.closing.get() || self.lifetime.is_cancelled() {
            Err(BrowserError::Cancelled)
        } else {
            Ok(())
        }
    }

    fn emit(&self, action: BrowserAction) {
        if !self.closing.get() {
            self.observer.observe(action);
        }
    }

    fn failure(&self, error: BrowserError) {
        self.emit(BrowserAction::Failed {
            key: self.request.key().clone(),
            error,
        });
    }

    fn cancel_pair(&self) {
        if let Some(token) = self.pair_token.borrow().as_ref() {
            token.cancel();
        }
    }

    async fn await_pair(&self) -> Result<(), BrowserError> {
        let mut active = self.pair_active.subscribe();
        while *active.borrow_and_update() {
            active
                .changed()
                .await
                .map_err(|_| BrowserError::CleanupFailed)?;
        }
        Ok(())
    }

    async fn finish(&self) -> Result<(), BrowserError> {
        if self.closing.replace(true) {
            let mut closed = self.closed.subscribe();
            while !*closed.borrow_and_update() {
                closed
                    .changed()
                    .await
                    .map_err(|_| BrowserError::CleanupFailed)?;
            }
            return Ok(());
        }
        self.lifetime.cancel();
        self.cancel_pair();
        self.view.stop_loading();
        self.await_pair().await?;
        let pending = self.pending.borrow_mut().drain(..).collect::<Vec<_>>();
        for completion in pending {
            let _ = completion.await;
        }
        if let Some((window, handler)) = self.main_signal.borrow_mut().take() {
            window.disconnect(handler);
        }
        self.view.terminate_web_process();
        unsafe {
            self.window.destroy();
        }
        gtk::glib::timeout_future(std::time::Duration::from_millis(1)).await;
        self.closed.send_replace(true);
        Ok(())
    }
}

fn get(key: &BrowserSessionKey) -> Result<Rc<Session>, BrowserError> {
    SESSIONS
        .with(|sessions| sessions.borrow().get(&key.session_id).cloned())
        .ok_or(BrowserError::Stale)
}

pub(super) async fn begin(
    app: tauri::AppHandle,
    request: BrowserSessionRequest,
    cancellation: CaptureCancellation,
    observer: Arc<dyn BrowserObserver>,
    profiles: PathBuf,
    filters: PathBuf,
) -> Result<(), BrowserError> {
    let parent = app
        .get_webview_window("main")
        .and_then(|window| window.gtk_window().ok())
        .map(|window| window.upcast());
    begin_owned(
        parent,
        request,
        cancellation,
        observer,
        profiles,
        filters,
        NavigationAdmission::default(),
    )
    .await
}

async fn begin_owned(
    parent: Option<gtk::Window>,
    request: BrowserSessionRequest,
    cancellation: CaptureCancellation,
    observer: Arc<dyn BrowserObserver>,
    profiles: PathBuf,
    filters: PathBuf,
    admission: NavigationAdmission,
) -> Result<(), BrowserError> {
    let id = uuid::Uuid::parse_str(&request.key().session_id).map_err(|_| BrowserError::Stale)?;
    if id.is_nil() || id.to_string() != request.key().session_id {
        return Err(BrowserError::Stale);
    }
    if SESSIONS.with(|sessions| !sessions.borrow().is_empty()) {
        return Err(BrowserError::Busy);
    }
    let url = request.initial_url().to_string();
    let initial_admission = admission.clone();
    let resolver = tauri::async_runtime::spawn(async move { initial_admission.check(&url).await });
    tokio::select! {
        biased;
        _ = cancellation.cancelled() => return Err(BrowserError::Cancelled),
        result = resolver => { result.map_err(|_| BrowserError::NativeFailure)?.map_err(|_| BrowserError::NetworkDenied)?; }
    }
    cancellation.check().map_err(|_| BrowserError::Cancelled)?;
    let context = match request.storage() {
        BrowserStorage::Kept { profile } => {
            super::storage::kept(&profiles, profile)?.context.clone()
        }
        BrowserStorage::MemoryOnly
            if matches!(request.source().target, CaptureTarget::Protected { .. }) =>
        {
            let context = WebContext::new_ephemeral();
            if !context.is_ephemeral() {
                return Err(BrowserError::Unsupported);
            }
            context
                .website_data_manager()
                .ok_or(BrowserError::NativeFailure)?
                .set_persistent_credential_storage_enabled(false);
            context.connect_download_started(|_, download| download.cancel());
            context
        }
        _ => return Err(BrowserError::Unsupported),
    };
    let view = WebView::with_context(&context);
    let settings = WebViewExt::settings(&view).ok_or(BrowserError::NativeFailure)?;
    native::configure(&settings);
    settings.set_enable_html5_database(true);
    settings.set_enable_html5_local_storage(true);
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_title("Capture link");
    window.set_default_size(1100, 850);
    window.add(&view);
    let state = watch::Sender::new(policy::PageState::prepared(request.initial_url()));
    let pending = policy::secure_view(
        &view,
        state.clone(),
        cancellation.clone(),
        admission.clone(),
    );
    native::observe(&view, &state);
    let session = Rc::new(Session {
        page: RefCell::new(BrowserPageState {
            key: request.key().clone(),
            viewed_url: request.initial_url().into(),
            document_generation: 0,
            can_go_back: false,
            loading: true,
        }),
        request,
        admission: admission.clone(),
        pause_epoch: Cell::new(0),
        availability_epoch: Cell::new(0),
        focus_resolution: Cell::new(None),
        window,
        view,
        state,
        pending,
        lifetime: cancellation,
        observer,
        pair_token: RefCell::new(None),
        pair_active: watch::Sender::new(false),
        closed: watch::Sender::new(false),
        closing: Cell::new(false),
        paused: Cell::new(false),
        foreground: Cell::new(false),
        reported_foreground: Cell::new(None),
        main_signal: RefCell::new(None),
    });
    chrome::install(&session, parent);
    let key = session.request.key().clone();
    SESSIONS.with(|sessions| {
        sessions
            .borrow_mut()
            .insert(key.session_id.clone(), session.clone())
    });
    let result = async {
        let manager = session
            .view
            .user_content_manager()
            .ok_or(BrowserError::NativeFailure)?;
        super::super::filter::install(&manager, &filters, &admission)
            .await
            .map_err(|_| BrowserError::NativeFailure)?;
        session.check()?;
        session.view.load_uri(session.request.initial_url());
        session.window.show_all();
        session.window.present();
        chrome::availability(&session);
        Ok(())
    }
    .await;
    if result.is_err() {
        close(key).await?;
    }
    result
}

pub(super) async fn close(key: BrowserSessionKey) -> Result<(), BrowserError> {
    let Ok(session) = get(&key) else {
        return Ok(());
    };
    session.finish().await?;
    SESSIONS.with(|sessions| sessions.borrow_mut().remove(&key.session_id));
    Ok(())
}

pub(super) async fn pause(key: BrowserSessionKey) -> Result<(), BrowserError> {
    let session = get(&key)?;
    session.check()?;
    if !matches!(
        session.request.source().target,
        CaptureTarget::Ordinary { .. }
    ) {
        return Err(BrowserError::Unsupported);
    }
    let epoch = session
        .pause_epoch
        .get()
        .checked_add(1)
        .ok_or(BrowserError::Stale)?;
    session.pause_epoch.set(epoch);
    session.paused.set(true);
    session.view.set_sensitive(false);
    session.cancel_pair();
    session.await_pair().await?;
    session.check()?;
    session.window.hide();
    Ok(())
}

pub(super) async fn resume(key: BrowserSessionKey) -> Result<BrowserPageState, BrowserError> {
    let session = get(&key)?;
    session.check()?;
    if !matches!(
        session.request.source().target,
        CaptureTarget::Ordinary { .. }
    ) {
        return Err(BrowserError::Unsupported);
    }
    if !session.paused.get() {
        return Err(BrowserError::Stale);
    }
    if !session.foreground.get() || *session.pair_active.borrow() {
        return Err(BrowserError::Busy);
    }
    let url = session.page.borrow().viewed_url.clone();
    let admission = session.admission.clone();
    let pause_epoch = session.pause_epoch.get();
    let resolver = tauri::async_runtime::spawn(async move { admission.check(&url).await });
    tokio::select! {
        biased;
        _ = session.lifetime.cancelled() => return Err(BrowserError::Cancelled),
        result = resolver => { result.map_err(|_| BrowserError::NativeFailure)?.map_err(|_| BrowserError::NetworkDenied)?; }
    }
    session.check()?;
    if !session.foreground.get() || session.pause_epoch.get() != pause_epoch {
        return Err(BrowserError::Busy);
    }
    session.paused.set(false);
    session.view.set_sensitive(true);
    session.window.show_all();
    let page = session.page.borrow().clone();
    Ok(page)
}

pub(super) async fn capture_pair(
    request: BrowserPairRequest,
    cancellation: CaptureCancellation,
) -> Result<BrowserPairOutput, BrowserError> {
    pair::capture(get(&request.key)?, request, cancellation).await
}

pub(super) fn require_closed() -> Result<(), BrowserError> {
    if SESSIONS.with(|sessions| sessions.borrow().is_empty()) {
        Ok(())
    } else {
        Err(BrowserError::Busy)
    }
}

#[cfg(all(test, feature = "link-capture-native-tests"))]
mod tests;
