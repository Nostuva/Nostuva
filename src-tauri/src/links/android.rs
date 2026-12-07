use std::sync::OnceLock;
use std::time::{Duration, Instant};

use jni::objects::{JByteArray, JClass, JString};
use jni::sys::jboolean;
use jni::JNIEnv;
use tauri::{AppHandle, Manager};
use tokio::sync::watch;
use zeroize::Zeroizing;

use super::capture::{
    CaptureAdapter, CaptureCancellation, CaptureOutput, CaptureRequest, CaptureTarget,
    CapturedScreenshot,
};
use super::model::ScreenshotRole;
use crate::android_jni::{load_app_class, with_env};

pub struct AndroidCaptureAdapter;

static CAPTURE_LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
static AVAILABILITY: OnceLock<watch::Sender<bool>> = OnceLock::new();

#[no_mangle]
pub extern "system" fn Java_com_nostuva_app_LinkCapture_nativeAvailabilityChanged(
    _env: JNIEnv,
    _class: JClass,
    available: jboolean,
) {
    if let Some(changes) = AVAILABILITY.get() {
        changes.send_replace(available != 0);
    }
}

pub fn start(app: AppHandle) {
    let runner = app.state::<super::worker::LinkCaptureRunner>();
    runner.set_native_available(false);
    let changes = AVAILABILITY.get_or_init(|| watch::Sender::new(false));
    let mut availability = changes.subscribe();
    match native_flag("observeAvailability") {
        Ok(_) => {}
        Err(error) => {
            log::error!("Could not observe Android capture availability: {error}");
            return;
        }
    }
    tauri::async_runtime::spawn(async move {
        loop {
            app.state::<super::worker::LinkCaptureRunner>()
                .set_native_available(*availability.borrow());
            if availability.changed().await.is_err() {
                break;
            }
        }
    });
}

fn native_flag(method: &str) -> Result<bool, String> {
    with_env(|env, activity| {
        let class = load_app_class(env, activity, "com.nostuva.app.LinkCapture")?;
        env.call_static_method(class, method, "()Z", &[])?.z()
    })
}

struct NativeCapture(String);

impl NativeCapture {
    fn begin(url: &str, role: ScreenshotRole) -> Result<Self, String> {
        let id = uuid::Uuid::new_v4().to_string();
        let (width, height) = role.css_size();
        with_env(|env, activity| {
            let class = load_app_class(env, activity, "com.nostuva.app.LinkCapture")?;
            let id = env.new_string(&id)?;
            let url = env.new_string(url)?;
            env.call_static_method(
                class,
                "begin",
                "(Landroid/app/Activity;Ljava/lang/String;Ljava/lang/String;II)V",
                &[
                    activity.into(),
                    (&id).into(),
                    (&url).into(),
                    (width as i32).into(),
                    (height as i32).into(),
                ],
            )?;
            Ok(())
        })?;
        Ok(Self(id))
    }

    fn status(&self) -> Result<serde_json::Value, String> {
        let json: String = with_env(|env, activity| {
            let class = load_app_class(env, activity, "com.nostuva.app.LinkCapture")?;
            let id = env.new_string(&self.0)?;
            let value = env
                .call_static_method(
                    class,
                    "status",
                    "(Ljava/lang/String;)Ljava/lang/String;",
                    &[(&id).into()],
                )?
                .l()?;
            Ok(env.get_string(&JString::from(value))?.into())
        })?;
        serde_json::from_str(&json)
            .map_err(|error| format!("Invalid Android capture state: {error}"))
    }

    fn pixels(&self) -> Result<Zeroizing<Vec<u8>>, String> {
        with_env(|env, activity| {
            let class = load_app_class(env, activity, "com.nostuva.app.LinkCapture")?;
            let id = env.new_string(&self.0)?;
            let bytes = env
                .call_static_method(class, "pixels", "(Ljava/lang/String;)[B", &[(&id).into()])?
                .l()?;
            Ok(Zeroizing::new(
                env.convert_byte_array(JByteArray::from(bytes))?,
            ))
        })
    }

    fn cancel(&self) -> Result<(), String> {
        with_env(|env, activity| {
            let class = load_app_class(env, activity, "com.nostuva.app.LinkCapture")?;
            let id = env.new_string(&self.0)?;
            env.call_static_method(class, "cancel", "(Ljava/lang/String;)V", &[(&id).into()])?;
            Ok(())
        })
    }

    async fn close(&self) -> Result<(), String> {
        self.cancel()?;
        for _ in 0..500 {
            if self.status()?["state"] == "missing" {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        Err("Android capture cleanup timed out".into())
    }
}

impl Drop for NativeCapture {
    fn drop(&mut self) {
        if let Err(error) = self.cancel() {
            log::warn!("Could not cancel Android capture view: {error}");
        }
    }
}

async fn screenshot(
    app: &AppHandle,
    url: &str,
    role: ScreenshotRole,
    cancellation: &CaptureCancellation,
) -> Result<CapturedScreenshot, String> {
    cancellation.check()?;
    let native = NativeCapture::begin(url, role)?;
    let outcome = async {
        let started = Instant::now();
        loop {
            cancellation.check()?;
            let status = native.status()?;
            match status["state"].as_str() {
                Some("ready") => {
                    let (width, height) = role.css_size();
                    return Ok(CapturedScreenshot {
                        role,
                        bytes: native.pixels()?,
                        mime_type: "image/png".into(),
                        width,
                        height,
                    });
                }
                Some("failed") => {
                    if matches!(status["error"].as_str(), Some("background" | "busy")) {
                        cancellation.cancel();
                        app.state::<super::worker::LinkCaptureRunner>()
                            .set_native_available(native_flag("available").unwrap_or(false));
                    }
                    return Err(format!("Android link capture failed: {}", status["error"]));
                }
                _ => {}
            }
            if started.elapsed() > Duration::from_secs(35) {
                return Err("Android link capture timed out".into());
            }
            tokio::select! {
                _ = cancellation.cancelled() => return Err("Link capture cancelled".into()),
                _ = tokio::time::sleep(Duration::from_millis(100)) => {}
            }
        }
    }
    .await;
    native.close().await?;
    outcome
}

#[async_trait::async_trait]
impl CaptureAdapter for AndroidCaptureAdapter {
    fn supported(&self) -> bool {
        native_flag("supported").unwrap_or(false)
    }

    fn requires_https(&self) -> bool {
        true
    }

    async fn capture(
        &self,
        app: AppHandle,
        request: CaptureRequest,
        policy: super::browser::AutomaticCapturePolicy,
        cancellation: CaptureCancellation,
    ) -> Result<CaptureOutput, String> {
        policy.require_public_disposable()?;
        if matches!(request.target, CaptureTarget::Protected { .. }) {
            return Err("Protected Android link capture is not available".into());
        }
        let lock = CAPTURE_LOCK.get_or_init(|| tokio::sync::Mutex::new(()));
        let _permit = tokio::select! {
            _ = cancellation.cancelled() => return Err("Link capture cancelled".into()),
            permit = lock.lock() => permit,
        };
        super::validation::page_url(&request.url)?;
        let mut screenshots = Vec::with_capacity(2);
        for role in ScreenshotRole::ALL {
            screenshots.push(screenshot(&app, &request.url, role, &cancellation).await?);
        }
        cancellation.check()?;
        let output = CaptureOutput {
            screenshots,
            rendered_page: None,
        };
        output.validate()?;
        Ok(output)
    }
}
