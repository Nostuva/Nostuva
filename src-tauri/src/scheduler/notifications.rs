use std::path::{Path, PathBuf};

use sqlx::{Row, SqlitePool};
use tauri::AppHandle;
use tauri_plugin_notification::NotificationExt;

use crate::db;
use crate::todos::{extract_task_items, ResetSummary};
use crate::veil;

pub const CHANNEL_REMINDERS: &str = "reminders";
pub const CHANNEL_TODO_RESET: &str = "todo-reset";

pub fn init_channels(_app: &AppHandle) {
    log::debug!("Notification channels configured: {CHANNEL_REMINDERS}, {CHANNEL_TODO_RESET}");
}

pub struct NotificationContent {
    pub title: String,
    pub body: String,
    pub attachment_path: Option<PathBuf>,
}

pub struct OutgoingNotification {
    pub memory_id: Option<String>,
    pub channel: String,
    pub title: String,
    pub body: String,
    pub icon: Option<PathBuf>,
}

pub trait NotificationSink: Send + Sync {
    fn show(&self, notification: &OutgoingNotification) -> Result<(), String>;
}

pub struct AppSink {
    #[cfg_attr(target_os = "android", allow(dead_code))]
    app: AppHandle,
}

impl AppSink {
    pub fn new(app: &AppHandle) -> Self {
        Self { app: app.clone() }
    }
}

impl NotificationSink for AppSink {
    #[cfg(target_os = "android")]
    fn show(&self, notification: &OutgoingNotification) -> Result<(), String> {
        crate::scheduler::android_alarms::show_now(notification)
    }

    #[cfg(not(target_os = "android"))]
    fn show(&self, notification: &OutgoingNotification) -> Result<(), String> {
        let mut builder = self
            .app
            .notification()
            .builder()
            .channel_id(&notification.channel)
            .title(&notification.title)
            .body(&notification.body);
        if let Some(path) = &notification.icon {
            builder = builder.icon(path.to_string_lossy().to_string());
        }
        builder
            .show()
            .map_err(|e| format!("Failed to show notification: {e}"))
    }
}

pub fn channel_for_reminder(schedule_kind: &str, channel: &str) -> String {
    if schedule_kind == "todo_reset" {
        CHANNEL_REMINDERS.to_string()
    } else {
        channel.to_string()
    }
}

async fn load_memory_row(
    pool: &SqlitePool,
    memory_id: &str,
) -> Result<(String, Option<String>, Option<String>), String> {
    let row = sqlx::query(
        "SELECT type, title, body FROM memories WHERE id = $1 AND deleted_at IS NULL LIMIT 1",
    )
    .bind(memory_id)
    .fetch_optional(pool)
    .await
    .map_err(|e| format!("Failed to load memory: {e}"))?
    .ok_or_else(|| format!("Memory not found: {memory_id}"))?;

    Ok((row.get("type"), row.get("title"), row.get("body")))
}

pub(crate) async fn first_attachment_thumb_relpath(
    pool: &SqlitePool,
    memory_id: &str,
) -> Result<Option<String>, String> {
    let row = sqlx::query(
        r#"SELECT at.storage_relpath
           FROM memory_attachments ma
           JOIN attachment_thumbs at ON at.attachment_id = ma.attachment_id
           WHERE ma.memory_id = $1
             AND NOT EXISTS (SELECT 1 FROM held_attachments h WHERE h.attachment_id = ma.attachment_id)
           ORDER BY ma.position ASC, ma.created_at ASC
           LIMIT 1"#,
    )
    .bind(memory_id)
    .fetch_optional(pool)
    .await
    .map_err(|e| format!("Failed to load attachment thumb: {e}"))?;
    Ok(row.map(|row| row.get("storage_relpath")))
}

async fn first_attachment_thumb(
    pool: &SqlitePool,
    attachments_dir: Option<&Path>,
    memory_id: &str,
) -> Result<Option<PathBuf>, String> {
    let Some(relpath) = first_attachment_thumb_relpath(pool, memory_id).await? else {
        return Ok(None);
    };
    Ok(attachments_dir.map(|dir| dir.join(relpath)))
}

fn task_state_mark(state: &str) -> &'static str {
    match state {
        "completed" => "✓ ",
        "canceled" => "Canceled: ",
        _ => "",
    }
}

