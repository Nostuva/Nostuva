pub mod browser;
mod site_match;

use std::collections::HashMap;
use std::ffi::{c_char, CStr, CString};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use serde::Deserialize;
use tauri::Manager;
use tokio::sync::oneshot;
use zeroize::Zeroizing;

use super::capture::{
    CaptureAdapter, CaptureCancellation, CaptureOutput, CaptureRequest, CapturedScreenshot,
    RenderedPage,
};
use super::model::ScreenshotRole;
use super::validation::{page_url, MAX_NATIVE_IMAGE_BYTES};

const MAX_HTML_BYTES: usize = 2 * 1024 * 1024;
static NEXT_ID: AtomicU64 = AtomicU64::new(1);
static CAPTURE_GATE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
static REPLIES: OnceLock<Mutex<HashMap<u64, oneshot::Sender<NativeResult>>>> = OnceLock::new();

type NativeResult = Result<NativePayload, String>;
type NativeCallback = unsafe extern "C" fn(u64, *const u8, usize, *const u8, usize, *const c_char);

unsafe extern "C" {
    fn nostuva_capture_start(
        identifier: u64,
        url: *const c_char,
        rules_path: *const c_char,
        width: u32,
        height: u32,
        timeout_ms: u32,
        settle_ms: u32,
        callback: NativeCallback,
    );
    fn nostuva_capture_supported() -> u32;
    fn nostuva_capture_cancel(identifier: u64);
}

struct NativePayload {
    png: Zeroizing<Vec<u8>>,
    page: Zeroizing<Vec<u8>>,
}

#[derive(Deserialize)]
struct NativePage {
    url: String,
    html: Option<String>,
    css_width: u32,
    css_height: u32,
    density: f64,
}

struct PendingCapture {
    identifier: u64,
    finished: bool,
}

struct CancelOnDrop(Option<CaptureCancellation>);

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        if let Some(cancellation) = &self.0 {
            cancellation.cancel();
        }
    }
}

impl Drop for PendingCapture {
    fn drop(&mut self) {
        if !self.finished {
            unsafe { nostuva_capture_cancel(self.identifier) };
        }
    }
}

fn replies() -> &'static Mutex<HashMap<u64, oneshot::Sender<NativeResult>>> {
    REPLIES.get_or_init(Mutex::default)
}

unsafe extern "C" fn completed(
    identifier: u64,
    image: *const u8,
    image_len: usize,
    page: *const u8,
    page_len: usize,
    error: *const c_char,
) {
    let sender = replies()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .remove(&identifier);
    let Some(sender) = sender else {
        return;
    };
    let result = if !error.is_null() {
        Err(CStr::from_ptr(error).to_string_lossy().into_owned())
    } else if image.is_null()
        || image_len == 0
        || image_len > MAX_NATIVE_IMAGE_BYTES
        || page.is_null()
        || page_len == 0
        || page_len > MAX_HTML_BYTES * 6 + 4096
    {
        Err("Invalid macOS capture response".into())
    } else {
        Ok(NativePayload {
            png: Zeroizing::new(std::slice::from_raw_parts(image, image_len).to_vec()),
            page: Zeroizing::new(std::slice::from_raw_parts(page, page_len).to_vec()),
        })
    };
    let _ = sender.send(result);
}

async fn capture_viewport(
    url: &CString,
    rules_path: &CString,
    role: ScreenshotRole,
    cancellation: &CaptureCancellation,
) -> Result<(CapturedScreenshot, Option<RenderedPage>), String> {
    cancellation.check()?;
    let (width, height) = role.css_size();
    let identifier = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let (sender, mut receiver) = oneshot::channel();
    replies()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(identifier, sender);
    let mut pending = PendingCapture {
        identifier,
        finished: false,
    };
    unsafe {
        nostuva_capture_start(
            identifier,
            url.as_ptr(),
            rules_path.as_ptr(),
            width,
            height,
            30_000,
            3_000,
            completed,
        );
    }
    let response = tokio::select! {
        biased;
        _ = cancellation.cancelled() => {
            unsafe { nostuva_capture_cancel(identifier) };
            let _ = (&mut receiver).await;
            pending.finished = true;
            return Err("Link capture cancelled".into());
        }
        response = &mut receiver => response,
    };
    pending.finished = true;
    cancellation.check()?;
    let payload = response.map_err(|_| "macOS capture callback disappeared")??;
    let page: NativePage = serde_json::from_slice(&payload.page)
        .map_err(|_| "Invalid macOS rendered-page response")?;
    let html = page.html.map(Zeroizing::new);
    page_url(&page.url)?;
    if page.css_width != width
        || page.css_height != height
        || !page.density.is_finite()
        || !(1.0..=4.0).contains(&page.density)
    {
        return Err("macOS capture viewport does not match its requested size".into());
    }
    let reader = image::ImageReader::with_format(
        std::io::Cursor::new(&*payload.png),
        image::ImageFormat::Png,
    );
    let (pixel_width, pixel_height) = reader
        .into_dimensions()
        .map_err(|_| "macOS capture returned invalid PNG dimensions")?;
    if pixel_width != (width as f64 * page.density).round() as u32
        || pixel_height != (height as f64 * page.density).round() as u32
    {
        return Err("macOS capture pixels do not match the measured viewport".into());
    }
    let rendered_page = html
        .filter(|html| html.len() <= MAX_HTML_BYTES)
        .map(|html| RenderedPage {
            url: page.url,
            html,
        });
    Ok((
        CapturedScreenshot {
            role,
            bytes: payload.png,
            mime_type: "image/png".into(),
            width: pixel_width,
            height: pixel_height,
        },
        rendered_page,
    ))
}

