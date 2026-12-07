use sqlx::sqlite::SqliteRow;
use sqlx::Row;
use tauri::AppHandle;

use crate::db;
use crate::scheduler::engine::{
    insert_pending_occurrences, load_schedule_targets, OccurrenceContext,
};
use crate::scheduler::notifications::send_todo_reset_success;
use crate::scheduler::{sync_os_alarms, sync_os_alarms_for_new_schedule};
use crate::scheduler::recurrence::{generate_occurrences, ScheduleRule, HORIZON_DAYS};
use crate::structs::{
    MemoryScheduleRow, ScheduleDayInput, ScheduleOccurrenceRow, UpsertMemoryScheduleInput,
};
use crate::todos::{reset_todo_memory, reset_todo_tasks, ResetSummary};

fn now_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn generate_id() -> String {
    uuid::Uuid::new_v4().to_string().replace('-', "")
}

async fn load_schedule_days(
    pool: &sqlx::SqlitePool,
    schedule_id: &str,
) -> Result<Vec<ScheduleDayInput>, String> {
    let rows =
        sqlx::query("SELECT weekday, month, monthday FROM schedule_days WHERE schedule_id = $1")
            .bind(schedule_id)
            .fetch_all(pool)
            .await
            .map_err(|e| format!("Failed to load schedule days: {e}"))?;

    Ok(rows
        .iter()
        .map(|row| ScheduleDayInput {
            weekday: row.get("weekday"),
            month: row.get("month"),
            monthday: row.get("monthday"),
        })
        .collect())
}

async fn materialize_initial_occurrences(
    pool: &sqlx::SqlitePool,
    ctx: &OccurrenceContext<'_>,
    rule: &ScheduleRule,
    days: &[ScheduleDayInput],
) -> Result<(), String> {
    let now_ms = now_millis();
    let horizon_ms = now_ms + HORIZON_DAYS * 24 * 60 * 60 * 1000;
    let fire_times = generate_occurrences(rule, days, now_ms, horizon_ms);
    insert_pending_occurrences(pool, ctx, &fire_times, now_ms).await?;

    sqlx::query("UPDATE memory_schedules SET horizon_until = $1, updated_at = $2 WHERE id = $3")
        .bind(horizon_ms)
        .bind(now_ms)
        .bind(ctx.schedule_id)
        .execute(pool)
        .await
        .map_err(|e| format!("Failed to update schedule horizon: {e}"))?;

    Ok(())
}

fn map_schedule_row(row: &SqliteRow) -> MemoryScheduleRow {
    MemoryScheduleRow {
        id: row.get("id"),
        memory_id: row.get("memory_id"),
        kind: row.get("kind"),
        enabled: row.get::<i64, _>("enabled") != 0,
        mode: row.get("mode"),
        once_at: row.get("once_at"),
        freq: row.get("freq"),
        time_mode: row.get("time_mode"),
        hour: row.get("hour"),
        minute: row.get("minute"),
        day_section: row.get("day_section"),
        timezone: row.get("timezone"),
        content_mode: row.get("content_mode"),
        custom_title: row.get("custom_title"),
        custom_body: row.get("custom_body"),
        channel: row.get("channel"),
        action_set: row.get("action_set"),
        horizon_until: row.get("horizon_until"),
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
        days: Vec::new(),
        repeat_unit: row.get("repeat_unit"),
        repeat_interval: row.get("repeat_interval"),
        anchor_at: row.get("anchor_at"),
        monthly_mode: row.get("monthly_mode"),
        nth_week: row.get("nth_week"),
        nth_weekday: row.get("nth_weekday"),
        end_mode: row.get("end_mode"),
        end_at: row.get("end_at"),
        end_count: row.get("end_count"),
        remind_before_minutes: row.get("remind_before_minutes"),
        target_scope: "memory".to_string(),
        task_item_ids: Vec::new(),
    }
}

const SCHEDULE_SELECT_COLUMNS: &str = r#"id, memory_id, kind, enabled, mode, once_at, freq,
    time_mode, hour, minute, day_section, timezone, content_mode, custom_title, custom_body,
    channel, action_set, horizon_until, created_at, updated_at, repeat_unit, repeat_interval,
    anchor_at, monthly_mode, nth_week, nth_weekday, end_mode, end_at, end_count,
    remind_before_minutes"#;

