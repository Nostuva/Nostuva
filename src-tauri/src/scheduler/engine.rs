use sqlx::Row;
use tauri::{AppHandle, Manager};
use tokio::sync::{watch, Mutex};

use crate::db;
use crate::scheduler::delivery::{load_due_reminders, Deliverer, DueReminder};
use crate::scheduler::notifications::AppSink;
use crate::scheduler::os_alarms::OsAlarms;
use crate::scheduler::recurrence::{generate_occurrences, ScheduleRule, HORIZON_DAYS};
use crate::structs::ScheduleDayInput;
use crate::todos::{reset_todo_memory, reset_todo_tasks};

/// Everything needed to materialize pending occurrences for one schedule,
/// including the paired notify-before reminders and the count-based end cap.
pub struct OccurrenceContext<'a> {
    pub schedule_id: &'a str,
    pub memory_id: &'a str,
    pub kind: &'a str,
    pub end_mode: &'a str,
    pub end_count: Option<i64>,
    pub remind_before_minutes: Option<i64>,
}

async fn insert_occurrence_if_missing(
    pool: &sqlx::SqlitePool,
    ctx: &OccurrenceContext<'_>,
    kind: &str,
    fire_at: i64,
) -> Result<(), String> {
    let exists: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM schedule_occurrences
         WHERE schedule_id = $1 AND fire_at = $2 AND kind = $3",
    )
    .bind(ctx.schedule_id)
    .bind(fire_at)
    .bind(kind)
    .fetch_one(pool)
    .await
    .map_err(|e| format!("Failed to check occurrence: {e}"))?;
    if exists > 0 {
        return Ok(());
    }

    sqlx::query(
        r#"INSERT INTO schedule_occurrences
           (id, schedule_id, memory_id, kind, fire_at, status)
           VALUES ($1, $2, $3, $4, $5, 'pending')"#,
    )
    .bind(generate_id())
    .bind(ctx.schedule_id)
    .bind(ctx.memory_id)
    .bind(kind)
    .bind(fire_at)
    .execute(pool)
    .await
    .map_err(|e| format!("Failed to insert occurrence: {e}"))?;
    Ok(())
}

pub async fn insert_pending_occurrences(
    pool: &sqlx::SqlitePool,
    ctx: &OccurrenceContext<'_>,
    fire_times: &[i64],
    now_ms: i64,
) -> Result<(), String> {
    let mut fire_times = fire_times.to_vec();

    if ctx.end_mode == "count" {
        if let Some(end_count) = ctx.end_count {
            let used: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM schedule_occurrences
                 WHERE schedule_id = $1 AND kind = $2 AND status IN ('pending', 'fired')",
            )
            .bind(ctx.schedule_id)
            .bind(ctx.kind)
            .fetch_one(pool)
            .await
            .map_err(|e| format!("Failed to count occurrences: {e}"))?;
            fire_times.truncate((end_count - used).max(0) as usize);
        }
    }

    for fire_at in fire_times {
        insert_occurrence_if_missing(pool, ctx, ctx.kind, fire_at).await?;

        if ctx.kind == "todo_reset" {
            if let Some(minutes) = ctx.remind_before_minutes {
                let remind_at = fire_at - minutes * 60_000;
                if remind_at > now_ms {
                    insert_occurrence_if_missing(pool, ctx, "reminder", remind_at).await?;
                }
            }
        }
    }

    Ok(())
}

pub struct SchedulerEngine {
    shutdown_tx: watch::Sender<bool>,
}

impl SchedulerEngine {
    pub async fn start(app: AppHandle) -> Result<Self, String> {
        let (shutdown_tx, mut shutdown_rx) = watch::channel(false);
        let app_clone = app.clone();

        tauri::async_runtime::spawn(async move {
            log::debug!("Scheduler engine started");
            if let Err(e) = Self::catch_up_on_launch(&app_clone).await {
                log::warn!("Missed reminder catch-up failed: {e}");
            }
            if let Err(e) = Self::run_cycle(&app_clone).await {
                log::warn!("Scheduler cycle error: {e}");
            }
            loop {
                tokio::select! {
                    _ = tokio::time::sleep(std::time::Duration::from_secs(30)) => {},
                    _ = shutdown_rx.changed() => {
                        if *shutdown_rx.borrow() {
                            log::info!("Scheduler engine shutting down");
                            break;
                        }
                    }
                }

                if *shutdown_rx.borrow() {
                    break;
                }

                if let Err(e) = Self::run_cycle(&app_clone).await {
                    log::warn!("Scheduler cycle error: {e}");
                }
            }
        });

        Ok(Self { shutdown_tx })
    }

