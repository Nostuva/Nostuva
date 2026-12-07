use nostuva_crash_reports::{Frame, Reporter};
use std::sync::Mutex;
use tauri::{AppHandle, Manager};

pub struct CrashReports(Mutex<Option<Reporter>>);

pub(super) fn webview_terminated(app: &AppHandle) {
    tracing::event!(name: "webview process terminated", target: "app_lib::diagnostics::crash_reports", tracing::Level::ERROR, {});
    if let Some(state) = app.try_state::<CrashReports>() {
        if let Ok(reporter) = state.0.lock() {
            if let Some(reporter) = reporter.as_ref() {
                let _ = reporter.webview("WebviewTerminated", Vec::new());
            }
        }
    }
}

pub fn setup(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let config: serde_json::Value =
        serde_json::from_str(include_str!("../../crash-report-config.json"))?;
    let reporter = Reporter::open(
        app.path().app_local_data_dir()?.join("crash-reports"),
        config["dsn"]
            .as_str()
            .ok_or("Missing crash reporting client DSN")?,
        if cfg!(any(debug_assertions, feature = "diagnostics-test")) {
            "dev"
        } else {
            "release"
        },
        &format!(
            "nostuva@{}+{}",
            app.package_info().version,
            &env!("NOSTUVA_GIT_COMMIT")[..12]
        ),
    )
    .map_err(|_| log::warn!("Crash reporting unavailable; no reports will be sent"))
    .ok();
    let capture = reporter.as_ref().map(Reporter::panic_capture);
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Some(capture) = &capture {
            capture.capture();
        }
        previous(info);
    }));
    app.manage(CrashReports(Mutex::new(reporter)));
    Ok(())
}

#[tauri::command]
pub async fn get_crash_reporting(app: AppHandle) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        Ok(app
            .state::<CrashReports>()
            .0
            .lock()
            .map_err(|_| "Crash reporting is unavailable")?
            .as_ref()
            .ok_or("Crash reporting is unavailable")?
            .enabled())
    })
    .await
    .map_err(|_| "Cannot read crash reporting setting")?
}

#[tauri::command]
pub async fn set_crash_reporting(app: AppHandle, enabled: bool) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<CrashReports>();
        let mut reporter = state
            .0
            .lock()
            .map_err(|_| "Crash reporting is unavailable")?;
        let reporter = reporter.as_mut().ok_or("Crash reporting is unavailable")?;
        reporter.set_enabled(enabled)?;
        Ok(reporter.enabled())
    })
    .await
    .map_err(|_| "Cannot save crash reporting setting")?
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WebviewFrame {
    source: String,
    line: u32,
    column: u32,
}

#[tauri::command]
pub async fn report_webview_failure(
    app: AppHandle,
    kind: String,
    frames: Vec<WebviewFrame>,
) -> Result<(), String> {
    tracing::event!(name: "webview crash report", target: "app_lib::diagnostics::crash_reports", tracing::Level::ERROR, frame_count = frames.len() as u64);
    let frames = frames
        .into_iter()
        .take(64)
        .filter_map(|frame| {
            Some(Frame {
                filename: Some(nostuva_crash_reports::source_file(&super::redact_home(
                    &frame.source,
                    &app.state::<super::Diagnostics>().home,
                ))?),
                lineno: Some(frame.line),
                colno: Some(frame.column),
                ..Frame::default()
            })
        })
        .collect();
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<CrashReports>()
            .0
            .lock()
            .map_err(|_| "Crash reporting is unavailable")?
            .as_ref()
            .ok_or("Crash reporting is unavailable")?
            .webview(&kind, frames)
    })
    .await
    .map_err(|_| "Cannot queue webview crash report")?
}

#[tauri::command]
pub fn diagnostics_test_native_crash() -> Result<(), String> {
    #[cfg(all(
        any(debug_assertions, feature = "diagnostics-test"),
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    {
        std::thread::spawn(known_native_crash);
        Ok(())
    }
    #[cfg(not(all(
        any(debug_assertions, feature = "diagnostics-test"),
        target_os = "linux",
        target_arch = "x86_64"
    )))]
    {
        Err("Native diagnostic trigger is unavailable in this build".into())
    }
}

#[cfg(all(
    any(debug_assertions, feature = "diagnostics-test"),
    target_os = "linux",
    target_arch = "x86_64"
))]
#[inline(never)]
fn known_native_crash() {
    let canary = std::env::var("NOSTUVA_CRASH_CANARY").unwrap_or_default();
    std::hint::black_box(&canary);
    unsafe {
        core::arch::asm!("xor rax, rax", "mov byte ptr [rax], 1", out("rax") _, options(nostack));
    }
    std::hint::black_box(canary);
}
