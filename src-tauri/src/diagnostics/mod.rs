mod archive;
pub mod crash_reports;
mod logging;
pub mod budgets;
mod recorder;
mod tracing_layer;
pub mod trace_commands;
#[cfg(test)]
mod recorder_tests;
#[cfg(test)]
mod tests;
mod webview_crashes;

use chrono::{SecondsFormat, Utc};
use serde::Serialize;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_fs::{FsExt, OpenOptions};

pub use logging::plugin;
pub const MAX_FILE_BYTES: u64 = 5_000_000;
pub const MAX_FILES: usize = 5;

#[derive(Clone, Debug, Serialize)]
pub struct LaunchHeader {
    version: String,
    git_commit: String,
    channel: String,
    os: String,
    os_version: String,
    architecture: String,
    webview: String,
    webview_version: String,
    launch_id: String,
}

impl LaunchHeader {
    fn current(app: &AppHandle) -> Self {
        Self {
            version: app.package_info().version.to_string(),
            git_commit: env!("NOSTUVA_GIT_COMMIT").into(),
            channel: if cfg!(debug_assertions) {
                "dev"
            } else {
                "release"
            }
            .into(),
            os: std::env::consts::OS.into(),
            os_version: tauri_plugin_os::version().to_string(),
            architecture: std::env::consts::ARCH.into(),
            webview: if cfg!(target_os = "windows") {
                "WebView2"
            } else if cfg!(target_os = "android") {
                "Android System WebView"
            } else if cfg!(target_os = "linux") {
                "WebKitGTK"
            } else {
                "WKWebView"
            }
            .into(),
            webview_version: tauri::webview_version().unwrap_or_else(|_| "unavailable".into()),
            launch_id: uuid::Uuid::new_v4().to_string(),
        }
    }
}

pub struct Diagnostics {
    header: LaunchHeader,
    home: String,
    snapshot_lock: Arc<Mutex<()>>,
    recorder: Arc<Mutex<recorder::Recorder>>,
    started: std::time::Instant,
}

fn timestamp() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn redact_home(text: &str, home: &str) -> String {
    if home.is_empty() || home == "/" {
        return text.into();
    }
    let variants = [
        home.to_string(),
        home.replace('\\', "/"),
        home.replace('\\', "\\\\"),
    ];
    variants
        .iter()
        .fold(text.to_string(), |text, home| text.replace(home, "~"))
}

#[tauri::command]
pub async fn save_diagnostics(app: AppHandle) -> Result<bool, String> {
    let (send, receive) = tokio::sync::oneshot::channel();
    crate::commands::dialog_owner::owned_by_main_window(
        &app,
        app.dialog()
            .file()
            .set_title("Save diagnostics")
            .set_file_name("nostuva-diagnostics.zip")
            .add_filter("Diagnostics archive", &["zip"]),
    )
    .save_file(move |selected| {
        let _ = send.send(selected);
    });
    let Some(selected) = receive.await.map_err(|e| e.to_string())? else {
        return Ok(false);
    };
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Diagnostics>();
        let log_dir = app.path().app_log_dir().map_err(|e| e.to_string())?;
        let dumps = app
            .path()
            .app_local_data_dir()
            .map_err(|e| e.to_string())?
            .join("crash-reports/dumps");
        let bytes = archive::snapshot_with_dumps(&state, &log_dir, Some(&dumps))
            .map_err(|e| e.to_string())?;
        let mut options = OpenOptions::new();
        options.write(true).create(true).truncate(true);
        let mut output = app
            .fs()
            .open(selected.clone(), options)
            .map_err(|e| e.to_string())?;
        std::io::Write::write_all(&mut output, &bytes).map_err(|e| e.to_string())?;
        std::io::Write::flush(&mut output).map_err(|e| e.to_string())?;
        drop(output);
        let mut options = OpenOptions::new();
        options.read(true);
        let mut saved = app
            .fs()
            .open(selected, options)
            .map_err(|e| e.to_string())?;
        use sha2::{Digest, Sha256};
        let mut hasher = Sha256::new();
        let mut buffer = [0u8; 64 * 1024];
        loop {
            let count = std::io::Read::read(&mut saved, &mut buffer).map_err(|e| e.to_string())?;
            if count == 0 {
                break;
            }
            hasher.update(&buffer[..count]);
        }
        if hasher.finalize() != Sha256::digest(&bytes) {
            return Err("Saved diagnostics failed verification".into());
        }
        log::info!("Diagnostics saved locally");
        Ok(true)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn open_logs_folder(app: AppHandle) -> Result<(), String> {
    #[cfg(desktop)]
    {
        use tauri_plugin_opener::OpenerExt;
        let path = app.path().app_log_dir().map_err(|e| e.to_string())?;
        app.opener()
            .open_path(path.to_string_lossy(), None::<&str>)
            .map_err(|e| e.to_string())
    }
    #[cfg(not(desktop))]
    {
        let _ = app;
        Err("Use Save diagnostics on this device".into())
    }
}

#[tauri::command]
pub fn diagnostics_test_panic(app: AppHandle, main_thread: bool) -> Result<(), String> {
    #[cfg(any(debug_assertions, feature = "diagnostics-test"))]
    {
        if main_thread {
            app.run_on_main_thread(|| panic!("diagnostics main-thread test panic"))
                .map_err(|e| e.to_string())?;
        } else {
            std::thread::Builder::new()
                .name("diagnostics-test-worker".into())
                .spawn(|| panic!("diagnostics background-thread test panic"))
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }
    #[cfg(not(any(debug_assertions, feature = "diagnostics-test")))]
    {
        let _ = (app, main_thread);
        Err("Diagnostic test triggers are unavailable in release builds".into())
    }
}
