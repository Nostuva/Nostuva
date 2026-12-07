use super::{
    archive, redact_home, timestamp, Diagnostics, LaunchHeader, MAX_FILES, MAX_FILE_BYTES,
};
use log::{Log, Metadata, Record};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::{plugin::TauriPlugin, Manager, Wry};
use tauri_plugin_log::{RotationStrategy, Target, TargetKind};

pub(super) fn format_line(
    time: &str,
    level: log::Level,
    target: &str,
    header: &LaunchHeader,
    message: &str,
    home: &str,
) -> String {
    let mut message = redact_home(message, home)
        .replace('\\', "\\\\")
        .replace('\r', "\\r")
        .replace('\n', "\\n");
    if message.len() > 65_536 {
        let mut end = 65_536;
        while !message.is_char_boundary(end) {
            end -= 1;
        }
        message.truncate(end);
        message.push_str(" [truncated]");
    }
    let target = redact_home(target, home).replace(['\r', '\n'], "_");
    format!(
        "{time} [{level}][{target}] [launch={}] [v={}] {message}",
        &header.launch_id[..8],
        header.version
    )
}

struct RetainedLogger {
    inner: Box<dyn Log>,
    directory: PathBuf,
}

impl Log for RetainedLogger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        self.inner.enabled(metadata)
    }

    fn log(&self, record: &Record) {
        self.inner.log(record);
        self.inner.flush();
        if let Err(error) = retain_logs(&self.directory) {
            eprintln!("Nostuva log retention failed: {}", error.kind());
        }
    }

    fn flush(&self) {
        self.inner.flush();
    }
}

pub(super) fn retain_logs(directory: &std::path::Path) -> std::io::Result<()> {
    let mut files = archive::log_files(directory)?;
    files.retain(|path| path.file_name().is_some_and(|name| name != "app.log"));
    files.sort();
    let excess = files.len().saturating_sub(MAX_FILES - 1);
    for path in files.into_iter().take(excess) {
        std::fs::remove_file(path)?;
    }
    Ok(())
}

fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("unnamed");
        let message = info
            .payload()
            .downcast_ref::<&str>()
            .copied()
            .or_else(|| info.payload().downcast_ref::<String>().map(String::as_str))
            .unwrap_or("non-string panic payload");
        let location = info
            .location()
            .map(|location| {
                format!(
                    "{}:{}:{}",
                    location.file(),
                    location.line(),
                    location.column()
                )
            })
            .unwrap_or_else(|| "unknown".into());
        let backtrace = std::backtrace::Backtrace::force_capture();
        log::error!(target: "app_lib::diagnostics::panic", "panic message={message:?} location={location} thread={name:?} backtrace={backtrace}");
        log::logger().flush();
        previous(info);
    }));
}

pub fn plugin() -> TauriPlugin<Wry> {
    tauri::plugin::Builder::new("diagnostics")
        .setup(|app, _| {
            let header = LaunchHeader::current(app);
            let home = app.path().home_dir()?.to_string_lossy().into_owned();
            let directory = app.path().app_log_dir()?;
            let snapshot_lock = Arc::new(Mutex::new(()));
            let recorder = Arc::new(Mutex::new(super::recorder::Recorder::new(directory.clone())));
            let started = std::time::Instant::now();
            let format_header = header.clone();
            let format_home = home.clone();
            let (_plugin, level, inner) = tauri_plugin_log::Builder::new()
                .clear_targets()
                .target(Target::new(TargetKind::Stdout))
                .target(Target::new(TargetKind::Webview))
                .target(Target::new(TargetKind::LogDir { file_name: Some("app".into()) }))
                .rotation_strategy(RotationStrategy::KeepSome(5))
                .max_file_size(MAX_FILE_BYTES as u128)
                .level(log::LevelFilter::Info)

                .format(move |out, message, record| {
                    out.finish(format_args!("{}", format_line(&timestamp(), record.level(), record.target(), &format_header, &message.to_string(), &format_home)))
                })
                .split(app)?;
            retain_logs(&directory)?;
            let inner = RetainedLogger { inner, directory };
            let launch = format!("LAUNCH {}", serde_json::to_string(&header)?);
            let launch_line = format_line(&timestamp(), log::Level::Info, "app_lib::diagnostics", &header, &launch, &home);
            recorder.lock().unwrap_or_else(|error| error.into_inner()).record(&launch_line, false, started.elapsed())?;
            inner.log(&Record::builder().level(log::Level::Info).target("app_lib::diagnostics").args(format_args!("{launch}")).build());
            use tracing_subscriber::prelude::*;
            tracing::subscriber::set_global_default(tracing_subscriber::registry().with(super::tracing_layer::FlightLayer {
                inner: Box::new(inner), recorder: recorder.clone(), snapshot_lock: snapshot_lock.clone(), header: header.clone(), home: home.clone(), started,
            }))?;
            let _ = level;
            tauri_plugin_log::attach_logger(log::LevelFilter::Trace, Box::new(super::tracing_layer::LogBridge))?;

            install_panic_hook();
            app.manage(Diagnostics { header, home, snapshot_lock, recorder, started });
            super::crash_reports::setup(app)?;
            Ok(())
        })
        .on_webview_ready(|webview| super::webview_crashes::watch(webview))
        .build()
}