async fn save_schedule_targets(
    pool: &sqlx::SqlitePool,
    schedule_id: &str,
    memory_id: &str,
    target_scope: &str,
    task_item_ids: &[String],
) -> Result<(), String> {
    if target_scope == "tasks" {
        if task_item_ids.is_empty() {
            return Err("Task-targeted schedules require at least one task".to_string());
        }
        for task_id in task_item_ids {
            let active: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM memory_task_items
                 WHERE id = $1 AND memory_id = $2 AND deleted_at IS NULL",
            )
            .bind(task_id)
            .bind(memory_id)
            .fetch_one(pool)
            .await
            .map_err(|e| format!("Failed to validate schedule target: {e}"))?;
            if active == 0 {
                return Err(format!("Task item not found in memory: {task_id}"));
            }
        }
    }

    sqlx::query("DELETE FROM schedule_targets WHERE schedule_id = $1")
        .bind(schedule_id)
        .execute(pool)
        .await
        .map_err(|e| format!("Failed to clear schedule targets: {e}"))?;

    if target_scope == "memory" {
        sqlx::query(
            "INSERT INTO schedule_targets (schedule_id, target_scope, task_item_id)
             VALUES ($1, 'memory', NULL)",
        )
        .bind(schedule_id)
        .execute(pool)
        .await
        .map_err(|e| format!("Failed to insert memory schedule target: {e}"))?;
    } else {
        for task_id in task_item_ids {
            sqlx::query(
                "INSERT INTO schedule_targets (schedule_id, target_scope, task_item_id)
                 VALUES ($1, 'tasks', $2)",
            )
            .bind(schedule_id)
            .bind(task_id)
            .execute(pool)
            .await
            .map_err(|e| format!("Failed to insert task schedule target: {e}"))?;
        }
    }

    Ok(())
}

