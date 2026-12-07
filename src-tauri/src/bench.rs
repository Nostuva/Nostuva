//! Benchmark hooks, compiled only with the `bench` Cargo feature.
//! An external benchmark driver writes `bench/plan.json` into the app config dir of an
//! isolated `com.nostuva.bench` install; the in-app runner (`src/lib/bench/`) reads it, reports
//! progress and writes `bench/result.json`, then the app exits.

use serde_json::Value;
use std::io::Write;
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

pub const IDENTIFIER: &str = "com.nostuva.bench";

/// A bench build must never open a real or preview library.
pub fn guard(config: &tauri::Config) {
    if config.identifier != IDENTIFIER {
        eprintln!(
            "Bench build refused: identifier is {}, expected {IDENTIFIER}",
            config.identifier
        );
        std::process::exit(1);
    }
}

fn bench_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|e| e.to_string())?
        .join("bench");
    if !dir.components().any(|part| part.as_os_str() == IDENTIFIER) {
        return Err("Bench directory is outside the bench identifier".into());
    }
    Ok(dir)
}

/// Returns the plan, or null when no run was requested. Resizes the main window first so every
/// run measures the same viewport.
#[tauri::command]
pub async fn bench_plan(app: AppHandle) -> Result<Value, String> {
    let path = bench_dir(&app)?.join("plan.json");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Ok(Value::Null);
    };
    let plan: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    if let (Some(width), Some(height), Some(window)) = (
        plan["window"]["width"].as_f64(),
        plan["window"]["height"].as_f64(),
        app.get_webview_window("main"),
    ) {
        window
            .set_size(tauri::LogicalSize::new(width, height))
            .map_err(|e| e.to_string())?;
        let _ = window.set_focus();
    }
    Ok(plan)
}

static PROGRESS: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Appends one JSON line to `bench/progress.jsonl`, which the driver follows for phase marks.
/// Commands run concurrently, so each line is written whole under a lock.
#[tauri::command]
pub async fn bench_progress(app: AppHandle, entry: Value) -> Result<(), String> {
    let dir = bench_dir(&app)?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let line = format!("{entry}\n");
    let _guard = PROGRESS.lock().map_err(|e| e.to_string())?;
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("progress.jsonl"))
        .and_then(|mut file| file.write_all(line.as_bytes()))
        .map_err(|e| e.to_string())
}

/// Writes the result atomically and exits the app.
#[tauri::command]
pub async fn bench_finish(app: AppHandle, result: Value) -> Result<(), String> {
    let dir = bench_dir(&app)?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let partial = dir.join("result.json.partial");
    std::fs::write(
        &partial,
        serde_json::to_vec_pretty(&result).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    std::fs::rename(&partial, dir.join("result.json")).map_err(|e| e.to_string())?;
    app.exit(0);
    Ok(())
}
