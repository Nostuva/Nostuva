use sqlx::{Row, SqlitePool};

use super::capture::{CaptureRequest, CaptureTarget};
use super::model::{LinkDetails, LinkDisabledReason, LinkJobState};

pub(super) const MAX_ATTEMPTS: i64 = 5;

pub(super) fn generation_states(
    enabled: bool,
    capture_supported: bool,
) -> (&'static str, &'static str, Option<&'static str>) {
    if !enabled {
        ("disabled", "disabled", Some("privacy"))
    } else if !capture_supported {
        ("pending", "disabled", Some("unsupported_platform"))
    } else {
        ("pending", "pending", None)
    }
}

pub(super) struct PendingJob {
    pub request: CaptureRequest,
    pub expected: LinkDetails,
    pub fetch: bool,
    pub capture: bool,
    pub fetch_state: LinkJobState,
    pub capture_state: LinkJobState,
}

#[derive(Clone, Copy)]
pub(super) enum Stage {
    Fetch,
    Capture,
}

#[derive(Clone)]
pub(super) struct Deferral {
    request: CaptureRequest,
    stage: Stage,
    state: LinkJobState,
    previous: Option<i64>,
    pub until: i64,
}

fn state_name(state: LinkJobState) -> &'static str {
    match state {
        LinkJobState::Pending => "pending",
        LinkJobState::Ready => "ready",
        LinkJobState::Retry => "retry",
        LinkJobState::Disabled => "disabled",
    }
}

pub(super) async fn defer(
    pool: &SqlitePool,
    job: &PendingJob,
    stage: Stage,
) -> Result<Option<Deferral>, String> {
    let mut transaction = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|error| error.to_string())?;
    if !super::store::completion_matches(&mut transaction, &job.request).await? {
        return Ok(None);
    }
    let (column, state) = match stage {
        Stage::Fetch => ("fetch_state", job.fetch_state),
        Stage::Capture => ("capture_state", job.capture_state),
    };
    let expected_state = state_name(state);
    if !matches!(state, LinkJobState::Pending | LinkJobState::Retry) {
        return Ok(None);
    }
    let previous: Option<i64> =
        sqlx::query_scalar("SELECT retry_at FROM link_capture_jobs WHERE job_id = $1")
            .bind(&job.request.job_id)
            .fetch_one(&mut *transaction)
            .await
            .map_err(|error| error.to_string())?;
    let until = previous
        .unwrap_or(0)
        .max(chrono::Utc::now().timestamp_millis().saturating_add(5_000));
    let query = format!("UPDATE link_capture_jobs SET retry_at = $2 WHERE job_id = $1 AND source_url = $3 AND fetch_generation = $4 AND capture_generation = $5 AND {column} = $6");
    let changed = sqlx::query(&query)
        .bind(&job.request.job_id)
        .bind(until)
        .bind(&job.request.url)
        .bind(&job.request.fetch_generation)
        .bind(&job.request.capture_generation)
        .bind(expected_state)
        .execute(&mut *transaction)
        .await
        .map_err(|error| error.to_string())?
        .rows_affected()
        != 0;
    transaction
        .commit()
        .await
        .map_err(|error| error.to_string())?;
    Ok(changed.then(|| Deferral {
        request: job.request.clone(),
        stage,
        state,
        previous,
        until,
    }))
}

pub(super) async fn resume_deferred(pool: &SqlitePool, ticket: &Deferral) -> Result<(), String> {
    let column = match ticket.stage {
        Stage::Fetch => "fetch_state",
        Stage::Capture => "capture_state",
    };
    let query = format!("UPDATE link_capture_jobs SET retry_at = $2 WHERE job_id = $1 AND source_url = $3 AND fetch_generation = $4 AND capture_generation = $5 AND {column} = $6 AND retry_at = $7");
    sqlx::query(&query)
        .bind(&ticket.request.job_id)
        .bind(ticket.previous)
        .bind(&ticket.request.url)
        .bind(&ticket.request.fetch_generation)
        .bind(&ticket.request.capture_generation)
        .bind(state_name(ticket.state))
        .bind(ticket.until)
        .execute(pool)
        .await
        .map_err(|error| error.to_string())?;
    Ok(())
}

pub(super) async fn next_retry(pool: &SqlitePool, registered: bool) -> Result<Option<i64>, String> {
    sqlx::query_scalar("SELECT MIN(j.retry_at) FROM link_capture_jobs j JOIN memories m ON m.id = j.memory_id WHERE m.type = 'link' AND m.deleted_at IS NULL AND j.attempts < $1 AND j.retry_at > $2 AND (j.fetch_state IN ('pending','retry') OR ($3 AND j.capture_state IN ('pending','retry')))")
        .bind(MAX_ATTEMPTS).bind(chrono::Utc::now().timestamp_millis()).bind(registered)
        .fetch_one(pool).await.map_err(|error| error.to_string())
}

pub(super) async fn enabled(pool: &SqlitePool) -> Result<bool, String> {
    Ok(
        crate::app_meta::read_meta(pool, super::store::FETCH_ENABLED_KEY)
            .await?
            .as_deref()
            != Some("false"),
    )
}