    pub fn stop(&self) {
        let _ = self.shutdown_tx.send(true);
    }

    async fn catch_up_on_launch(app: &AppHandle) -> Result<(), String> {
        let pool = db::get_pool(app)?;
        let now_ms = now_millis();
        let due = load_due_reminders(&pool, now_ms).await?;
        if due.is_empty() {
            return Ok(());
        }
        log::info!(
            "Launch catch-up: {} reminder(s) came due while the app was closed",
            due.len()
        );
        let alarms = app.try_state::<OsAlarms>();
        let attachments_dir = db::get_attachments_dir(app).ok();
        let sink = AppSink::new(app);
        Deliverer {
            pool: &pool,
            sink: &sink,
            alarms: alarms.as_deref(),
            attachments_dir: attachments_dir.as_deref(),
        }
        .deliver_launch_batch(due, now_ms)
        .await
    }

    async fn run_cycle(app: &AppHandle) -> Result<(), String> {
        let pool = db::get_pool(app)?;
        crate::counters::convert_and_announce(app, &pool).await;
        Self::top_up_occurrences(&pool).await?;
        crate::scheduler::sync_os_alarms(app).await;
        Self::process_due_occurrences(app, &pool).await?;
        Ok(())
    }

    pub(crate) async fn top_up_occurrences(pool: &sqlx::SqlitePool) -> Result<(), String> {
        let now_ms = now_millis();
        let horizon_ms = now_ms + HORIZON_DAYS * 24 * 60 * 60 * 1000;

        let schedules = sqlx::query(
            r#"SELECT id, memory_id, kind, mode, once_at, freq, time_mode, hour, minute,
                      day_section, timezone, horizon_until, repeat_unit, repeat_interval,
                      anchor_at, monthly_mode, nth_week, nth_weekday, end_mode, end_at,
                      end_count, remind_before_minutes
               FROM memory_schedules
               WHERE enabled = 1
                 AND memory_id IN (SELECT id FROM memories WHERE deleted_at IS NULL)"#,
        )
        .fetch_all(pool)
        .await
        .map_err(|e| format!("Failed to load schedules: {e}"))?;

        for schedule in schedules {
            let schedule_id: String = schedule.get("id");
            let horizon_until: Option<i64> = schedule.get("horizon_until");
            let from_ms = horizon_until.unwrap_or(now_ms).max(now_ms);
            if from_ms >= horizon_ms {
                continue;
            }

            let day_rows = sqlx::query(
                "SELECT weekday, month, monthday FROM schedule_days WHERE schedule_id = $1",
            )
            .bind(&schedule_id)
            .fetch_all(pool)
            .await
            .map_err(|e| format!("Failed to load schedule days: {e}"))?;

            let days: Vec<ScheduleDayInput> = day_rows
                .iter()
                .map(|row| ScheduleDayInput {
                    weekday: row.get("weekday"),
                    month: row.get("month"),
                    monthday: row.get("monthday"),
                })
                .collect();

            let rule = ScheduleRule {
                id: schedule_id.clone(),
                mode: schedule.get("mode"),
                once_at: schedule.get("once_at"),
                freq: schedule.get("freq"),
                time_mode: schedule.get("time_mode"),
                hour: schedule.get("hour"),
                minute: schedule.get("minute"),
                day_section: schedule.get("day_section"),
                timezone: schedule.get("timezone"),
                repeat_unit: schedule.get("repeat_unit"),
                repeat_interval: schedule.get("repeat_interval"),
                anchor_at: schedule.get("anchor_at"),
                monthly_mode: schedule.get("monthly_mode"),
                nth_week: schedule.get("nth_week"),
                nth_weekday: schedule.get("nth_weekday"),
                end_mode: schedule.get("end_mode"),
                end_at: schedule.get("end_at"),
            };

            let memory_id: String = schedule.get("memory_id");
            let kind: String = schedule.get("kind");
            let end_mode: String = schedule.get("end_mode");
            let ctx = OccurrenceContext {
                schedule_id: &schedule_id,
                memory_id: &memory_id,
                kind: &kind,
                end_mode: &end_mode,
                end_count: schedule.get("end_count"),
                remind_before_minutes: schedule.get("remind_before_minutes"),
            };

            let fire_times = generate_occurrences(&rule, &days, from_ms, horizon_ms);
            insert_pending_occurrences(pool, &ctx, &fire_times, now_ms).await?;

            sqlx::query(
                "UPDATE memory_schedules SET horizon_until = $1, updated_at = $2 WHERE id = $3",
            )
            .bind(horizon_ms)
            .bind(now_ms)
            .bind(&schedule_id)
            .execute(pool)
            .await
            .map_err(|e| format!("Failed to update horizon: {e}"))?;
        }

        Ok(())
    }