#[tauri::command]
pub async fn upsert_memory_schedule(
    app: AppHandle,
    input: UpsertMemoryScheduleInput,
) -> Result<MemoryScheduleRow, String> {
    let pool = db::get_pool(&app)?;
    let schedule_id = input.id.clone().unwrap_or_else(generate_id);
    let now = now_millis();
    let enabled = input.enabled.unwrap_or(true);
    let content_mode = input
        .content_mode
        .clone()
        .unwrap_or_else(|| "auto".to_string());

    let repeat_interval = input.repeat_interval.unwrap_or(1).max(1);
    let end_mode = input
        .end_mode
        .clone()
        .unwrap_or_else(|| "never".to_string());

    sqlx::query(
        r#"INSERT INTO memory_schedules
           (id, memory_id, kind, enabled, mode, once_at, freq, time_mode, hour, minute,
            day_section, timezone, content_mode, custom_title, custom_body, channel, action_set,
            repeat_unit, repeat_interval, anchor_at, monthly_mode, nth_week, nth_weekday,
            end_mode, end_at, end_count, remind_before_minutes,
            created_at, updated_at)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17,
                   $18, $19, $20, $21, $22, $23, $24, $25, $26, $27, $28, $28)
           ON CONFLICT(id) DO UPDATE SET
             memory_id = excluded.memory_id,
             kind = excluded.kind,
             enabled = excluded.enabled,
             mode = excluded.mode,
             once_at = excluded.once_at,
             freq = excluded.freq,
             time_mode = excluded.time_mode,
             hour = excluded.hour,
             minute = excluded.minute,
             day_section = excluded.day_section,
             timezone = excluded.timezone,
             content_mode = excluded.content_mode,
             custom_title = excluded.custom_title,
             custom_body = excluded.custom_body,
             channel = excluded.channel,
             action_set = excluded.action_set,
             repeat_unit = excluded.repeat_unit,
             repeat_interval = excluded.repeat_interval,
             anchor_at = excluded.anchor_at,
             monthly_mode = excluded.monthly_mode,
             nth_week = excluded.nth_week,
             nth_weekday = excluded.nth_weekday,
             end_mode = excluded.end_mode,
             end_at = excluded.end_at,
             end_count = excluded.end_count,
             remind_before_minutes = excluded.remind_before_minutes,
             updated_at = excluded.updated_at"#,
    )
    .bind(&schedule_id)
    .bind(&input.memory_id)
    .bind(&input.kind)
    .bind(if enabled { 1 } else { 0 })
    .bind(&input.mode)
    .bind(input.once_at)
    .bind(&input.freq)
    .bind(&input.time_mode)
    .bind(input.hour)
    .bind(input.minute)
    .bind(&input.day_section)
    .bind(&input.timezone)
    .bind(&content_mode)
    .bind(&input.custom_title)
    .bind(&input.custom_body)
    .bind(&input.channel)
    .bind(&input.action_set)
    .bind(&input.repeat_unit)
    .bind(repeat_interval)
    .bind(input.anchor_at)
    .bind(&input.monthly_mode)
    .bind(input.nth_week)
    .bind(input.nth_weekday)
    .bind(&end_mode)
    .bind(input.end_at)
    .bind(input.end_count)
    .bind(input.remind_before_minutes)
    .bind(now)
    .execute(&pool)
    .await
    .map_err(|e| format!("Failed to upsert schedule: {e}"))?;

    sqlx::query("DELETE FROM schedule_days WHERE schedule_id = $1")
        .bind(&schedule_id)
        .execute(&pool)
        .await
        .map_err(|e| format!("Failed to clear schedule days: {e}"))?;

    sqlx::query(
        r#"UPDATE schedule_occurrences
           SET status = 'cancelled'
           WHERE schedule_id = $1 AND status = 'pending' AND fire_at > $2"#,
    )
    .bind(&schedule_id)
    .bind(now)
    .execute(&pool)
    .await
    .map_err(|e| format!("Failed to cancel stale occurrences: {e}"))?;

    for day in &input.days {
        let day_id = generate_id();
        sqlx::query(
            "INSERT INTO schedule_days (id, schedule_id, weekday, month, monthday)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(&day_id)
        .bind(&schedule_id)
        .bind(day.weekday)
        .bind(day.month)
        .bind(day.monthday)
        .execute(&pool)
        .await
        .map_err(|e| format!("Failed to insert schedule day: {e}"))?;
    }

    let rule = ScheduleRule {
        id: schedule_id.clone(),
        mode: input.mode.clone(),
        once_at: input.once_at,
        freq: input.freq.clone(),
        time_mode: input.time_mode.clone(),
        hour: input.hour,
        minute: input.minute,
        day_section: input.day_section.clone(),
        timezone: input.timezone.clone(),
        repeat_unit: input.repeat_unit.clone(),
        repeat_interval,
        anchor_at: input.anchor_at,
        monthly_mode: input.monthly_mode.clone(),
        nth_week: input.nth_week,
        nth_weekday: input.nth_weekday,
        end_mode: end_mode.clone(),
        end_at: input.end_at,
    };

    let target_scope = input
        .target_scope
        .clone()
        .unwrap_or_else(|| "memory".to_string());
    let task_item_ids = input.task_item_ids.clone().unwrap_or_default();
    save_schedule_targets(
        &pool,
        &schedule_id,
        &input.memory_id,
        &target_scope,
        &task_item_ids,
    )
    .await?;

    let ctx = OccurrenceContext {
        schedule_id: &schedule_id,
        memory_id: &input.memory_id,
        kind: &input.kind,
        end_mode: &end_mode,
        end_count: input.end_count,
        remind_before_minutes: input.remind_before_minutes,
    };
    materialize_initial_occurrences(&pool, &ctx, &rule, &input.days).await?;

    let query = format!("SELECT {SCHEDULE_SELECT_COLUMNS} FROM memory_schedules WHERE id = $1");
    let row = sqlx::query(&query)
        .bind(&schedule_id)
        .fetch_one(&pool)
        .await
        .map_err(|e| format!("Failed to load schedule: {e}"))?;

    let mut schedule = map_schedule_row(&row);
    schedule.days = load_schedule_days(&pool, &schedule_id).await?;
    schedule.target_scope = target_scope;
    schedule.task_item_ids = task_item_ids;
    sync_os_alarms_for_new_schedule(&app).await;
    Ok(schedule)
}

