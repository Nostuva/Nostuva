use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

static HISTORY_LOCK: Mutex<()> = Mutex::new(());
const MAX_AGE_MS: i64 = 7 * 24 * 60 * 60 * 1000;
const MAX_EVENTS: usize = 200;

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Action {
    label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    href: Option<String>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ActivityEvent {
    id: String,
    kind: Kind,
    title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    detail: Option<String>,
    time: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    fix: Option<Action>,
    #[serde(skip_serializing_if = "Option::is_none")]
    undo: Option<Undo>,
    seen: bool,
    dismissed: bool,
    resolved: bool,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Silent,
    Note,
    Undo,
    Error,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Undo {
    Live,
    Expired,
    Undone,
}

fn path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_config_dir()
        .map_err(|error| error.to_string())?
        .join("activity.json"))
}

fn retain(events: &mut Vec<ActivityEvent>, now: i64) {
    events.retain(|event| event.time > now - MAX_AGE_MS && event.time <= now);
    events.sort_by(|a, b| b.time.cmp(&a.time));
    let mut ids = std::collections::HashSet::new();
    events.retain(|event| ids.insert(event.id.clone()));
    events.truncate(MAX_EVENTS);
}

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ActivityHistory {
    history: Vec<ActivityEvent>,
    pending: Vec<ActivityEvent>,
}

fn read(path: &Path) -> Result<ActivityHistory, String> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(ActivityHistory::default())
        }
        Err(error) => return Err(error.to_string()),
    };
    serde_json::from_slice(&bytes).map_err(|error| error.to_string())
}

fn write(path: &Path, events: &ActivityHistory) -> Result<(), String> {
    for event in events.history.iter().chain(events.pending.iter()) {
        if event.id.len() > 200
            || event.title.len() > 1024
            || event
                .detail
                .as_ref()
                .is_some_and(|value| value.len() > 65536)
        {
            return Err("Activity entry is too long".into());
        }
        if let Some(action) = &event.fix {
            if action.label.len() > 200
                || action.href.as_ref().is_some_and(|href| {
                    !href.starts_with('/') || href.starts_with("//") || href.len() > 2048
                })
            {
                return Err("Activity action must stay inside Nostuva".into());
            }
        }
    }
    let parent = path.parent().ok_or("Activity folder is missing")?;
    std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    let temporary = path.with_extension("json.tmp");
    let bytes = serde_json::to_vec(events).map_err(|error| error.to_string())?;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    use std::io::Write;
    let mut file = options
        .open(&temporary)
        .map_err(|error| error.to_string())?;
    file.write_all(&bytes).map_err(|error| error.to_string())?;
    file.sync_all().map_err(|error| error.to_string())?;
    std::fs::rename(&temporary, path).map_err(|error| error.to_string())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunningAnalysis {
    id: String,
    started_at: i64,
}

#[tauri::command]
pub async fn list_running_activity(app: AppHandle) -> Result<Vec<RunningAnalysis>, String> {
    let pool = crate::db::get_pool(&app)?;
    let rows = sqlx::query_as::<_, (String, i64)>(
        "SELECT id, COALESCE(started_at, created_at) FROM enrichment_jobs WHERE status = 'running'",
    )
    .fetch_all(&pool)
    .await
    .map_err(|error| error.to_string())?;
    Ok(rows
        .into_iter()
        .map(|(id, started_at)| RunningAnalysis { id, started_at })
        .collect())
}

#[tauri::command]
pub async fn load_activity_history(app: AppHandle) -> Result<ActivityHistory, String> {
    let _guard = HISTORY_LOCK.lock().map_err(|error| error.to_string())?;
    let path = path(&app)?;
    let mut events = read(&path)?;
    retain(&mut events.history, chrono::Utc::now().timestamp_millis());
    for event in &mut events.history {
        if matches!(event.undo, Some(Undo::Live)) {
            event.undo = Some(Undo::Expired);
        }
    }
    write(&path, &events)?;
    Ok(events)
}

#[tauri::command]
pub async fn save_activity_history(
    app: AppHandle,
    mut events: Vec<ActivityEvent>,
    mut pending: Vec<ActivityEvent>,
) -> Result<(), String> {
    let _guard = HISTORY_LOCK.lock().map_err(|error| error.to_string())?;
    retain(&mut events, chrono::Utc::now().timestamp_millis());
    pending
        .retain(|event| matches!(event.kind, Kind::Error) && !event.dismissed && !event.resolved);
    write(
        &path(&app)?,
        &ActivityHistory {
            history: events,
            pending,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(id: usize, time: i64) -> ActivityEvent {
        ActivityEvent {
            id: id.to_string(),
            kind: Kind::Silent,
            title: "Kept".into(),
            detail: None,
            time,
            fix: None,
            undo: None,
            seen: true,
            dismissed: false,
            resolved: false,
        }
    }

    #[test]
    fn retention_uses_both_limits_and_deduplicates() {
        let mut events: Vec<_> = (0..250)
            .map(|id| event(id, MAX_AGE_MS + id as i64))
            .collect();
        events.push(event(300, 0));
        events.push(event(249, MAX_AGE_MS + 249));
        retain(&mut events, MAX_AGE_MS + 250);
        assert_eq!(events.len(), MAX_EVENTS);
        assert_eq!(events[0].id, "249");
        assert!(!events.iter().any(|event| event.id == "300"));
    }

    #[test]
    fn local_history_round_trips_and_rejects_external_actions() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("activity.json");
        assert!(read(&path).unwrap().history.is_empty());
        let mut events = ActivityHistory {
            history: vec![event(1, 1234)],
            pending: Vec::new(),
        };
        write(&path, &events).unwrap();
        assert_eq!(read(&path).unwrap().history[0].time, 1234);
        events.history[0].fix = Some(Action {
            label: "Open".into(),
            href: Some("https://example.com".into()),
        });
        assert!(write(&path, &events).is_err());
        assert!(read(&path).unwrap().history[0].fix.is_none());
    }

    #[test]
    fn a_short_note_is_kept_beside_a_pending_error() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("activity.json");
        let saved: ActivityHistory = serde_json::from_value(serde_json::json!({
            "history": [
                { "id": "1", "kind": "note", "title": "Copied", "time": 2,
                  "seen": true, "dismissed": false, "resolved": false },
                { "id": "2", "kind": "error", "title": "Couldn't sync", "time": 1,
                  "seen": false, "dismissed": false, "resolved": false }
            ],
            "pending": [
                { "id": "2", "kind": "error", "title": "Couldn't sync", "time": 1,
                  "seen": false, "dismissed": false, "resolved": false }
            ]
        }))
        .unwrap();
        write(&path, &saved).unwrap();
        let read_back = serde_json::to_value(read(&path).unwrap().history).unwrap();
        assert_eq!(read_back[0]["kind"], "note");
        assert_eq!(read_back[1]["kind"], "error");
        assert_eq!(read(&path).unwrap().pending.len(), 1);
    }
}