    pub(crate) async fn load_due_occurrences(
        pool: &sqlx::SqlitePool,
        now_ms: i64,
    ) -> Result<Vec<sqlx::sqlite::SqliteRow>, String> {
        sqlx::query(
            r#"SELECT o.id, o.schedule_id, o.memory_id, o.kind, o.fire_at,
                      s.content_mode, s.custom_title, s.custom_body, s.channel,
                      o.os_alarm_id, s.kind AS schedule_kind, s.end_mode, s.end_count
               FROM schedule_occurrences o
               JOIN memory_schedules s ON s.id = o.schedule_id
               JOIN memories m ON m.id = o.memory_id
               WHERE o.status = 'pending' AND o.fire_at <= $1 AND s.enabled = 1
                 AND m.deleted_at IS NULL
               ORDER BY o.fire_at ASC
               LIMIT 20"#,
        )
        .bind(now_ms)
        .fetch_all(pool)
        .await
        .map_err(|e| format!("Failed to load due occurrences: {e}"))
    }

    async fn process_due_occurrences(
        app: &AppHandle,
        pool: &sqlx::SqlitePool,
    ) -> Result<(), String> {
        let now_ms = now_millis();
        let rows = Self::load_due_occurrences(pool, now_ms).await?;
        let mut reminders = Vec::new();

        for row in rows {
            let occurrence_id: String = row.get("id");
            let schedule_id: String = row.get("schedule_id");
            let memory_id: String = row.get("memory_id");
            let kind: String = row.get("kind");
            match kind.as_str() {
                "reminder" => reminders.push(DueReminder::from_row(&row)),
                "todo_reset" => {
                    let (target_scope, task_item_ids) =
                        load_schedule_targets(pool, &schedule_id).await?;

                    let reset_result = if target_scope == "tasks" {
                        reset_todo_tasks(
                            pool,
                            &memory_id,
                            task_item_ids,
                            "scheduled",
                            Some(&schedule_id),
                            Some(&occurrence_id),
                        )
                        .await
                    } else {
                        reset_todo_memory(
                            pool,
                            &memory_id,
                            "scheduled",
                            Some(&schedule_id),
                            Some(&occurrence_id),
                        )
                        .await
                    };

                    match reset_result {
                        Ok(summary) => {
                            log::info!(
                                "Scheduled todo reset for {memory_id}: {} task(s) reset",
                                summary.reset_task_count
                            );
                            mark_occurrence_status(pool, &occurrence_id, "fired", None).await?;
                            let end_mode: String = row.get("end_mode");
                            let end_count: Option<i64> = row.get("end_count");
                            if end_mode == "count" {
                                if let Some(end_count) = end_count {
                                    finish_schedule_if_exhausted(pool, &schedule_id, end_count)
                                        .await?;
                                }
                            }
                        }
                        Err(e) => {
                            log::warn!("Todo reset failed for {memory_id}: {e}");
                            bump_attempt(pool, &occurrence_id, &e).await?;
                        }
                    }
                }
                other => {
                    log::warn!("Unknown schedule kind: {other}");
                    mark_occurrence_status(pool, &occurrence_id, "cancelled", Some(other)).await?;
                }
            }
        }

        if !reminders.is_empty() {
            let alarms = app.try_state::<OsAlarms>();
            let attachments_dir = db::get_attachments_dir(app).ok();
            let sink = AppSink::new(app);
            Deliverer {
                pool,
                sink: &sink,
                alarms: alarms.as_deref(),
                attachments_dir: attachments_dir.as_deref(),
            }
            .deliver_each(reminders, now_ms)
            .await?;
        }

        Ok(())
    }
}

