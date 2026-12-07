use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tokio::sync::watch;
use zeroize::Zeroizing;

use super::model::{CaptureMode, ScreenshotRole};
use super::validation::{native_image_mime, page_url, MAX_NATIVE_IMAGE_BYTES};

pub(super) const INSECURE_PAGE: &str = "insecure_page";

pub fn platform_supports_capture() -> bool {
    capture_supported_on(std::env::consts::OS)
}

pub(super) fn capture_supported_on(platform: &str) -> bool {
    !matches!(platform, "windows" | "android")
}

#[cfg(test)]
mod platform_tests {
    #[test]
    fn windows_and_android_are_details_only_without_cutting_other_platform_adapters() {
        for platform in ["windows", "android"] {
            assert!(!super::capture_supported_on(platform));
        }
        for platform in ["linux", "macos"] {
            assert!(super::capture_supported_on(platform));
        }
    }
}

pub(super) fn screenshot_url(value: &str, requires_https: bool) -> Result<(String, bool), String> {
    let mut url = page_url(value)?;
    let upgraded = requires_https && url.scheme() == "http";
    if upgraded {
        url.set_scheme("https")
            .map_err(|_| "Could not create a secure capture URL")?;
    }
    Ok((url.to_string(), upgraded))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum CaptureTarget {
    Ordinary {
        memory_id: String,
    },
    Protected {
        space_id: String,
        memory_id: String,
        session_epoch: u64,
    },
}

impl CaptureTarget {
    pub fn mode(&self) -> CaptureMode {
        match self {
            Self::Ordinary { .. } => CaptureMode::Automatic,
            Self::Protected { .. } => CaptureMode::Manual,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureRequest {
    pub job_id: String,
    pub target: CaptureTarget,
    pub url: String,
    pub fetch_generation: String,
    pub capture_generation: String,
}

pub struct CapturedScreenshot {
    pub role: ScreenshotRole,
    pub bytes: Zeroizing<Vec<u8>>,
    pub mime_type: String,
    pub width: u32,
    pub height: u32,
}

pub struct RenderedPage {
    pub url: String,
    pub html: Zeroizing<String>,
}

pub struct CaptureOutput {
    pub screenshots: Vec<CapturedScreenshot>,
    pub rendered_page: Option<RenderedPage>,
}

impl CaptureOutput {
    pub(super) fn take_rendered_page(&mut self, upgraded_http: bool) -> Option<RenderedPage> {
        self.rendered_page.take().filter(|_| !upgraded_http)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.screenshots.len() != 2
            || ScreenshotRole::ALL.iter().any(|role| {
                self.screenshots
                    .iter()
                    .filter(|image| image.role == *role)
                    .count()
                    != 1
            })
        {
            return Err("Capture requires a complete screenshot pair".into());
        }
        for image in &self.screenshots {
            if !native_image_mime(&image.mime_type)
                || image.bytes.is_empty()
                || image.bytes.len() > MAX_NATIVE_IMAGE_BYTES
                || image.width == 0
                || image.height == 0
            {
                return Err("Invalid native screenshot".into());
            }
            let format =
                image::guess_format(&image.bytes).map_err(|_| "Invalid screenshot bytes")?;
            let expected = match image.mime_type.as_str() {
                "image/png" => image::ImageFormat::Png,
                "image/webp" => image::ImageFormat::WebP,
                _ => return Err("Unsupported screenshot MIME".into()),
            };
            if format != expected {
                return Err("Screenshot MIME does not match its bytes".into());
            }
            let reader =
                image::ImageReader::with_format(std::io::Cursor::new(&*image.bytes), format);
            let size = reader
                .into_dimensions()
                .map_err(|_| "Invalid screenshot dimensions")?;
            if size != (image.width, image.height) || size.0 > 8192 || size.1 > 8192 {
                return Err("Screenshot dimensions do not match its bytes or exceed limits".into());
            }
        }
        if let Some(page) = &self.rendered_page {
            page_url(&page.url)?;
            if page.html.len() > 2 * 1024 * 1024 {
                return Err("Rendered page exceeds size limit".into());
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Default)]
struct CancellationState {
    cancelled: bool,
    deferred: bool,
    cleanup_failed: bool,
}

#[derive(Clone)]
pub struct CaptureCancellation(Arc<watch::Sender<CancellationState>>);

impl Default for CaptureCancellation {
    fn default() -> Self {
        Self(Arc::new(watch::Sender::new(CancellationState::default())))
    }
}

impl CaptureCancellation {
    pub fn cancel(&self) {
        self.0.send_modify(|state| state.cancelled = true);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.borrow().cancelled
    }

    pub fn defer(&self) {
        self.0.send_modify(|state| {
            state.cancelled = true;
            state.deferred = true;
        });
    }

    pub fn is_deferred(&self) -> bool {
        self.0.borrow().deferred
    }

    pub fn cleanup_failed(&self) {
        self.0.send_modify(|state| {
            state.cancelled = true;
            state.cleanup_failed = true;
        });
    }

    pub fn has_cleanup_failed(&self) -> bool {
        self.0.borrow().cleanup_failed
    }

    pub async fn cancelled(&self) {
        let mut receiver = self.0.subscribe();
        let _ = receiver.wait_for(|value| value.cancelled).await;
    }

    pub fn check(&self) -> Result<(), String> {
        if self.is_cancelled() {
            Err("Link capture cancelled".into())
        } else {
            Ok(())
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct CaptureAvailability {
    pub foreground: bool,
    pub online: bool,
    pub enabled: bool,
}

impl CaptureAvailability {
    pub fn permits(self) -> bool {
        self.foreground && self.online && self.enabled
    }
}

#[async_trait::async_trait]
pub trait CaptureAdapter: Send + Sync {
    fn supported(&self) -> bool {
        true
    }

    fn requires_https(&self) -> bool {
        false
    }

    async fn capture(
        &self,
        app: tauri::AppHandle,
        request: CaptureRequest,
        policy: super::browser::AutomaticCapturePolicy,
        cancellation: CaptureCancellation,
    ) -> Result<CaptureOutput, String>;
}
