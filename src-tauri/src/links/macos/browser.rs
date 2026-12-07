use std::collections::HashMap;
use std::ffi::{c_char, CStr, CString};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use serde::Deserialize;
use tauri::Manager;
use tokio::sync::{oneshot, watch};
use zeroize::Zeroizing;

use super::site_match::{native_site_match, registrable_target};
use crate::links::browser::*;
use crate::links::capture::{
    CaptureCancellation, CaptureOutput, CaptureTarget, CapturedScreenshot,
};
use crate::links::model::ScreenshotRole;
use crate::links::validation::{page_url, MAX_NATIVE_IMAGE_BYTES};

static NEXT_ID: AtomicU64 = AtomicU64::new(1);
static SESSIONS: OnceLock<Mutex<HashMap<u64, Arc<Session>>>> = OnceLock::new();
static REPLIES: OnceLock<Mutex<HashMap<u64, oneshot::Sender<Reply>>>> = OnceLock::new();
static PAIRS: OnceLock<Mutex<HashMap<u64, oneshot::Sender<Result<Pair, BrowserError>>>>> =
    OnceLock::new();

type Reply = Result<Zeroizing<Vec<u8>>, BrowserError>;
type ReplyCallback = unsafe extern "C" fn(u64, *const u8, usize, *const c_char);
type EventCallback = unsafe extern "C" fn(u64, *const u8, usize);
type PairCallback =
    unsafe extern "C" fn(u64, *const u8, usize, *const u8, usize, *const u8, usize, *const c_char);

unsafe extern "C" {
    fn nostuva_browser_supported() -> u32;
    fn nostuva_browser_begin(
        operation: u64,
        session: u64,
        url: *const c_char,
        saved_url: *const c_char,
        profile: *const c_char,
        rules_path: *const c_char,
        reply: ReplyCallback,
        event: EventCallback,
    );
    fn nostuva_browser_pair(operation: u64, session: u64, generation: u32, reply: PairCallback);
    fn nostuva_browser_pause(operation: u64, session: u64, reply: ReplyCallback);
    fn nostuva_browser_resume(operation: u64, session: u64, reply: ReplyCallback);
    fn nostuva_browser_cancel_pair(operation: u64, session: u64, reply: ReplyCallback);
    fn nostuva_browser_close(operation: u64, session: u64, reply: ReplyCallback);
    fn nostuva_browser_sites(
        operation: u64,
        profile: *const c_char,
        action: u32,
        reply: ReplyCallback,
    );
    fn nostuva_browser_delete_site(
        operation: u64,
        profile: *const c_char,
        site: *const c_char,
        matches: unsafe extern "C" fn(*const c_char, *const c_char) -> u32,
        reply: ReplyCallback,
    );
}

struct Session {
    identifier: u64,
    key: BrowserSessionKey,
    observer: Arc<dyn BrowserObserver>,
    protected: bool,
    foreground: AtomicBool,
    paused: AtomicBool,
    accepting: AtomicBool,
    closing: AtomicBool,
    closed: watch::Sender<Option<Result<(), BrowserError>>>,
}

struct Pair {
    phone: Zeroizing<Vec<u8>>,
    desktop: Zeroizing<Vec<u8>>,
    metadata: Zeroizing<Vec<u8>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PairMetadata {
    url: String,
    generation: u32,
    elapsed_ms: u64,
    phone_width: u32,
    phone_height: u32,
    desktop_width: u32,
    desktop_height: u32,
}

#[derive(Deserialize)]
struct NativeEvent {
    kind: String,
    generation: u32,
    url: String,
    back: bool,
    loading: bool,
    error: Option<BrowserError>,
    foreground: Option<bool>,
}

fn sessions() -> &'static Mutex<HashMap<u64, Arc<Session>>> {
    SESSIONS.get_or_init(Mutex::default)
}

fn replies() -> &'static Mutex<HashMap<u64, oneshot::Sender<Reply>>> {
    REPLIES.get_or_init(Mutex::default)
}

