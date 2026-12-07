use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;
use serde_json::{json, Value};
use tauri::{App, Manager};

use super::args::Args;
use super::dispatch;
use super::output;
use crate::sync::foreground::AppForeground;

const POLL: Duration = Duration::from_millis(100);

#[derive(Deserialize)]
struct Request {
    argv: Vec<String>,
}

pub fn take_over_startup(app: &mut App) -> Result<bool, Box<dyn std::error::Error>> {
    let foreground = AppForeground::new();
    output::follow_app_foreground(foreground.subscribe());
    app.manage(foreground);
    let home = app.path().app_data_dir()?;
    let control = home.join("probe-control");
    std::fs::create_dir_all(&control)?;
    std::fs::write(control.join("home.txt"), home.to_string_lossy().as_bytes())?;
    output::append_events_to(&control.join("events.jsonl"))?;
    output::event(json!({"event": "process_started", "home": home.to_string_lossy()}));
    tauri::async_runtime::spawn(serve_requests(control));
    Ok(true)
}

async fn serve_requests(control: PathBuf) {
    loop {
        tokio::time::sleep(POLL).await;
        let Ok(entries) = std::fs::read_dir(&control) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("req") {
                continue;
            }
            let claimed = path.with_extension("running");
            if std::fs::rename(&path, &claimed).is_err() {
                continue;
            }
            tauri::async_runtime::spawn(answer(claimed));
        }
    }
}

async fn answer(claimed: PathBuf) {
    let reply = match std::fs::read(&claimed)
        .map_err(|e| e.to_string())
        .and_then(|bytes| serde_json::from_slice::<Request>(&bytes).map_err(|e| e.to_string()))
    {
        Ok(request) => match dispatch(&Args::from_words(request.argv)).await {
            Ok(result) => json!({"ok": true, "result": result}),
            Err(error) => json!({"ok": false, "error": error}),
        },
        Err(error) => json!({"ok": false, "error": error}),
    };
    write_reply(&claimed, &reply);
}

fn write_reply(claimed: &Path, reply: &Value) {
    let pending = claimed.with_extension("out.tmp");
    if std::fs::write(&pending, reply.to_string()).is_ok() {
        let _ = std::fs::rename(&pending, claimed.with_extension("out"));
    }
    let _ = std::fs::remove_file(claimed);
}
