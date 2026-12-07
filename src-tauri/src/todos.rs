use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sqlx::{Row, SqlitePool};
use tauri::AppHandle;

use crate::db;
use crate::veil;

const TASK_STATE_PENDING: &str = "pending";
const TASK_STATE_COMPLETED: &str = "completed";
const TASK_STATE_CANCELED: &str = "canceled";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskItem {
    pub id: String,
    pub position: i32,
    pub text: String,
    pub state: String,
    pub comment: Option<String>,
    pub completed_count: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskItemInspection {
    pub total: i32,
    pub actionable: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResetSummary {
    pub target_scope: String,
    pub matched_task_count: i32,
    pub reset_task_count: i32,
    pub skipped_task_count: i32,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn generate_id() -> String {
    uuid::Uuid::new_v4().to_string().replace('-', "")
}

fn is_valid_state(state: &str) -> bool {
    matches!(
        state,
        TASK_STATE_PENDING | TASK_STATE_COMPLETED | TASK_STATE_CANCELED
    )
}

fn normalize_state_from_attrs(attrs: &Map<String, Value>) -> String {
    if let Some(Value::String(state)) = attrs.get("state") {
        if is_valid_state(state) {
            return state.clone();
        }
    }
    if attrs
        .get("checked")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        return TASK_STATE_COMPLETED.to_string();
    }
    TASK_STATE_PENDING.to_string()
}

fn state_to_checked(state: &str) -> bool {
    state == TASK_STATE_COMPLETED
}

pub fn extract_task_items(body: &str) -> Vec<TaskItem> {
    let Ok(json) = serde_json::from_str::<Value>(body) else {
        return Vec::new();
    };

    let mut items = Vec::new();
    let mut position = 0i32;
    walk_task_items(&json, &mut items, &mut position);
    items
}

fn walk_task_items(node: &Value, items: &mut Vec<TaskItem>, position: &mut i32) {
    match node {
        Value::Object(map) => {
            if map.get("type").and_then(Value::as_str) == Some("taskItem") {
                let attrs = map.get("attrs").and_then(Value::as_object);
                let id = attrs
                    .and_then(|a| a.get("id"))
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .unwrap_or_default();
                let state = attrs
                    .map(normalize_state_from_attrs)
                    .unwrap_or_else(|| TASK_STATE_PENDING.to_string());
                let comment = attrs
                    .and_then(|a| a.get("comment"))
                    .and_then(Value::as_str)
                    .map(str::to_string);
                let completed_count = attrs
                    .and_then(|a| a.get("completedCount"))
                    .and_then(Value::as_i64)
                    .unwrap_or(0);
                let text = extract_text_from_node(node);
                items.push(TaskItem {
                    id,
                    position: *position,
                    text,
                    state,
                    comment,
                    completed_count,
                });
                *position += 1;
            }
            if let Some(content) = map.get("content") {
                if let Value::Array(children) = content {
                    for child in children {
                        walk_task_items(child, items, position);
                    }
                }
            }
        }
        Value::Array(children) => {
            for child in children {
                walk_task_items(child, items, position);
            }
        }
        _ => {}
    }
}

fn extract_text_from_node(node: &Value) -> String {
    let mut parts = Vec::new();
    collect_text(node, &mut parts);
    parts.join(" ").trim().to_string()
}

fn chip_text(map: &Map<String, Value>) -> Option<String> {
    let attrs = map.get("attrs")?;
    match map.get("type")?.as_str()? {
        "dateChip" => attrs.get("label")?.as_str().map(str::to_string),
        "tagChip" => Some(format!("#{}", attrs.get("name")?.as_str()?)),
        _ => None,
    }
}

fn collect_text(node: &Value, parts: &mut Vec<String>) {
    match node {
        Value::Object(map) => {
            if let Some(Value::String(text)) = map.get("text") {
                if veil::is_veiled(map) {
                    if parts.last().map(String::as_str) != Some(veil::MASK) {
                        parts.push(veil::MASK.to_string());
                    }
                } else if !text.trim().is_empty() {
                    parts.push(text.clone());
                }
            }
            if let Some(text) = chip_text(map) {
                parts.push(text);
            }
            if let Some(Value::Array(content)) = map.get("content") {
                for child in content {
                    collect_text(child, parts);
                }
            }
        }
        Value::Array(children) => {
            for child in children {
                collect_text(child, parts);
            }
        }
        _ => {}
    }
}

pub fn inspect_task_items(body: &str) -> TaskItemInspection {
    let items = extract_task_items(body);
    let total = items.len() as i32;
    let actionable = items
        .iter()
        .filter(|i| i.state == TASK_STATE_COMPLETED || i.state == TASK_STATE_CANCELED)
        .count() as i32;
    TaskItemInspection { total, actionable }
}

fn normalize_task_attrs(attrs: &mut Map<String, Value>) -> bool {
    let mut changed = false;

    if attrs
        .get("id")
        .and_then(Value::as_str)
        .map(str::is_empty)
        .unwrap_or(true)
    {
        attrs.insert("id".to_string(), Value::String(generate_id()));
        changed = true;
    }

    let state = normalize_state_from_attrs(attrs);
    if attrs.get("state").and_then(Value::as_str) != Some(state.as_str()) {
        attrs.insert("state".to_string(), Value::String(state.clone()));
        changed = true;
    }

    let checked = state_to_checked(&state);
    if attrs.get("checked").and_then(Value::as_bool) != Some(checked) {
        attrs.insert("checked".to_string(), Value::Bool(checked));
        changed = true;
    }

    changed
}

fn normalize_task_nodes(node: &mut Value) -> bool {
    let mut changed = false;
    match node {
        Value::Object(map) => {
            if map.get("type").and_then(Value::as_str) == Some("taskItem") {
                let attrs = if let Some(Value::Object(attrs)) = map.get_mut("attrs") {
                    attrs
                } else {
                    let attrs = Map::new();
                    map.insert("attrs".to_string(), Value::Object(attrs));
                    map.get_mut("attrs")
                        .and_then(Value::as_object_mut)
                        .expect("attrs just inserted")
                };
                if normalize_task_attrs(attrs) {
                    changed = true;
                }
            }
            if let Some(Value::Array(children)) = map.get_mut("content") {
                for child in children {
                    if normalize_task_nodes(child) {
                        changed = true;
                    }
                }
            }
        }
        Value::Array(children) => {
            for child in children {
                if normalize_task_nodes(child) {
                    changed = true;
                }
            }
        }
        _ => {}
    }
    changed
}

pub fn normalize_task_body(body: &str) -> (String, bool) {
    let Ok(mut json) = serde_json::from_str::<Value>(body) else {
        return (body.to_string(), false);
    };
    let changed = normalize_task_nodes(&mut json);
    if !changed {
        return (body.to_string(), false);
    }
    (
        serde_json::to_string(&json).unwrap_or_else(|_| body.to_string()),
        true,
    )
}

fn reset_task_ids_in_body(body: &str, task_ids: &[String]) -> String {
    let Ok(mut json) = serde_json::from_str::<Value>(body) else {
        return body.to_string();
    };
    reset_task_nodes(&mut json, task_ids);
    serde_json::to_string(&json).unwrap_or_else(|_| body.to_string())
}

fn reset_task_nodes(node: &mut Value, task_ids: &[String]) {
    match node {
        Value::Object(map) => {
            if map.get("type").and_then(Value::as_str) == Some("taskItem") {
                if let Some(Value::Object(attrs)) = map.get_mut("attrs") {
                    let id = attrs.get("id").and_then(Value::as_str).unwrap_or_default();
                    if task_ids.iter().any(|tid| tid == id) {
                        attrs.insert(
                            "state".to_string(),
                            Value::String(TASK_STATE_PENDING.to_string()),
                        );
                        attrs.insert("checked".to_string(), Value::Bool(false));
                    }
                }
            }
            if let Some(Value::Array(children)) = map.get_mut("content") {
                for child in children {
                    reset_task_nodes(child, task_ids);
                }
            }
        }
        Value::Array(children) => {
            for child in children {
                reset_task_nodes(child, task_ids);
            }
        }
        _ => {}
    }
}

pub async fn sync_memory_tasks_inner(pool: &SqlitePool, memory_id: &str) -> Result<(), String> {
    // body IS NOT NULL: locked-space memories have their body nulled; skip them.
    let body: Option<String> = sqlx::query_scalar(
        "SELECT body FROM memories WHERE id = $1 AND deleted_at IS NULL AND body IS NOT NULL",
    )
    .bind(memory_id)
    .fetch_optional(pool)
    .await
    .map_err(|e| format!("Failed to load memory body: {e}"))?;

    let Some(body) = body else {
        return Ok(());
    };

    let (normalized_body, body_changed) = normalize_task_body(&body);
    if body_changed {
        let now = now_ms();
        sqlx::query(
            "UPDATE memories SET body = $1, updated_at = $2 WHERE id = $3 AND deleted_at IS NULL",
        )
        .bind(&normalized_body)
        .bind(now)
        .bind(memory_id)
        .execute(pool)
        .await
        .map_err(|e| format!("Failed to update normalized task body: {e}"))?;
    }

    let items = extract_task_items(&normalized_body);
    let now = now_ms();
    let active_ids: Vec<String> = items.iter().map(|i| i.id.clone()).collect();

    for item in &items {
        sqlx::query(
            r#"INSERT INTO memory_task_items
               (id, memory_id, position, text, state, comment, completed_count, deleted_at,
                last_transition_at, created_at, updated_at)
               VALUES ($1, $2, $3, $4, $5, $6, $7, NULL, $8, $8, $8)
               ON CONFLICT(id) DO UPDATE SET
                 memory_id = excluded.memory_id,
                 position = excluded.position,
                 text = excluded.text,
                 state = excluded.state,
                 comment = excluded.comment,
                 completed_count = excluded.completed_count,
                 deleted_at = NULL,
                 last_transition_at = CASE
                   WHEN memory_task_items.state != excluded.state THEN excluded.last_transition_at
                   ELSE memory_task_items.last_transition_at
                 END,
                 updated_at = excluded.updated_at"#,
        )
        .bind(&item.id)
        .bind(memory_id)
        .bind(item.position)
        .bind(&item.text)
        .bind(&item.state)
        .bind(&item.comment)
        .bind(item.completed_count)
        .bind(now)
        .execute(pool)
        .await
        .map_err(|e| format!("Failed to upsert task item: {e}"))?;
    }

    if active_ids.is_empty() {
        sqlx::query(
            "UPDATE memory_task_items SET deleted_at = $1, updated_at = $1
             WHERE memory_id = $2 AND deleted_at IS NULL",
        )
        .bind(now)
        .bind(memory_id)
        .execute(pool)
        .await
        .map_err(|e| format!("Failed to archive task items: {e}"))?;
    } else {
        let placeholders = active_ids
            .iter()
            .enumerate()
            .map(|(i, _)| format!("${}", i + 3))
            .collect::<Vec<_>>()
            .join(", ");
        let query = format!(
            "UPDATE memory_task_items SET deleted_at = $1, updated_at = $1
             WHERE memory_id = $2 AND deleted_at IS NULL AND id NOT IN ({placeholders})"
        );
        let mut q = sqlx::query(&query).bind(now).bind(memory_id);
        for id in &active_ids {
            q = q.bind(id);
        }
        q.execute(pool)
            .await
            .map_err(|e| format!("Failed to archive missing task items: {e}"))?;
    }

    Ok(())
}

#[tauri::command]
pub async fn sync_memory_tasks(app: AppHandle, memory_id: String) -> Result<(), String> {
    let pool = db::get_pool(&app)?;
    sync_memory_tasks_inner(&pool, &memory_id).await
}

pub async fn reset_todo_targets(
    pool: &SqlitePool,
    memory_id: &str,
    target_scope: &str,
    task_item_ids: Option<Vec<String>>,
    source: &str,
    schedule_id: Option<&str>,
    occurrence_id: Option<&str>,
) -> Result<ResetSummary, String> {
    let mut tx = pool
        .begin()
        .await
        .map_err(|e| format!("Failed to start reset transaction: {e}"))?;

    // body IS NOT NULL: locked-space memories have their body nulled; treat a
    // scheduled reset against them as a no-op instead of retrying forever.
    let body: Option<String> = sqlx::query_scalar(
        "SELECT body FROM memories WHERE id = $1 AND deleted_at IS NULL AND body IS NOT NULL",
    )
    .bind(memory_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|e| format!("Failed to load memory body: {e}"))?;

    let Some(body) = body else {
        return Ok(ResetSummary {
            target_scope: target_scope.to_string(),
            matched_task_count: 0,
            reset_task_count: 0,
            skipped_task_count: 0,
        });
    };

    let task_ids_slice = task_item_ids.as_deref();
    let rows = {
        let raw_rows = if let Some(ids) = task_ids_slice {
            if ids.is_empty() {
                Vec::new()
            } else {
                let placeholders = ids
                    .iter()
                    .enumerate()
                    .map(|(i, _)| format!("${}", i + 2))
                    .collect::<Vec<_>>()
                    .join(", ");
                let query = format!(
                    "SELECT id, state, comment FROM memory_task_items
                     WHERE memory_id = $1 AND deleted_at IS NULL AND id IN ({placeholders})"
                );
                let mut q = sqlx::query(&query).bind(memory_id);
                for id in ids {
                    q = q.bind(id);
                }
                q.fetch_all(&mut *tx)
                    .await
                    .map_err(|e| format!("Failed to load targeted task items: {e}"))?
            }
        } else {
            sqlx::query(
                "SELECT id, state, comment FROM memory_task_items
                 WHERE memory_id = $1 AND deleted_at IS NULL
                 ORDER BY position ASC",
            )
            .bind(memory_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| format!("Failed to load memory task items: {e}"))?
        };

        raw_rows
            .iter()
            .map(|row| {
                (
                    row.get::<String, _>("id"),
                    row.get::<String, _>("state"),
                    row.get::<Option<String>, _>("comment"),
                )
            })
            .collect::<Vec<_>>()
    };
    let matched_task_count = rows.len() as i32;

    let reset_rows: Vec<(String, String, Option<String>)> = rows
        .into_iter()
        .filter(|(_, state, _)| state == TASK_STATE_COMPLETED || state == TASK_STATE_CANCELED)
        .collect();

    let reset_task_count = reset_rows.len() as i32;
    let skipped_task_count = matched_task_count - reset_task_count;

    if reset_task_count == 0 {
        return Ok(ResetSummary {
            target_scope: target_scope.to_string(),
            matched_task_count,
            reset_task_count: 0,
            skipped_task_count,
        });
    }

    let now = now_ms();
    let event_id = generate_id();
    sqlx::query(
        r#"INSERT INTO todo_reset_events
           (id, memory_id, target_scope, source, schedule_id, occurrence_id, reset_at, created_at, updated_at)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $7, $7)"#,
    )
    .bind(&event_id)
    .bind(memory_id)
    .bind(target_scope)
    .bind(source)
    .bind(schedule_id)
    .bind(occurrence_id)
    .bind(now)
    .execute(&mut *tx)
    .await
    .map_err(|e| format!("Failed to insert reset event: {e}"))?;

    let reset_ids: Vec<String> = reset_rows.iter().map(|(id, _, _)| id.clone()).collect();

    for (task_id, previous_state, comment) in &reset_rows {
        sqlx::query(
            r#"INSERT INTO todo_reset_event_tasks
               (event_id, task_item_id, memory_id, previous_state, next_state, task_comment)
               VALUES ($1, $2, $3, $4, 'pending', $5)"#,
        )
        .bind(&event_id)
        .bind(task_id)
        .bind(memory_id)
        .bind(previous_state)
        .bind(comment)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("Failed to insert reset event task: {e}"))?;

        sqlx::query(
            r#"UPDATE memory_task_items
               SET state = 'pending', last_reset_at = $1, updated_at = $1
               WHERE id = $2"#,
        )
        .bind(now)
        .bind(task_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("Failed to update task item state: {e}"))?;
    }

    let updated_body = reset_task_ids_in_body(&body, &reset_ids);
    sqlx::query(
        "UPDATE memories SET body = $1, updated_at = $2 WHERE id = $3 AND deleted_at IS NULL",
    )
    .bind(&updated_body)
    .bind(now)
    .bind(memory_id)
    .execute(&mut *tx)
    .await
    .map_err(|e| format!("Failed to update memory body: {e}"))?;

    sqlx::query(
        r#"INSERT INTO todo_meta (memory_id, last_reset_at, created_at, updated_at)
           VALUES ($1, $2, $2, $2)
           ON CONFLICT(memory_id) DO UPDATE SET
             last_reset_at = excluded.last_reset_at,
             updated_at = excluded.updated_at"#,
    )
    .bind(memory_id)
    .bind(now)
    .execute(&mut *tx)
    .await
    .map_err(|e| format!("Failed to update todo_meta: {e}"))?;

    tx.commit()
        .await
        .map_err(|e| format!("Failed to commit reset transaction: {e}"))?;

    Ok(ResetSummary {
        target_scope: target_scope.to_string(),
        matched_task_count,
        reset_task_count,
        skipped_task_count,
    })
}

