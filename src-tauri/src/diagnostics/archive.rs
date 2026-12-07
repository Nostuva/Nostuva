use super::{redact_home, timestamp, Diagnostics, MAX_FILES, MAX_FILE_BYTES};
use serde::Serialize;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};

fn is_log_name(name: &str) -> bool {
    if name == "app.log" {
        return true;
    }
    let name = name.strip_suffix(".bak").unwrap_or(name);
    name.strip_prefix("app_")
        .and_then(|name| name.strip_suffix(".log"))
        .is_some_and(|date| {
            date.len() == 19
                && chrono::NaiveDateTime::parse_from_str(date, "%Y-%m-%d_%H-%M-%S").is_ok()
        })
}

pub(super) fn log_files(directory: &Path) -> std::io::Result<Vec<PathBuf>> {
    std::fs::read_dir(directory)?
        .filter_map(|entry| match entry {
            Ok(entry) => match entry.file_type() {
                Ok(kind)
                    if kind.is_file() && entry.file_name().to_str().is_some_and(is_log_name) =>
                {
                    Some(Ok(entry.path()))
                }
                Ok(_) => None,
                Err(error) => Some(Err(error)),
            },
            Err(error) => Some(Err(error)),
        })
        .collect()
}

#[derive(Serialize)]
struct LogFile {
    name: String,
    size: usize,
}

pub(super) fn snapshot(
    state: &Diagnostics,
    directory: &Path,
) -> Result<Vec<u8>, Box<dyn std::error::Error + Send + Sync>> {
    snapshot_with_dumps(state, directory, None)
}

pub(super) fn snapshot_with_dumps(
    state: &Diagnostics,
    directory: &Path,
    dumps: Option<&Path>,
) -> Result<Vec<u8>, Box<dyn std::error::Error + Send + Sync>> {
    let _guard = state
        .snapshot_lock
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    log::logger().flush();
    let mut paths = log_files(directory)?;
    paths.sort();
    if paths.len() > MAX_FILES {
        return Err("Log retention exceeded the diagnostic file limit".into());
    }
    for name in super::recorder::EXTRA_FILES {
        let path = directory.join(name);
        if std::fs::symlink_metadata(&path).is_ok_and(|metadata| metadata.is_file()) {
            paths.push(path);
        }
    }
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let mut files = Vec::new();
    for path in paths {
        let mut raw = Vec::new();
        std::fs::File::open(&path)?
            .take(MAX_FILE_BYTES + 1)
            .read_to_end(&mut raw)?;
        if raw.len() as u64 > MAX_FILE_BYTES {
            return Err("A log exceeds the diagnostic size limit".into());
        }
        let text = redact_home(&String::from_utf8_lossy(&raw), &state.home);
        let name = path
            .file_name()
            .ok_or("Missing log name")?
            .to_str()
            .ok_or("Invalid log name")?
            .to_string();
        zip.start_file(&name, options)?;
        zip.write_all(text.as_bytes())?;
        files.push(LogFile {
            name,
            size: text.len(),
        });
    }
    if let Some(dumps) = dumps.filter(|path| path.exists()) {
        let mut paths: Vec<_> = std::fs::read_dir(dumps)?
            .filter_map(Result::ok)
            .filter(|entry| {
                entry.file_type().is_ok_and(|kind| kind.is_file())
                    && entry
                        .path()
                        .extension()
                        .is_some_and(|extension| extension == "dmp")
            })
            .filter(|entry| {
                entry
                    .metadata()
                    .is_ok_and(|metadata| metadata.len() <= 64 * 1024 * 1024)
            })
            .map(|entry| entry.path())
            .collect();
        paths.sort();
        for (index, path) in paths.into_iter().take(3).enumerate() {
            let mut raw = Vec::new();
            std::fs::File::open(path)?
                .take(64 * 1024 * 1024 + 1)
                .read_to_end(&mut raw)?;
            if raw.len() > 64 * 1024 * 1024 {
                continue;
            }
            let name = format!("local-crashes/crash-{}.dmp", index + 1);
            zip.start_file(&name, options)?;
            zip.write_all(&raw)?;
            files.push(LogFile {
                name,
                size: raw.len(),
            });
        }
    }
    let manifest = serde_json::json!({
        "generated_at": timestamp(),
        "launch": state.header,
        "files": files,
        "flight_recorder": { "capacity_bytes": super::recorder::BUFFER_BYTES, "failure_window_seconds": 10 },
        "trace_mode": state.recorder.lock().unwrap_or_else(|error| error.into_inner()).status(state.started.elapsed()),
        "privacy": "App logs and local crash dumps, if any. Dumps can contain private memory. Review before sharing. Nothing uploaded.",
    });
    zip.start_file("manifest.json", options)?;
    zip.write_all(serde_json::to_string_pretty(&manifest)?.as_bytes())?;
    Ok(zip.finish()?.into_inner())
}