#[tauri::command]
pub async fn delete_memory_schedule(app: AppHandle, schedule_id: String) -> Result<(), String> {
    let pool = db::get_pool(&app)?;
    sqlx::query("DELETE FROM memory_schedules WHERE id = $1")
        .bind(&schedule_id)
        .execute(&pool)
        .await
        .map_err(|e| format!("Failed to delete schedule: {e}"))?;
    sync_os_alarms(&app).await;
    Ok(())
}

#[tauri::command]
pub async fn set_schedule_enabled(
    app: AppHandle,
    schedule_id: String,
    enabled: bool,
) -> Result<(), String> {
    let pool = db::get_pool(&app)?;
    sqlx::query("UPDATE memory_schedules SET enabled = $1, updated_at = $2 WHERE id = $3")
        .bind(if enabled { 1 } else { 0 })
        .bind(now_millis())
        .bind(&schedule_id)
        .execute(&pool)
        .await
        .map_err(|e| format!("Failed to update schedule enabled: {e}"))?;
    sync_os_alarms(&app).await;
    Ok(())
}

#[tauri::command]
pub async fn list_memory_schedules(
    app: AppHandle,
    memory_id: String,
) -> Result<Vec<MemoryScheduleRow>, String> {
    let pool = db::get_pool(&app)?;
    let query = format!(
        "SELECT {SCHEDULE_SELECT_COLUMNS} FROM memory_schedules
         WHERE memory_id = $1 ORDER BY created_at ASC"
    );
    let rows = sqlx::query(&query)
        .bind(&memory_id)
        .fetch_all(&pool)
        .await
        .map_err(|e| format!("Failed to list schedules: {e}"))?;

    let mut result = Vec::new();
    for row in rows {
        let mut schedule = map_schedule_row(&row);
        schedule.days = load_schedule_days(&pool, &schedule.id).await?;
        let (target_scope, task_item_ids) = load_schedule_targets(&pool, &schedule.id).await?;
        schedule.target_scope = target_scope;
        schedule.task_item_ids = task_item_ids;
        result.push(schedule);
    }
    Ok(result)
}

#[tauri::command]
pub async fn list_occurrences_in_range(
    app: AppHandle,
    memory_id: Option<String>,
    from: i64,
    to: i64,
) -> Result<Vec<ScheduleOccurrenceRow>, String> {
    let pool = db::get_pool(&app)?;
    let rows = if let Some(memory_id) = memory_id {
        sqlx::query(
            r#"SELECT id, schedule_id, memory_id, kind, fire_at, status, attempts, last_error, created_at
               FROM schedule_occurrences
               WHERE memory_id = $1 AND fire_at >= $2 AND fire_at <= $3
               ORDER BY fire_at ASC"#,
        )
        .bind(memory_id)
        .bind(from)
        .bind(to)
        .fetch_all(&pool)
        .await
        .map_err(|e| format!("Failed to list occurrences: {e}"))?
    } else {
        sqlx::query(
            r#"SELECT id, schedule_id, memory_id, kind, fire_at, status, attempts, last_error, created_at
               FROM schedule_occurrences
               WHERE fire_at >= $1 AND fire_at <= $2
               ORDER BY fire_at ASC"#,
        )
        .bind(from)
        .bind(to)
        .fetch_all(&pool)
        .await
        .map_err(|e| format!("Failed to list occurrences: {e}"))?
    };

    Ok(rows
        .iter()
        .map(|row| ScheduleOccurrenceRow {
            id: row.get("id"),
            schedule_id: row.get("schedule_id"),
            memory_id: row.get("memory_id"),
            kind: row.get("kind"),
            fire_at: row.get("fire_at"),
            status: row.get("status"),
            attempts: row.get("attempts"),
            last_error: row.get("last_error"),
            created_at: row.get("created_at"),
        })
        .collect())
}

#[tauri::command]
pub async fn trigger_todo_reset(
    app: AppHandle,
    memory_id: String,
    task_item_ids: Option<Vec<String>>,
) -> Result<ResetSummary, String> {
    let pool = db::get_pool(&app)?;
    let summary = if let Some(ids) = task_item_ids.filter(|ids| !ids.is_empty()) {
        reset_todo_tasks(&pool, &memory_id, ids, "manual", None, None).await?
    } else {
        reset_todo_memory(&pool, &memory_id, "manual", None, None).await?
    };
    send_todo_reset_success(&app, &pool, &memory_id, &summary).await?;
    Ok(summary)
}
