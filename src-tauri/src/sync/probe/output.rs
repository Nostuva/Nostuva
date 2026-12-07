use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;
use tokio::sync::watch;

static EVENT_FILE: OnceLock<Mutex<File>> = OnceLock::new();
static APP_FOREGROUND: OnceLock<watch::Receiver<bool>> = OnceLock::new();
static ALWAYS_FOREGROUND: OnceLock<watch::Sender<bool>> = OnceLock::new();

#[cfg(target_os = "android")]
pub fn append_events_to(path: &Path) -> std::io::Result<()> {
    let file = OpenOptions::new().create(true).append(true).open(path)?;
    let _ = EVENT_FILE.set(Mutex::new(file));
    Ok(())
}

#[cfg(target_os = "android")]
pub fn follow_app_foreground(receiver: watch::Receiver<bool>) {
    let _ = APP_FOREGROUND.set(receiver);
}

pub fn foreground() -> watch::Receiver<bool> {
    if let Some(receiver) = APP_FOREGROUND.get() {
        return receiver.clone();
    }
    ALWAYS_FOREGROUND
        .get_or_init(|| watch::channel(true).0)
        .subscribe()
}

pub fn event(mut fields: Value) {
    if let Some(object) = fields.as_object_mut() {
        object.insert("pid".to_string(), std::process::id().into());
        object.insert("unixMs".to_string(), unix_ms().into());
    }
    let line = fields.to_string();
    println!("{line}");
    if let Some(file) = EVENT_FILE.get() {
        let mut file = file.lock().unwrap_or_else(|p| p.into_inner());
        let _ = writeln!(file, "{line}");
    }
}

fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or_default()
}