fn note_excerpt(body: Option<&str>) -> String {
    let Some(body) = body else {
        return String::new();
    };
    let items = extract_task_items(body);
    if !items.is_empty() {
        return items
            .iter()
            .map(|item| format!("{}{}", task_state_mark(&item.state), item.text))
            .collect::<Vec<_>>()
            .join("\n");
    }
    crate::vault_session::plain_text_of_body(&veil::mask_body(body))
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(180)
        .collect()
}

#[cfg(test)]
mod excerpt_tests {
    use super::note_excerpt;

    #[test]
    fn ordinary_note_notifications_show_words_instead_of_document_json() {
        let body = r#"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"First line"}]},{"type":"paragraph","content":[{"type":"text","text":"Second line"}]}]}"#;
        assert_eq!(note_excerpt(Some(body)), "First line Second line");
    }

    #[test]
    fn ordinary_note_notifications_keep_veiled_words_hidden() {
        let body = r#"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"Visible "},{"type":"text","text":"private words","marks":[{"type":"veil"}]}]}]}"#;
        assert_eq!(note_excerpt(Some(body)), "Visible ▒▒▒");
    }
}

pub async fn build_content(
    pool: &SqlitePool,
    attachments_dir: Option<&Path>,
    memory_id: &str,
    content_mode: &str,
    custom_title: Option<&str>,
    custom_body: Option<&str>,
) -> Result<NotificationContent, String> {
    let (memory_type, title, body) = load_memory_row(pool, memory_id).await?;
    let default_title = title.unwrap_or_else(|| "Nostuva".to_string());

    match content_mode {
        "custom" => Ok(NotificationContent {
            title: custom_title.map(str::to_string).unwrap_or(default_title),
            body: custom_body.map(str::to_string).unwrap_or_default(),
            attachment_path: None,
        }),
        "media_thumbnail" => {
            let thumb = first_attachment_thumb(pool, attachments_dir, memory_id).await?;
            Ok(NotificationContent {
                title: default_title,
                body: custom_body
                    .map(str::to_string)
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "Reminder".to_string()),
                attachment_path: thumb,
            })
        }
        "note_excerpt" => Ok(NotificationContent {
            title: default_title,
            body: note_excerpt(body.as_deref()),
            attachment_path: None,
        }),
        _ => {
            let auto_body = match memory_type.as_str() {
                "voice" => "Voice note reminder".to_string(),
                "counter" => "Counter reminder".to_string(),
                "image" | "video" | "audio" => "Media reminder".to_string(),
                _ => note_excerpt(body.as_deref()),
            };
            let attachment_path = match memory_type.as_str() {
                "image" | "video" => {
                    first_attachment_thumb(pool, attachments_dir, memory_id).await?
                }
                _ => None,
            };
            Ok(NotificationContent {
                title: default_title,
                body: auto_body,
                attachment_path,
            })
        }
    }
}

pub async fn send_notification(
    app: &AppHandle,
    pool: &SqlitePool,
    memory_id: &str,
    channel: &str,
    content_mode: &str,
    custom_title: Option<&str>,
    custom_body: Option<&str>,
) -> Result<(), String> {
    let attachments_dir = db::get_attachments_dir(app).ok();
    let content = build_content(
        pool,
        attachments_dir.as_deref(),
        memory_id,
        content_mode,
        custom_title,
        custom_body,
    )
    .await?;

    AppSink::new(app).show(&OutgoingNotification {
        memory_id: Some(memory_id.to_string()),
        channel: channel.to_string(),
        title: content.title,
        body: content.body,
        icon: content.attachment_path,
    })
}

pub async fn send_todo_reset_success(
    app: &AppHandle,
    pool: &SqlitePool,
    memory_id: &str,
    summary: &ResetSummary,
) -> Result<(), String> {
    let body = if summary.reset_task_count > 0 {
        format!(
            "Reset {} task(s); {} skipped.",
            summary.reset_task_count, summary.skipped_task_count
        )
    } else {
        "No completed or canceled tasks to reset.".to_string()
    };
    send_notification(
        app,
        pool,
        memory_id,
        CHANNEL_TODO_RESET,
        "custom",
        Some("Todo reset"),
        Some(&body),
    )
    .await
}
