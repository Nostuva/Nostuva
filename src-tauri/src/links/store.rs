use sqlx::{Row, SqliteConnection, SqlitePool};

use super::model::{
    CaptureMode, CreateLinkInput, LinkDetails, LinkDisabledReason, LinkJob, LinkJobState,
    LinkMemory, UpdateLinkInput,
};
use super::validation::page_url;
use crate::sync::capture::{ResourceKind, ResourceRef};

pub const FETCH_ENABLED_KEY: &str = "links.fetch_enabled";

fn database_error(error: sqlx::Error) -> String {
    format!("Link storage failed: {error}")
}

pub async fn create(pool: &SqlitePool, input: CreateLinkInput) -> Result<LinkMemory, String> {
    create_with_capture_support(pool, input, super::capture::platform_supports_capture()).await
}

pub(super) async fn create_with_capture_support(
    pool: &SqlitePool,
    input: CreateLinkInput,
    capture_supported: bool,
) -> Result<LinkMemory, String> {
    let url = page_url(&input.url)?.to_string();
    if input
        .request_id
        .as_ref()
        .is_some_and(|id| id.is_empty() || id.len() > 128)
    {
        return Err("Invalid link creation request id".into());
    }
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(database_error)?;
    if let Some(request_id) = &input.request_id {
        let receipt = sqlx::query("SELECT memory_id, source_url, space_id FROM link_creation_receipts WHERE request_id = $1")
            .bind(request_id).fetch_optional(&mut *tx).await.map_err(database_error)?;
        if let Some(row) = receipt {
            if row.get::<String, _>("source_url").is_empty() {
                return Err("Link creation request was already committed and retired".into());
            }
            if row.get::<String, _>("source_url") != url
                || row.get::<Option<String>, _>("space_id") != input.space_id
            {
                return Err("Link creation request was already used for another target".into());
            }
            return read(&mut tx, &row.get::<String, _>("memory_id")).await;
        }
    }
    if let Some(space_id) = &input.space_id {
        let sealed = crate::vault_locks::is_sealed_resource(
            &mut *tx,
            &ResourceRef::new(ResourceKind::Space, space_id),
        )
        .await
        .map_err(database_error)?;
        if sealed {
            return Err("Protected links must use the sealed session path".into());
        }
        let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM spaces WHERE id = $1)")
            .bind(space_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(database_error)?;
        if !exists {
            return Err("Space not found".into());
        }
    }
    let payload =
        serde_json::to_string(&LinkDetails::default()).map_err(|error| error.to_string())?;
    let id: String = sqlx::query_scalar("INSERT INTO memories (type, source_url, source_kind, payload_json) VALUES ('link', $1, 'web', $2) RETURNING id")
        .bind(&url).bind(payload).fetch_one(&mut *tx).await.map_err(database_error)?;
    if let Some(space_id) = &input.space_id {
        sqlx::query("INSERT INTO space_memories (space_id, memory_id) VALUES ($1, $2)")
            .bind(space_id)
            .bind(&id)
            .execute(&mut *tx)
            .await
            .map_err(database_error)?;
    }
    queue_generation(&mut tx, &id, capture_supported).await?;
    if let Some(request_id) = &input.request_id {
        sqlx::query("INSERT INTO link_creation_receipts (request_id, memory_id, source_url, space_id) VALUES ($1, $2, $3, $4)")
            .bind(request_id).bind(&id).bind(url).bind(input.space_id).execute(&mut *tx).await.map_err(database_error)?;
    }
    let result = read(&mut tx, &id).await?;
    tx.commit().await.map_err(database_error)?;
    log::debug!("Created link memory [{id}]");
    Ok(result)
}

pub async fn get(pool: &SqlitePool, memory_id: &str) -> Result<LinkMemory, String> {
    let mut conn = pool.acquire().await.map_err(database_error)?;
    read(&mut conn, memory_id).await
}

