use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, TimeZone, Utc};
use chrono_tz::Tz;
use sqlx::{Row, SqlitePool};
use tauri::{AppHandle, Emitter};

use crate::aggregate::CounterKind;
use crate::db;

pub const CONVERTED_EVENT: &str = "counters:converted";

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn local_date(timezone: Option<&str>, at_ms: i64) -> Option<NaiveDate> {
    let instant: DateTime<Utc> = DateTime::from_timestamp_millis(at_ms)?;
    match timezone.and_then(|name| name.parse::<Tz>().ok()) {
        Some(tz) => Some(tz.from_utc_datetime(&instant.naive_utc()).date_naive()),
        None => Some(instant.with_timezone(&Local).date_naive()),
    }
}

fn start_of_day_ms(timezone: Option<&str>, date: NaiveDate) -> Option<i64> {
    let midnight: NaiveDateTime = date.and_hms_opt(0, 0, 0)?;
    match timezone.and_then(|name| name.parse::<Tz>().ok()) {
        Some(tz) => Some(
            tz.from_local_datetime(&midnight)
                .earliest()?
                .timestamp_millis(),
        ),
        None => Some(
            Local
                .from_local_datetime(&midnight)
                .earliest()?
                .timestamp_millis(),
        ),
    }
}

pub async fn convert_due_counters(pool: &SqlitePool, at_ms: i64) -> Result<Vec<String>, String> {
    let candidates = sqlx::query(
        "SELECT c.memory_id, c.target_date, c.timezone
         FROM counter_meta c
         JOIN memories m ON m.id = c.memory_id
         WHERE c.kind = 'decrease'
           AND c.continue_as_since = 1
           AND c.target_date IS NOT NULL
           AND m.deleted_at IS NULL",
    )
    .fetch_all(pool)
    .await
    .map_err(|e| format!("Failed to load countdowns: {e}"))?;

    let mut converted = Vec::new();
    for row in candidates {
        let memory_id: String = row.get("memory_id");
        let target_date: String = row.get("target_date");
        let timezone: Option<String> = row.get("timezone");
        let Ok(target) = NaiveDate::parse_from_str(&target_date, "%Y-%m-%d") else {
            continue;
        };
        let Some(today) = local_date(timezone.as_deref(), at_ms) else {
            continue;
        };
        if today <= target {
            continue;
        }
        let converted_at = target
            .succ_opt()
            .and_then(|day_after| start_of_day_ms(timezone.as_deref(), day_after))
            .unwrap_or(at_ms);
        if convert_to_days_since(pool, &memory_id, converted_at).await? {
            converted.push(memory_id);
        }
    }
    Ok(converted)
}

async fn convert_to_days_since(
    pool: &SqlitePool,
    memory_id: &str,
    converted_at: i64,
) -> Result<bool, String> {
    let result = sqlx::query(
        "UPDATE counter_meta
         SET origin_kind = 'decrease',
             origin_start_date = start_date,
             origin_target_date = target_date,
             converted_at = $1,
             kind = 'increase_auto',
             start_date = target_date,
             target_date = NULL,
             updated_at = $1
         WHERE memory_id = $2
           AND kind = 'decrease'
           AND continue_as_since = 1
           AND target_date IS NOT NULL",
    )
    .bind(converted_at)
    .bind(memory_id)
    .execute(pool)
    .await
    .map_err(|e| format!("Failed to convert counter {memory_id}: {e}"))?;
    Ok(result.rows_affected() == 1)
}

pub async fn change_counter_kind(
    pool: &SqlitePool,
    memory_id: &str,
    kind: CounterKind,
    at_ms: i64,
) -> Result<(), String> {
    if kind == CounterKind::IncreaseManual {
        return Err("A counter cannot become a streak".to_string());
    }
    let current: Option<String> =
        sqlx::query_scalar("SELECT kind FROM counter_meta WHERE memory_id = $1")
            .bind(memory_id)
            .fetch_optional(pool)
            .await
            .map_err(|e| format!("Failed to read counter {memory_id}: {e}"))?;
    let current = current.ok_or_else(|| format!("Counter {memory_id} not found"))?;
    if current == CounterKind::IncreaseManual.as_str() {
        return Err("A streak keeps its type".to_string());
    }
    if current == kind.as_str() {
        return Ok(());
    }
    sqlx::query(
        "UPDATE counter_meta
         SET kind = $1,
             target_date = CASE WHEN $1 = 'decrease' THEN target_date ELSE NULL END,
             origin_kind = NULL,
             origin_start_date = NULL,
             origin_target_date = NULL,
             converted_at = NULL,
             updated_at = $2
         WHERE memory_id = $3",
    )
    .bind(kind.as_str())
    .bind(at_ms)
    .bind(memory_id)
    .execute(pool)
    .await
    .map_err(|e| format!("Failed to change counter {memory_id}: {e}"))?;
    Ok(())
}

pub async fn set_continue_as_since(
    pool: &SqlitePool,
    memory_id: &str,
    enabled: bool,
    at_ms: i64,
) -> Result<(), String> {
    let result = sqlx::query(
        "UPDATE counter_meta SET continue_as_since = $1, updated_at = $2
         WHERE memory_id = $3 AND kind = 'decrease'",
    )
    .bind(enabled as i64)
    .bind(at_ms)
    .bind(memory_id)
    .execute(pool)
    .await
    .map_err(|e| format!("Failed to save counter {memory_id}: {e}"))?;
    if result.rows_affected() == 0 {
        return Err("Only a days until counter has this switch".to_string());
    }
    Ok(())
}

pub async fn convert_on_start(pool: &SqlitePool) {
    match convert_due_counters(pool, now_ms()).await {
        Ok(converted) if !converted.is_empty() => {
            log::info!("Countdowns continued as days since: {}", converted.len());
        }
        Ok(_) => {}
        Err(error) => log::warn!("Countdown conversion failed: {error}"),
    }
}

pub async fn convert_and_announce(app: &AppHandle, pool: &SqlitePool) {
    match convert_due_counters(pool, now_ms()).await {
        Ok(converted) if !converted.is_empty() => {
            log::info!("Countdowns continued as days since: {}", converted.len());
            let _ = app.emit(CONVERTED_EVENT, converted);
        }
        Ok(_) => {}
        Err(error) => log::warn!("Countdown conversion failed: {error}"),
    }
}

#[tauri::command]
pub async fn set_counter_kind(
    app: AppHandle,
    memory_id: String,
    kind: CounterKind,
) -> Result<(), String> {
    let pool = db::get_pool(&app)?;
    change_counter_kind(&pool, &memory_id, kind, now_ms()).await
}

#[tauri::command]
pub async fn set_counter_continue_as_since(
    app: AppHandle,
    memory_id: String,
    enabled: bool,
) -> Result<(), String> {
    let pool = db::get_pool(&app)?;
    set_continue_as_since(&pool, &memory_id, enabled, now_ms()).await?;
    convert_and_announce(&app, &pool).await;
    Ok(())
}

#[tauri::command]
pub async fn convert_due_counters_now(app: AppHandle) -> Result<(), String> {
    let pool = db::get_pool(&app)?;
    convert_and_announce(&app, &pool).await;
    Ok(())
}

#[cfg(test)]
mod tests;