pub(super) enum NextWork {
    Job(PendingJob),
    Changed(String),
    Idle,
}

pub(super) async fn next(pool: &SqlitePool, registered: bool) -> Result<NextWork, String> {
    let row = sqlx::query("SELECT j.* FROM link_capture_jobs j JOIN memories m ON m.id = j.memory_id
            WHERE m.type = 'link' AND m.deleted_at IS NULL AND j.attempts < $1 AND (j.retry_at IS NULL OR j.retry_at <= $2)
            AND (j.fetch_state IN ('pending','retry') OR ($3 AND j.capture_state IN ('pending','retry')))
            ORDER BY COALESCE(j.retry_at,0), m.created_at, j.job_id LIMIT 1")
            .bind(MAX_ATTEMPTS).bind(chrono::Utc::now().timestamp_millis()).bind(registered).fetch_optional(pool).await.map_err(|error| error.to_string())?;
    let Some(row) = row else {
        return Ok(NextWork::Idle);
    };
    let job_id: String = row.get("job_id");
    let expected = row
        .get::<Option<String>, _>("expected_details_json")
        .and_then(|value| serde_json::from_str::<Option<LinkDetails>>(&value).ok());
    let Some(expected) = expected else {
        sqlx::query("UPDATE link_capture_jobs SET fetch_state = 'disabled', capture_state = 'disabled', disabled_reason = NULL, last_error = 'Capture again to finish this link.' WHERE job_id = $1")
                .bind(job_id).execute(pool).await.map_err(|error| error.to_string())?;
        return Ok(NextWork::Changed(row.get("memory_id")));
    };
    let request = CaptureRequest {
        job_id,
        target: CaptureTarget::Ordinary {
            memory_id: row.get("memory_id"),
        },
        url: row.get("source_url"),
        fetch_generation: row.get("fetch_generation"),
        capture_generation: row.get("capture_generation"),
    };
    let job = PendingJob {
        request,
        expected: expected.unwrap_or_default(),
        fetch: matches!(row.get::<&str, _>("fetch_state"), "pending" | "retry"),
        capture: matches!(row.get::<&str, _>("capture_state"), "pending" | "retry"),
        fetch_state: LinkJobState::parse(row.get("fetch_state"))?,
        capture_state: LinkJobState::parse(row.get("capture_state"))?,
    };
    if admit(pool, &job).await? {
        return Ok(match reload(pool, &job.request.job_id).await? {
            Some(job) => NextWork::Job(job),
            None => NextWork::Idle,
        });
    }
    let CaptureTarget::Ordinary { memory_id } = job.request.target else {
        return Ok(NextWork::Idle);
    };
    Ok(NextWork::Changed(memory_id))
}

async fn admit(pool: &SqlitePool, job: &PendingJob) -> Result<bool, String> {
    let CaptureTarget::Ordinary { memory_id } = &job.request.target else {
        return Ok(false);
    };
    let current = match super::store::get(pool, memory_id).await {
        Ok(current) => current,
        Err(error) => {
            disable(pool, &job.request, None, None, Some(&error)).await?;
            return Ok(false);
        }
    };
    if current.source_url != job.request.url {
        disable(
            pool,
            &job.request,
            None,
            None,
            Some("Link changed. Capture again to refresh it."),
        )
        .await?;
        return Ok(false);
    }
    let mut runnable = false;
    for (stage, pending) in [(Stage::Fetch, job.fetch), (Stage::Capture, job.capture)] {
        if !pending {
            continue;
        }
        if !super::sink::baseline_matches(
            &current.details,
            &job.expected,
            matches!(stage, Stage::Capture),
        ) {
            disable(
                pool,
                &job.request,
                Some(stage),
                None,
                Some("Link changed. Capture again to refresh it."),
            )
            .await?;
        } else {
            runnable = true;
        }
    }
    Ok(runnable)
}

pub(super) async fn reload(pool: &SqlitePool, job_id: &str) -> Result<Option<PendingJob>, String> {
    let row = sqlx::query("SELECT * FROM link_capture_jobs WHERE job_id = $1")
        .bind(job_id)
        .fetch_optional(pool)
        .await
        .map_err(|error| error.to_string())?;
    let Some(row) = row else {
        return Ok(None);
    };
    let raw: Option<String> = row.get("expected_details_json");
    let expected = raw.as_deref().ok_or("Link job has no expected details")?;
    Ok(Some(PendingJob {
        request: CaptureRequest {
            job_id: job_id.to_string(),
            target: CaptureTarget::Ordinary {
                memory_id: row.get("memory_id"),
            },
            url: row.get("source_url"),
            fetch_generation: row.get("fetch_generation"),
            capture_generation: row.get("capture_generation"),
        },
        expected: serde_json::from_str::<Option<LinkDetails>>(expected)
            .map_err(|_| "Invalid expected link details")?
            .unwrap_or_default(),
        fetch: matches!(row.get::<&str, _>("fetch_state"), "pending" | "retry"),
        capture: matches!(row.get::<&str, _>("capture_state"), "pending" | "retry"),
        fetch_state: LinkJobState::parse(row.get("fetch_state"))?,
        capture_state: LinkJobState::parse(row.get("capture_state"))?,
    }))
}

pub(super) async fn disable(
    pool: &SqlitePool,
    request: &CaptureRequest,
    stage: Option<Stage>,
    reason: Option<LinkDisabledReason>,
    message: Option<&str>,
) -> Result<(), String> {
    let reason = reason.map(|reason| match reason {
        LinkDisabledReason::Privacy => "privacy",
        LinkDisabledReason::PrivateAddress => "private_address",
        LinkDisabledReason::NonHtml => "non_html",
        LinkDisabledReason::TooLarge => "too_large",
        LinkDisabledReason::UnsupportedPlatform => "unsupported_platform",
    });
    let query = match stage {
        Some(Stage::Fetch) => "UPDATE link_capture_jobs SET fetch_state = 'disabled', disabled_reason = $2, last_error = $3 WHERE job_id = $1",
        Some(Stage::Capture) => "UPDATE link_capture_jobs SET capture_state = 'disabled', disabled_reason = $2, last_error = $3 WHERE job_id = $1",
        None => "UPDATE link_capture_jobs SET fetch_state = 'disabled', capture_state = 'disabled', disabled_reason = $2, last_error = $3 WHERE job_id = $1",
    };
    sqlx::query(query)
        .bind(&request.job_id)
        .bind(reason)
        .bind(message)
        .execute(pool)
        .await
        .map_err(|error| error.to_string())?;
    Ok(())
}

pub(super) async fn fail_capture(
    pool: &SqlitePool,
    job: &PendingJob,
    upgraded_http: bool,
    message: &str,
) -> Result<(), String> {
    let request = &job.request;
    if !upgraded_http {
        return retry(pool, request, Stage::Capture, message).await;
    }
    let mut transaction = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|error| error.to_string())?;
    if !super::store::completion_matches(&mut transaction, request).await? {
        return Ok(());
    }
    let CaptureTarget::Ordinary { memory_id } = &request.target else {
        return Ok(());
    };
    let current = super::store::read(&mut transaction, memory_id).await?;
    if !current.job.as_ref().is_some_and(|job| {
        matches!(
            job.capture_state,
            super::model::LinkJobState::Pending | super::model::LinkJobState::Retry
        )
    }) {
        return Ok(());
    }
    let code = if super::sink::baseline_matches(&current.details, &job.expected, true) {
        super::capture::INSECURE_PAGE
    } else {
        "Link changed. Capture again to refresh it."
    };
    log::warn!(
        "Secure screenshot attempt for HTTP link job={} failed: {message}",
        request.job_id
    );
    sqlx::query("UPDATE link_capture_jobs SET capture_state = 'disabled', disabled_reason = NULL, last_error = $2, retry_at = NULL WHERE job_id = $1 AND capture_state IN ('pending','retry')")
        .bind(&request.job_id).bind(code)
        .execute(&mut *transaction).await.map_err(|error| error.to_string())?;
    transaction
        .commit()
        .await
        .map_err(|error| error.to_string())?;
    Ok(())
}