pub(super) async fn read(
    conn: &mut SqliteConnection,
    memory_id: &str,
) -> Result<LinkMemory, String> {
    crate::vault_locks::ensure_memory_open(&mut *conn, memory_id).await?;
    let row = sqlx::query("SELECT source_url, title, description, payload_json FROM memories WHERE id = $1 AND type = 'link' AND deleted_at IS NULL")
        .bind(memory_id).fetch_optional(&mut *conn).await.map_err(database_error)?
        .ok_or("Link not found or deleted")?;
    let details = match row.get::<Option<String>, _>("payload_json") {
        Some(value) => serde_json::from_str(&value).map_err(|_| "Invalid stored link details")?,
        None => LinkDetails::default(),
    };
    let mut job = sqlx::query("SELECT * FROM link_capture_jobs WHERE memory_id = $1")
        .bind(memory_id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(database_error)?
        .map(|row| -> Result<LinkJob, String> {
            Ok(LinkJob {
                job_id: row.get("job_id"),
                memory_id: memory_id.to_string(),
                source_url: row.get("source_url"),
                fetch_generation: row.get("fetch_generation"),
                capture_generation: row.get("capture_generation"),
                fetch_state: LinkJobState::parse(row.get("fetch_state"))?,
                capture_state: LinkJobState::parse(row.get("capture_state"))?,
                attempts: row.get("attempts"),
                retry_at: row.get("retry_at"),
                last_error: row.get("last_error"),
                disabled_reason: row
                    .get::<Option<String>, _>("disabled_reason")
                    .as_deref()
                    .map(LinkDisabledReason::parse)
                    .transpose()?,
            })
        })
        .transpose()?;
    let enabled: Option<String> = sqlx::query_scalar("SELECT value FROM app_meta WHERE key = $1")
        .bind(FETCH_ENABLED_KEY)
        .fetch_optional(&mut *conn)
        .await
        .map_err(database_error)?;
    if enabled.as_deref() == Some("false") {
        if let Some(job) = &mut job {
            let fetch = matches!(job.fetch_state, LinkJobState::Pending | LinkJobState::Retry);
            let capture = matches!(
                job.capture_state,
                LinkJobState::Pending | LinkJobState::Retry
            );
            if fetch {
                job.fetch_state = LinkJobState::Disabled;
            }
            if capture {
                job.capture_state = LinkJobState::Disabled;
            }
            if fetch || capture {
                job.disabled_reason = Some(LinkDisabledReason::Privacy);
            }
        }
    }
    Ok(LinkMemory {
        memory_id: memory_id.to_string(),
        source_url: row
            .get::<Option<String>, _>("source_url")
            .ok_or("Link has no URL")?,
        title: row.get("title"),
        description: row.get("description"),
        details,
        job,
        mode: CaptureMode::Automatic,
    })
}

pub async fn update(pool: &SqlitePool, input: UpdateLinkInput) -> Result<LinkMemory, String> {
    update_with_capture_support(pool, input, super::capture::platform_supports_capture()).await
}

pub(super) async fn update_with_capture_support(
    pool: &SqlitePool,
    input: UpdateLinkInput,
    capture_supported: bool,
) -> Result<LinkMemory, String> {
    let url = page_url(&input.url)?.to_string();
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(database_error)?;
    let current = read(&mut tx, &input.memory_id).await?;
    if current.source_url != input.expected_source_url
        || current.title != input.expected_title
        || current.description != input.expected_description
    {
        return Err("Link changed; reload before saving".into());
    }
    let changed_url = current.source_url != url;
    let empty_details = LinkDetails::default();
    let payload = serde_json::to_string(&empty_details).map_err(|error| error.to_string())?;
    sqlx::query("UPDATE memories SET source_url = $2, title = $3, description = $4, payload_json = CASE WHEN $7 THEN $5 ELSE payload_json END, updated_at = $6 WHERE id = $1")
        .bind(&input.memory_id).bind(url).bind(input.title).bind(input.description).bind(payload)
        .bind(crate::vault_write::now_ms()).bind(changed_url).execute(&mut *tx).await.map_err(database_error)?;
    if changed_url {
        let body: Option<String> =
            sqlx::query_scalar("SELECT body FROM memories WHERE id = $1 AND deleted_at IS NULL")
                .bind(&input.memory_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(database_error)?;
        super::sink::detach_removed(
            &mut tx,
            &input.memory_id,
            &current.details,
            &empty_details,
            body.as_deref(),
        )
        .await?;
        queue_generation(&mut tx, &input.memory_id, capture_supported).await?;
    }
    let result = read(&mut tx, &input.memory_id).await?;
    tx.commit().await.map_err(database_error)?;
    Ok(result)
}

pub async fn request_capture(pool: &SqlitePool, memory_id: &str) -> Result<LinkMemory, String> {
    request_with_capture_support(pool, memory_id, super::capture::platform_supports_capture()).await
}

pub(super) async fn request_with_capture_support(
    pool: &SqlitePool,
    memory_id: &str,
    capture_supported: bool,
) -> Result<LinkMemory, String> {
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(database_error)?;
    let current = read(&mut tx, memory_id).await?;
    page_url(&current.source_url)?;
    queue_generation(&mut tx, memory_id, capture_supported).await?;
    let result = read(&mut tx, memory_id).await?;
    tx.commit().await.map_err(database_error)?;
    Ok(result)
}

pub async fn queue_new_generation(
    conn: &mut SqliteConnection,
    memory_id: &str,
) -> Result<(), String> {
    queue_generation(conn, memory_id, super::capture::platform_supports_capture()).await
}

async fn queue_generation(
    conn: &mut SqliteConnection,
    memory_id: &str,
    capture_supported: bool,
) -> Result<(), String> {
    let enabled: Option<String> = sqlx::query_scalar("SELECT value FROM app_meta WHERE key = $1")
        .bind(FETCH_ENABLED_KEY)
        .fetch_optional(&mut *conn)
        .await
        .map_err(database_error)?;
    let (fetch_state, capture_state, reason) =
        super::queue::generation_states(enabled.as_deref() != Some("false"), capture_supported);
    sqlx::query("INSERT INTO link_capture_jobs (memory_id, job_id, fetch_generation, capture_generation, fetch_state, capture_state, source_url, disabled_reason, expected_details_json) SELECT $1, $2, $3, $4, $5, $6, source_url, $7, COALESCE(payload_json, 'null') FROM memories WHERE id = $1 AND type = 'link' AND deleted_at IS NULL
        ON CONFLICT(memory_id) DO UPDATE SET job_id = excluded.job_id, fetch_generation = excluded.fetch_generation, capture_generation = excluded.capture_generation, fetch_state = excluded.fetch_state, capture_state = excluded.capture_state, source_url = excluded.source_url, disabled_reason = excluded.disabled_reason, expected_details_json = excluded.expected_details_json, attempts = 0, retry_at = NULL, last_error = NULL")
        .bind(memory_id).bind(uuid::Uuid::new_v4().to_string()).bind(uuid::Uuid::new_v4().to_string()).bind(uuid::Uuid::new_v4().to_string()).bind(fetch_state).bind(capture_state).bind(reason)
        .execute(conn).await.map_err(database_error)?;
    Ok(())
}

pub async fn completion_matches(
    conn: &mut SqliteConnection,
    request: &super::capture::CaptureRequest,
) -> Result<bool, String> {
    let super::capture::CaptureTarget::Ordinary { memory_id } = &request.target else {
        return Err("Protected capture cannot use ordinary link storage".into());
    };
    sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM link_capture_jobs j JOIN memories m ON m.id = j.memory_id
        WHERE m.id = $1 AND m.type = 'link' AND m.deleted_at IS NULL AND m.source_url = $2 AND j.source_url = $2
        AND j.job_id = $3 AND j.fetch_generation = $4 AND j.capture_generation = $5)")
        .bind(memory_id).bind(&request.url).bind(&request.job_id).bind(&request.fetch_generation).bind(&request.capture_generation)
        .fetch_one(conn).await.map_err(database_error)
}

pub(crate) async fn received_capture(
    conn: &mut SqliteConnection,
    memory_id: &str,
    previous_payload: Option<&str>,
    payload: Option<&str>,
) -> Result<(), String> {
    let Some(current) = payload.and_then(|value| serde_json::from_str::<LinkDetails>(value).ok())
    else {
        return Ok(());
    };
    if current.screenshots.len() != 2 || super::validation::details(&current).is_err() {
        return Ok(());
    }
    if let Some(previous) =
        previous_payload.and_then(|value| serde_json::from_str::<LinkDetails>(value).ok())
    {
        if previous.captured_at == current.captured_at
            && previous.screenshots.len() == current.screenshots.len()
            && previous
                .screenshots
                .iter()
                .all(|image| current.screenshots.contains(image))
        {
            return Ok(());
        }
    }
    sqlx::query("UPDATE link_capture_jobs SET capture_state = 'ready', last_error = NULL, retry_at = NULL WHERE memory_id = $1 AND capture_state = 'disabled' AND disabled_reason IS NULL AND last_error = $2")
        .bind(memory_id).bind(super::capture::INSECURE_PAGE).execute(conn).await.map_err(database_error)?;
    Ok(())
}