#[derive(Default)]
pub struct MacOsCaptureAdapter;

#[async_trait::async_trait]
impl CaptureAdapter for MacOsCaptureAdapter {
    fn supported(&self) -> bool {
        unsafe { nostuva_capture_supported() != 0 }
    }

    fn requires_https(&self) -> bool {
        true
    }

    async fn capture(
        &self,
        app: tauri::AppHandle,
        request: CaptureRequest,
        policy: super::browser::AutomaticCapturePolicy,
        cancellation: CaptureCancellation,
    ) -> Result<CaptureOutput, String> {
        policy.require_public_disposable()?;
        if !self.supported() {
            return Err("capture_unsupported_platform".into());
        }
        let mut cancel_on_drop = CancelOnDrop(Some(cancellation.clone()));
        let directory = app
            .path()
            .app_cache_dir()
            .map_err(|error| error.to_string())?
            .join("link-capture-rules");
        std::fs::create_dir_all(&directory)
            .map_err(|error| format!("Capture rules directory: {error}"))?;
        let rules_path = CString::new(directory.to_str().ok_or("Invalid capture rules path")?)
            .map_err(|_| "Invalid capture rules path")?;
        let worker = tokio::spawn(capture_pair(request, cancellation.clone(), rules_path));
        let result = worker.await.map_err(|_| "macOS capture worker stopped")?;
        if matches!(&result, Err(error) if error == "capture_busy") {
            cancellation.cancel();
        }
        cancel_on_drop.0 = None;
        result
    }
}

async fn capture_pair(
    request: CaptureRequest,
    cancellation: CaptureCancellation,
    rules_path: CString,
) -> Result<CaptureOutput, String> {
    cancellation.check()?;
    page_url(&request.url)?;
    let address = CString::new(request.url).map_err(|_| "Invalid capture URL")?;
    let _guard = tokio::select! {
        biased;
        _ = cancellation.cancelled() => return Err("Link capture cancelled".into()),
        guard = CAPTURE_GATE.lock() => guard,
    };
    let mut output = CaptureOutput {
        screenshots: Vec::with_capacity(2),
        rendered_page: None,
    };
    for role in ScreenshotRole::ALL {
        let (screenshot, page) =
            capture_viewport(&address, &rules_path, role, &cancellation).await?;
        output.screenshots.push(screenshot);
        output.rendered_page = output.rendered_page.or(page);
    }
    cancellation.check()?;
    output.validate()?;
    Ok(output)
}

#[cfg(debug_assertions)]
pub async fn probe(
    app: tauri::AppHandle,
    input: serde_json::Value,
) -> Result<serde_json::Value, String> {
    use sha2::{Digest, Sha256};

    let url = input["url"].as_str().ok_or("Capture probe needs a URL")?;
    let cancellation = CaptureCancellation::default();
    let request = CaptureRequest {
        job_id: "macos-in-memory-probe".into(),
        target: super::capture::CaptureTarget::Ordinary {
            memory_id: "macos-in-memory-probe".into(),
        },
        url: url.into(),
        fetch_generation: "probe-fetch".into(),
        capture_generation: "probe-capture".into(),
    };
    let policy = super::browser::AutomaticCapturePolicy::new(
        &request,
        super::browser::BrowserNetworkScope::PublicOnly,
        None,
    )?;
    let future = MacOsCaptureAdapter.capture(app, request, policy, cancellation.clone());
    tokio::pin!(future);
    let output = if let Some(milliseconds) = input["cancelAfterMs"].as_u64() {
        tokio::select! {
            result = &mut future => result,
            _ = tokio::time::sleep(std::time::Duration::from_millis(milliseconds.min(30_000))) => {
                cancellation.cancel();
                future.await
            }
        }
    } else {
        future.await
    }?;
    Ok(serde_json::json!({
        "screenshots": output.screenshots.iter().map(|image| serde_json::json!({
            "role": image.role,
            "mimeType": image.mime_type,
            "width": image.width,
            "height": image.height,
            "bytes": image.bytes.len(),
            "sha256": hex::encode(Sha256::digest(&*image.bytes)),
        })).collect::<Vec<_>>(),
        "renderedHtmlBytes": output.rendered_page.as_ref().map(|page| page.html.len()),
        "cancelledAfterCapture": cancellation.is_cancelled(),
    }))
}