pub(super) async fn retry(
    pool: &SqlitePool,
    request: &CaptureRequest,
    stage: Stage,
    message: &str,
) -> Result<(), String> {
    let query = match stage {
        Stage::Fetch => "UPDATE link_capture_jobs SET fetch_state = 'retry', attempts = attempts + 1, retry_at = $2, last_error = CASE WHEN capture_state = 'disabled' THEN last_error ELSE $3 END WHERE job_id = $1",
        Stage::Capture => "UPDATE link_capture_jobs SET capture_state = 'retry', attempts = attempts + 1, retry_at = $2, last_error = $3 WHERE job_id = $1",
    };
    let attempts: Option<i64> =
        sqlx::query_scalar("SELECT attempts FROM link_capture_jobs WHERE job_id = $1")
            .bind(&request.job_id)
            .fetch_optional(pool)
            .await
            .map_err(|error| error.to_string())?;
    let delay = retry_delay_ms(attempts.unwrap_or(0));
    sqlx::query(query)
        .bind(&request.job_id)
        .bind(chrono::Utc::now().timestamp_millis().saturating_add(delay))
        .bind(message.chars().take(1024).collect::<String>())
        .execute(pool)
        .await
        .map_err(|error| error.to_string())?;
    Ok(())
}

fn retry_delay_ms(attempts: i64) -> i64 {
    5_000_i64
        .saturating_mul(1_i64 << attempts.clamp(0, 8))
        .min(30 * 60 * 1000)
}

pub(super) async fn renew_session(pool: &SqlitePool) -> Result<(), String> {
    sqlx::query("UPDATE link_capture_jobs SET attempts = 0, retry_at = NULL WHERE fetch_state = 'retry' OR capture_state = 'retry'").execute(pool).await.map_err(|error| error.to_string())?;
    Ok(())
}