pub async fn reset_todo_memory(
    pool: &SqlitePool,
    memory_id: &str,
    source: &str,
    schedule_id: Option<&str>,
    occurrence_id: Option<&str>,
) -> Result<ResetSummary, String> {
    reset_todo_targets(
        pool,
        memory_id,
        "memory",
        None,
        source,
        schedule_id,
        occurrence_id,
    )
    .await
}

pub async fn reset_todo_tasks(
    pool: &SqlitePool,
    memory_id: &str,
    task_item_ids: Vec<String>,
    source: &str,
    schedule_id: Option<&str>,
    occurrence_id: Option<&str>,
) -> Result<ResetSummary, String> {
    reset_todo_targets(
        pool,
        memory_id,
        "tasks",
        Some(task_item_ids),
        source,
        schedule_id,
        occurrence_id,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inspects_actionable_task_items() {
        let body = r#"{"type":"doc","content":[{"type":"taskList","content":[
          {"type":"taskItem","attrs":{"id":"a","state":"completed"},"content":[{"type":"paragraph","content":[{"type":"text","text":"A"}]}]},
          {"type":"taskItem","attrs":{"id":"b","state":"pending"},"content":[{"type":"paragraph","content":[{"type":"text","text":"B"}]}]},
          {"type":"taskItem","attrs":{"id":"c","state":"canceled"},"content":[{"type":"paragraph","content":[{"type":"text","text":"C"}]}]}
        ]}]}"#;
        let inspection = inspect_task_items(body);
        assert_eq!(inspection.total, 3);
        assert_eq!(inspection.actionable, 2);
    }

    #[test]
    fn adds_state_and_id_to_checked_task_items() {
        let body = r#"{"type":"doc","content":[{"type":"taskItem","attrs":{"checked":true},"content":[]}]}"#;
        let (updated, changed) = normalize_task_body(body);
        assert!(changed);
        assert!(updated.contains("\"state\":\"completed\""));
        assert!(updated.contains("\"id\""));
    }

    #[test]
    fn resets_targeted_task_states() {
        let body = r#"{"type":"doc","content":[
          {"type":"taskItem","attrs":{"id":"a","state":"completed","checked":true},"content":[]},
          {"type":"taskItem","attrs":{"id":"b","state":"canceled","checked":false},"content":[]}
        ]}"#;
        let updated = reset_task_ids_in_body(body, &["a".to_string()]);
        assert!(updated.contains("\"id\":\"a\",\"state\":\"pending\""));
        assert!(updated.contains("\"id\":\"b\",\"state\":\"canceled\""));
    }

    #[test]
    fn task_text_keeps_date_and_tag_chips() {
        let body = r#"{"type":"doc","content":[{"type":"taskList","content":[
          {"type":"taskItem","attrs":{"id":"a","state":"pending"},"content":[{"type":"paragraph","content":[
            {"type":"text","text":"Pay rent"},
            {"type":"dateChip","attrs":{"date":"2026-10-15","label":"Oct 15, 2026"}},
            {"type":"tagChip","attrs":{"name":"home"}}
          ]}]}
        ]}]}"#;
        let items = extract_task_items(body);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].text, "Pay rent Oct 15, 2026 #home");
    }

    #[test]
    fn veiled_task_text_is_masked() {
        let body = r#"{"type":"doc","content":[{"type":"taskList","content":[
          {"type":"taskItem","attrs":{"id":"a","state":"pending"},"content":[{"type":"paragraph","content":[
            {"type":"text","text":"Pay"},
            {"type":"text","text":"the landlord","marks":[{"type":"veil","attrs":{"id":"v"}},{"type":"bold"}]},
            {"type":"text","text":" now","marks":[{"type":"veil","attrs":{"id":"v"}}]}
          ]}]}
        ]}]}"#;
        let items = extract_task_items(body);
        assert_eq!(items[0].text, "Pay \u{2592}\u{2592}\u{2592}");
    }
}