async fn finish_schedule_if_exhausted(
    pool: &sqlx::SqlitePool,
    schedule_id: &str,
    end_count: i64,
) -> Result<(), String> {
    let fired: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM schedule_occurrences
         WHERE schedule_id = $1 AND kind = 'todo_reset' AND status = 'fired'",
    )
    .bind(schedule_id)
    .fetch_one(pool)
    .await
    .map_err(|e| format!("Failed to count fired occurrences: {e}"))?;

    if fired < end_count {
        return Ok(());
    }

    log::info!("Schedule {schedule_id} reached its occurrence limit; disabling");
    sqlx::query("UPDATE memory_schedules SET enabled = 0, updated_at = $1 WHERE id = $2")
        .bind(now_millis())
        .bind(schedule_id)
        .execute(pool)
        .await
        .map_err(|e| format!("Failed to disable exhausted schedule: {e}"))?;
    sqlx::query(
        "UPDATE schedule_occurrences SET status = 'cancelled'
         WHERE schedule_id = $1 AND status = 'pending'",
    )
    .bind(schedule_id)
    .execute(pool)
    .await
    .map_err(|e| format!("Failed to cancel remaining occurrences: {e}"))?;
    Ok(())
}

pub async fn load_schedule_targets(
    pool: &sqlx::SqlitePool,
    schedule_id: &str,
) -> Result<(String, Vec<String>), String> {
    let rows = sqlx::query(
        "SELECT target_scope, task_item_id FROM schedule_targets WHERE schedule_id = $1",
    )
    .bind(schedule_id)
    .fetch_all(pool)
    .await
    .map_err(|e| format!("Failed to load schedule targets: {e}"))?;

    if rows.is_empty() {
        return Ok(("memory".to_string(), Vec::new()));
    }

    let mut scope = "memory".to_string();
    let mut task_ids = Vec::new();
    for row in rows {
        let row_scope: String = row.get("target_scope");
        if row_scope == "tasks" {
            scope = "tasks".to_string();
            if let Some(task_id) = row.get::<Option<String>, _>("task_item_id") {
                task_ids.push(task_id);
            }
        } else {
            scope = "memory".to_string();
        }
    }

    Ok((scope, task_ids))
}

pub struct SchedulerManagedState {
    pub engine: Mutex<Option<SchedulerEngine>>,
}

impl SchedulerManagedState {
    pub fn new() -> Self {
        Self {
            engine: Mutex::new(None),
        }
    }
}

pub async fn start_scheduler(app: AppHandle) -> Result<(), String> {
    {
        let state = app.state::<SchedulerManagedState>();
        let guard = state.engine.lock().await;
        if guard.is_some() {
            return Ok(());
        }
    }
    let engine = SchedulerEngine::start(app.clone()).await?;
    let state = app.state::<SchedulerManagedState>();
    let mut guard = state.engine.lock().await;
    *guard = Some(engine);
    Ok(())
}

pub(crate) async fn bump_attempt(
    pool: &sqlx::SqlitePool,
    occurrence_id: &str,
    error: &str,
) -> Result<(), String> {
    sqlx::query(
        "UPDATE schedule_occurrences SET attempts = attempts + 1, last_error = $1 WHERE id = $2",
    )
    .bind(error)
    .bind(occurrence_id)
    .execute(pool)
    .await
    .map_err(|e| format!("Failed to bump occurrence attempts: {e}"))?;
    Ok(())
}

pub(crate) async fn mark_occurrence_status(
    pool: &sqlx::SqlitePool,
    occurrence_id: &str,
    status: &str,
    last_error: Option<&str>,
) -> Result<(), String> {
    sqlx::query("UPDATE schedule_occurrences SET status = $1, last_error = $2 WHERE id = $3")
        .bind(status)
        .bind(last_error)
        .bind(occurrence_id)
        .execute(pool)
        .await
        .map_err(|e| format!("Failed to update occurrence status: {e}"))?;
    Ok(())
}

pub(crate) fn now_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn generate_id() -> String {
    uuid::Uuid::new_v4().to_string().replace('-', "")
}