fn pairs() -> &'static Mutex<HashMap<u64, oneshot::Sender<Result<Pair, BrowserError>>>> {
    PAIRS.get_or_init(Mutex::default)
}

fn next_id() -> Result<u64, BrowserError> {
    NEXT_ID
        .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |value| {
            value.checked_add(1)
        })
        .map_err(|_| BrowserError::CleanupFailed)
}

fn native_error(error: *const c_char) -> BrowserError {
    let value = unsafe { CStr::from_ptr(error) }.to_bytes();
    match value {
        b"cancelled" => BrowserError::Cancelled,
        b"stale" => BrowserError::Stale,
        b"busy" => BrowserError::Busy,
        b"unsupported" => BrowserError::Unsupported,
        b"network_denied" => BrowserError::NetworkDenied,
        b"insecure_page" => BrowserError::InsecurePage,
        b"cleanup_failed" => BrowserError::CleanupFailed,
        _ => BrowserError::NativeFailure,
    }
}

unsafe extern "C" fn replied(operation: u64, data: *const u8, length: usize, error: *const c_char) {
    let sender = replies()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&operation);
    let Some(sender) = sender else { return };
    let result = if !error.is_null() {
        Err(native_error(error))
    } else if length > 1024 * 1024 || (length != 0 && data.is_null()) {
        Err(BrowserError::NativeFailure)
    } else {
        Ok(Zeroizing::new(if length == 0 {
            Vec::new()
        } else {
            std::slice::from_raw_parts(data, length).to_vec()
        }))
    };
    let _ = sender.send(result);
}

unsafe extern "C" fn observed(identifier: u64, data: *const u8, length: usize) {
    let state = sessions()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&identifier)
        .cloned();
    let Some(state) = state else { return };
    if !state.accepting.load(Ordering::Acquire) || data.is_null() || length > 32_768 {
        return;
    }
    let Ok(event) = serde_json::from_slice::<NativeEvent>(std::slice::from_raw_parts(data, length))
    else {
        state.observer.observe(BrowserAction::Failed {
            key: state.key.clone(),
            error: BrowserError::NativeFailure,
        });
        return;
    };
    let action = match event.kind.as_str() {
        "close" => BrowserAction::CloseRequested(state.key.clone()),
        "failed" => BrowserAction::Failed {
            key: state.key.clone(),
            error: event.error.unwrap_or(BrowserError::NativeFailure),
        },
        "available" | "unavailable" => {
            let foreground = event.foreground.unwrap_or(false);
            state.foreground.store(foreground, Ordering::Release);
            if !foreground {
                state.paused.store(true, Ordering::Release);
            }
            BrowserAction::AvailabilityChanged {
                key: state.key.clone(),
                foreground,
            }
        }
        "enroll" if !state.protected && !state.paused.load(Ordering::Acquire) => {
            BrowserAction::EnrollmentRequested {
                key: state.key.clone(),
                enabled: true,
            }
        }
        "page" | "capture" => {
            if page_url(&event.url).is_err() {
                return;
            }
            let page = BrowserPageState {
                key: state.key.clone(),
                viewed_url: event.url,
                document_generation: event.generation,
                can_go_back: event.back,
                loading: event.loading,
            };
            if event.kind == "page" {
                BrowserAction::PageChanged(page)
            } else {
                BrowserAction::CaptureRequested(page)
            }
        }
        _ => return,
    };
    if state.accepting.load(Ordering::Acquire) {
        state.observer.observe(action);
    }
}

unsafe extern "C" fn paired(
    operation: u64,
    phone: *const u8,
    phone_len: usize,
    desktop: *const u8,
    desktop_len: usize,
    metadata: *const u8,
    metadata_len: usize,
    error: *const c_char,
) {
    let sender = pairs()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&operation);
    let Some(sender) = sender else { return };
    let result = if !error.is_null() {
        Err(native_error(error))
    } else if phone.is_null()
        || phone_len == 0
        || phone_len > MAX_NATIVE_IMAGE_BYTES
        || desktop.is_null()
        || desktop_len == 0
        || desktop_len > MAX_NATIVE_IMAGE_BYTES
        || metadata.is_null()
        || metadata_len == 0
        || metadata_len > 32_768
    {
        Err(BrowserError::NativeFailure)
    } else {
        Ok(Pair {
            phone: Zeroizing::new(std::slice::from_raw_parts(phone, phone_len).to_vec()),
            desktop: Zeroizing::new(std::slice::from_raw_parts(desktop, desktop_len).to_vec()),
            metadata: Zeroizing::new(std::slice::from_raw_parts(metadata, metadata_len).to_vec()),
        })
    };
    let _ = sender.send(result);
}

fn reply_channel() -> Result<(u64, oneshot::Receiver<Reply>), BrowserError> {
    let operation = next_id()?;
    let (sender, receiver) = oneshot::channel();
    replies()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(operation, sender);
    Ok((operation, receiver))
}

async fn wait_reply(operation: u64, receiver: oneshot::Receiver<Reply>, seconds: u64) -> Reply {
    let result = tokio::time::timeout(Duration::from_secs(seconds), receiver).await;
    replies()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&operation);
    result
        .map_err(|_| BrowserError::NativeFailure)?
        .map_err(|_| BrowserError::NativeFailure)?
}

fn state_for(key: &BrowserSessionKey) -> Option<Arc<Session>> {
    sessions()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .values()
        .find(|state| &state.key == key)
        .cloned()
}

async fn close_state(state: Arc<Session>) -> Result<(), BrowserError> {
    let mut completed = state.closed.subscribe();
    if !state.closing.swap(true, Ordering::AcqRel) {
        state.accepting.store(false, Ordering::Release);
        let owner = state.clone();
        tokio::spawn(async move {
            let result = match reply_channel() {
                Ok((operation, receiver)) => {
                    unsafe { nostuva_browser_close(operation, owner.identifier, replied) };
                    wait_reply(operation, receiver, BROWSER_TEARDOWN_SECONDS)
                        .await
                        .map(|_| ())
                        .map_err(|_| BrowserError::CleanupFailed)
                }
                Err(_) => Err(BrowserError::CleanupFailed),
            };
            if result.is_ok() {
                sessions()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&owner.identifier);
            }
            owner.closed.send_replace(Some(result));
        });
    }
    completed
        .wait_for(|result| result.is_some())
        .await
        .map_err(|_| BrowserError::CleanupFailed)?;
    let result = (*completed.borrow()).ok_or(BrowserError::CleanupFailed)?;
    result
}

fn capture_image(
    role: ScreenshotRole,
    bytes: Zeroizing<Vec<u8>>,
    width: u32,
    height: u32,
) -> Result<CapturedScreenshot, BrowserError> {
    let (css_width, css_height) = role.css_size();
    if !(1..=4).any(|density| (width, height) == (css_width * density, css_height * density)) {
        return Err(BrowserError::NativeFailure);
    }
    Ok(CapturedScreenshot {
        role,
        bytes,
        mime_type: "image/png".into(),
        width,
        height,
    })
}

#[derive(Default)]
pub struct MacOsBrowserAdapter;

#[async_trait::async_trait]
impl BrowserAdapter for MacOsBrowserAdapter {
    fn capabilities(&self) -> BrowserCapabilities {
        let supported = unsafe { nostuva_browser_supported() != 0 };
        BrowserCapabilities {
            prepared_screenshots: supported,
            kept_profile: supported,
            memory_only: supported,
            site_inventory: if supported {
                BrowserSiteInventory::CookieSites
            } else {
                BrowserSiteInventory::Unavailable
            },
            saved_local_http: SavedLocalHttpSupport::Unavailable,
        }
    }

    async fn begin(
        &self,
        app: tauri::AppHandle,
        request: BrowserSessionRequest,
        cancellation: CaptureCancellation,
        observer: Arc<dyn BrowserObserver>,
    ) -> Result<(), BrowserError> {
        if !self.capabilities().prepared_screenshots {
            return Err(BrowserError::Unsupported);
        }
        if request.network_scope() != BrowserNetworkScope::PublicOnly {
            return Err(BrowserError::Unsupported);
        }
        if cancellation.is_cancelled() {
            return Err(BrowserError::Cancelled);
        }
        uuid::Uuid::parse_str(&request.key().session_id).map_err(|_| BrowserError::Stale)?;
        page_url(request.initial_url()).map_err(|_| BrowserError::NetworkDenied)?;
        page_url(&request.source().url).map_err(|_| BrowserError::NetworkDenied)?;
        let profile = match (&request.source().target, request.storage()) {
            (CaptureTarget::Ordinary { .. }, BrowserStorage::Kept { profile }) => {
                uuid::Uuid::parse_str(&profile.profile_id)
                    .map_err(|_| BrowserError::Unsupported)?;
                Some(
                    CString::new(profile.profile_id.clone())
                        .map_err(|_| BrowserError::Unsupported)?,
                )
            }
            (CaptureTarget::Protected { .. }, BrowserStorage::MemoryOnly) => None,
            _ => return Err(BrowserError::Unsupported),
        };
        let address =
            CString::new(request.initial_url()).map_err(|_| BrowserError::NetworkDenied)?;
        let saved =
            CString::new(request.source().url.as_str()).map_err(|_| BrowserError::NetworkDenied)?;
        let directory = app
            .path()
            .app_cache_dir()
            .map_err(|_| BrowserError::NativeFailure)?
            .join("link-browser-rules");
        std::fs::create_dir_all(&directory).map_err(|_| BrowserError::NativeFailure)?;
        let rules = CString::new(directory.to_str().ok_or(BrowserError::NativeFailure)?)
            .map_err(|_| BrowserError::NativeFailure)?;
        let identifier = next_id()?;
        let state = Arc::new(Session {
            identifier,
            key: request.key().clone(),
            protected: matches!(request.source().target, CaptureTarget::Protected { .. }),
            observer,
            foreground: AtomicBool::new(false),
            paused: AtomicBool::new(false),
            accepting: AtomicBool::new(true),
            closing: AtomicBool::new(false),
            closed: watch::Sender::new(None),
        });
        {
            let mut sessions = sessions().lock().unwrap_or_else(|e| e.into_inner());
            if !sessions.is_empty() {
                return Err(BrowserError::Busy);
            }
            sessions.insert(identifier, state.clone());
        }
        let channel = reply_channel();
        let (operation, receiver) = match channel {
            Ok(channel) => channel,
            Err(error) => {
                sessions()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&identifier);
                return Err(error);
            }
        };
        let mut guard = super::CancelOnDrop(Some(cancellation.clone()));
        let worker = tokio::spawn(async move {
            unsafe {
                nostuva_browser_begin(
                    operation,
                    identifier,
                    address.as_ptr(),
                    saved.as_ptr(),
                    profile
                        .as_ref()
                        .map_or(std::ptr::null(), |profile| profile.as_ptr()),
                    rules.as_ptr(),
                    replied,
                    observed,
                )
            };
            let result = tokio::select! {
                biased;
                _ = cancellation.cancelled() => Err(BrowserError::Cancelled),
                result = wait_reply(operation, receiver, 35) => result.map(|_| ()),
            };
            if let Err(error) = result {
                close_state(state).await?;
                return Err(error);
            }
            let mut closed = state.closed.subscribe();
            tokio::spawn(async move {
                tokio::select! {
                    biased;
                    _ = cancellation.cancelled() => {
                        if state.accepting.load(Ordering::Acquire) {
                            state.observer.observe(BrowserAction::Failed { key: state.key.clone(), error: BrowserError::Cancelled });
                        }
                        let _ = close_state(state).await;
                    }
                    _ = async { let _ = closed.wait_for(|result| result.is_some()).await; } => {}
                }
            });
            Ok(())
        });
        let result = worker.await.map_err(|_| BrowserError::NativeFailure)?;
        guard.0 = None;
        result
    }

    async fn capture_pair(
        &self,
        _app: tauri::AppHandle,
        request: BrowserPairRequest,
        cancellation: CaptureCancellation,
    ) -> Result<BrowserPairOutput, BrowserError> {
        let state = state_for(&request.key).ok_or(BrowserError::Stale)?;
        if !state.accepting.load(Ordering::Acquire) || request.document_generation == 0 {
            return Err(BrowserError::Stale);
        }
        if !state.foreground.load(Ordering::Acquire) || state.paused.load(Ordering::Acquire) {
            return Err(BrowserError::Cancelled);
        }
        let mut guard = super::CancelOnDrop(Some(cancellation.clone()));
        let worker = tokio::spawn(async move {
            let operation = next_id()?;
            let (sender, mut receiver) = oneshot::channel();
            pairs()
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(operation, sender);
            unsafe {
                nostuva_browser_pair(
                    operation,
                    state.identifier,
                    request.document_generation,
                    paired,
                )
            };
            let result = tokio::select! {
                biased;
                _ = cancellation.cancelled() => {
                    if native_control(state.clone(), 2).await.is_err() {
                        close_state(state.clone()).await?;
                    }
                    let _ = tokio::time::timeout(Duration::from_secs(BROWSER_TEARDOWN_SECONDS), &mut receiver).await;
                    Err(BrowserError::Cancelled)
                },
                result = tokio::time::timeout(Duration::from_secs(90), &mut receiver) => match result {
                    Ok(Ok(result)) => result,
                    _ => { close_state(state.clone()).await?; Err(BrowserError::NativeFailure) },
                },
            };
            pairs()
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&operation);
            let pair = result?;
            if cancellation.is_cancelled()
                || !state.accepting.load(Ordering::Acquire)
                || !state.foreground.load(Ordering::Acquire)
                || state.paused.load(Ordering::Acquire)
            {
                return Err(BrowserError::Cancelled);
            }
            let metadata: PairMetadata =
                serde_json::from_slice(&pair.metadata).map_err(|_| BrowserError::NativeFailure)?;
            if metadata.generation != request.document_generation {
                return Err(BrowserError::Stale);
            }
            page_url(&metadata.url).map_err(|_| BrowserError::NetworkDenied)?;
            let output = CaptureOutput {
                screenshots: vec![
                    capture_image(
                        ScreenshotRole::Phone,
                        pair.phone,
                        metadata.phone_width,
                        metadata.phone_height,
                    )?,
                    capture_image(
                        ScreenshotRole::Desktop,
                        pair.desktop,
                        metadata.desktop_width,
                        metadata.desktop_height,
                    )?,
                ],
                rendered_page: None,
            };
            output.validate().map_err(|_| BrowserError::NativeFailure)?;
            Ok(BrowserPairOutput {
                key: request.key,
                viewed_url: metadata.url,
                document_generation: metadata.generation,
                elapsed_ms: metadata.elapsed_ms,
                output,
            })
        });
        let result = worker.await.map_err(|_| BrowserError::NativeFailure)?;
        guard.0 = None;
        result
    }

    async fn close(
        &self,
        _app: tauri::AppHandle,
        key: BrowserSessionKey,
    ) -> Result<(), BrowserError> {
        match state_for(&key) {
            Some(state) => close_state(state).await,
            None => Ok(()),
        }
    }

    async fn pause(
        &self,
        _app: tauri::AppHandle,
        key: BrowserSessionKey,
    ) -> Result<(), BrowserError> {
        let state = state_for(&key).ok_or(BrowserError::Stale)?;
        if state.protected {
            return Err(BrowserError::Unsupported);
        }
        state.paused.store(true, Ordering::Release);
        native_control(state, 0).await.map(|_| ())
    }

    async fn resume(
        &self,
        _app: tauri::AppHandle,
        key: BrowserSessionKey,
    ) -> Result<BrowserPageState, BrowserError> {
        let state = state_for(&key).ok_or(BrowserError::Stale)?;
        if state.protected {
            return Err(BrowserError::Unsupported);
        }
        if !state.foreground.load(Ordering::Acquire) {
            return Err(BrowserError::Cancelled);
        }
        let data = native_control(state.clone(), 1).await?;
        if !state.foreground.load(Ordering::Acquire) || !state.accepting.load(Ordering::Acquire) {
            return Err(BrowserError::Cancelled);
        }
        let page: NativeEvent =
            serde_json::from_slice(&data).map_err(|_| BrowserError::NativeFailure)?;
        page_url(&page.url).map_err(|_| BrowserError::NetworkDenied)?;
        state.paused.store(false, Ordering::Release);
        Ok(BrowserPageState {
            key,
            viewed_url: page.url,
            document_generation: page.generation,
            can_go_back: page.back,
            loading: page.loading,
        })
    }

    async fn list_sites(
        &self,
        _app: tauri::AppHandle,
        profile: BrowserProfileKey,
    ) -> Result<Vec<NativeBrowserSite>, BrowserError> {
        let result = sites(profile, None, 0).await?;
        let hosts: Vec<String> =
            serde_json::from_slice(&result).map_err(|_| BrowserError::NativeFailure)?;
        Ok(hosts
            .into_iter()
            .map(|host| NativeBrowserSite {
                host,
                cookie_presence: CookiePresence::Present,
            })
            .collect())
    }

    async fn delete_site(
        &self,
        _app: tauri::AppHandle,
        profile: BrowserProfileKey,
        target: NativeSiteTarget,
    ) -> Result<(), BrowserError> {
        if target.scope != BrowserSiteScope::RegistrableSite
            || !registrable_target(&target.site_key)
        {
            return Err(BrowserError::Unsupported);
        }
        sites(profile, Some(target.site_key), 1).await.map(|_| ())
    }

    async fn delete_all(
        &self,
        _app: tauri::AppHandle,
        profile: BrowserProfileKey,
    ) -> Result<(), BrowserError> {
        sites(profile, None, 2).await.map(|_| ())
    }
}

async fn native_control(state: Arc<Session>, action: u32) -> Reply {
    let worker = tokio::spawn(async move {
        if !state.accepting.load(Ordering::Acquire) {
            return Err(BrowserError::Stale);
        }
        let (operation, receiver) = reply_channel()?;
        unsafe {
            match action {
                0 => nostuva_browser_pause(operation, state.identifier, replied),
                1 => nostuva_browser_resume(operation, state.identifier, replied),
                _ => nostuva_browser_cancel_pair(operation, state.identifier, replied),
            }
        }
        let result = wait_reply(operation, receiver, BROWSER_TEARDOWN_SECONDS).await;
        if matches!(result, Err(BrowserError::NativeFailure)) {
            close_state(state).await?;
        }
        result
    });
    worker.await.map_err(|_| BrowserError::NativeFailure)?
}

async fn sites(profile: BrowserProfileKey, site: Option<String>, action: u32) -> Reply {
    if unsafe { nostuva_browser_supported() } == 0 {
        return Err(BrowserError::Unsupported);
    }
    if !sessions()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .is_empty()
    {
        return Err(BrowserError::Busy);
    }
    uuid::Uuid::parse_str(&profile.profile_id).map_err(|_| BrowserError::Unsupported)?;
    let profile = CString::new(profile.profile_id).map_err(|_| BrowserError::Unsupported)?;
    let site = site
        .map(CString::new)
        .transpose()
        .map_err(|_| BrowserError::Unsupported)?;
    let worker = tokio::spawn(async move {
        let channel = reply_channel();
        if channel.is_err() {
            return Err(BrowserError::CleanupFailed);
        }
        let (operation, receiver) = channel?;
        unsafe {
            if let Some(site) = site {
                nostuva_browser_delete_site(
                    operation,
                    profile.as_ptr(),
                    site.as_ptr(),
                    native_site_match,
                    replied,
                );
            } else {
                nostuva_browser_sites(operation, profile.as_ptr(), action, replied);
            }
        }
        let result = wait_reply(operation, receiver, 30).await;
        if action != 0
            && result.is_err()
            && !matches!(result, Err(BrowserError::Busy | BrowserError::Unsupported))
        {
            return Err(BrowserError::CleanupFailed);
        }
        result
    });
    worker.await.map_err(|_| BrowserError::CleanupFailed)?
}
