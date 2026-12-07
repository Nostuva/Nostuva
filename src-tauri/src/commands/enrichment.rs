use crate::db;
use crate::enrichment::{
    analysis_enabled, cancel_jobs_for_memory, create_jobs, get_jobs_by_ids, get_stats,
    load_settings, EnrichmentWorker, ANALYSIS_OFF_MESSAGE,
};
use crate::structs::{EnrichmentStats, JobType};
use tauri::{AppHandle, Manager};

#[tauri::command]
pub async fn enrich_memory_manual(
    app: AppHandle,
    memory_id: String,
    job_types: Vec<String>,
) -> Result<Vec<String>, String> {
    if !analysis_enabled() {
        return Err(ANALYSIS_OFF_MESSAGE.to_string());
    }
    let pool = db::get_pool(&app)?;

    let valid_types: Vec<JobType> = job_types
        .iter()
        .filter_map(|t| JobType::try_from(t.as_str()).ok())
        .collect();

    if valid_types.is_empty() {
        return Err("No valid job types specified".to_string());
    }

    let settings = crate::enrichment::load_settings(&pool)
        .await
        .unwrap_or_default();
    let mut enabled_types = valid_types;
    let cloud_allowed = crate::enrichment::cloud::kind_of(&pool, &memory_id)
        .await?
        .is_some_and(|kind| settings.cloud_ai.model_for(kind).is_some());
    enabled_types.retain(|job| match job {
        JobType::VlmTagging => cloud_allowed,
        _ => crate::enrichment::producer_enabled(&settings, *job),
    });
    if enabled_types.is_empty() {
        return Err("Requested job types are disabled by enrichment settings".to_string());
    }

    let job_ids = create_jobs(&pool, &memory_id, &enabled_types).await?;

    if !job_ids.is_empty() {
        log::debug!(
            "enqueued {} job(s) for memory={}: {:?}",
            job_ids.len(),
            memory_id,
            enabled_types
        );
        let worker = EnrichmentWorker::new();
        let jobs = get_jobs_by_ids(&pool, &job_ids).await?;
        for job in &jobs {
            if let Err(e) = worker.process_job(&app, &pool, job).await {
                log::error!(
                    "[{:?}] job={} memory={} failed ({} error characters; details in job state)",
                    job.job_type,
                    job.id,
                    job.memory_id,
                    e.len()
                );
            }
        }
    }

    Ok(job_ids)
}

#[tauri::command]
pub async fn process_pending_enrichments(
    app: AppHandle,
    limit: Option<i64>,
) -> Result<i64, String> {
    if !analysis_enabled() {
        return Ok(0);
    }
    let pool = db::get_pool(&app)?;
    let settings = load_settings(&pool).await.unwrap_or_default();
    let limit = limit.unwrap_or(settings.max_concurrent_jobs.max(1) as i64);

    let worker = EnrichmentWorker::new();
    let count = worker.process_pending(&app, &pool, limit).await?;

    Ok(count)
}

#[tauri::command]
pub fn get_analysis_enabled() -> bool {
    analysis_enabled()
}

#[tauri::command]
pub async fn get_enrichment_status(app: AppHandle) -> Result<EnrichmentStats, String> {
    let pool = db::get_pool(&app)?;
    let stats = get_stats(&pool).await?;

    Ok(stats)
}

#[tauri::command]
pub async fn cancel_enrichment(app: AppHandle, memory_id: String) -> Result<i64, String> {
    let pool = db::get_pool(&app)?;
    let cancelled = cancel_jobs_for_memory(&pool, &memory_id).await?;

    log::debug!("cancelled {} job(s) for memory={}", cancelled, memory_id);
    Ok(cancelled)
}

#[tauri::command]
pub async fn get_memory_signals(
    app: AppHandle,
    memory_id: String,
) -> Result<Vec<serde_json::Value>, String> {
    let pool = db::get_pool(&app)?;
    memory_signals(&pool, &memory_id).await
}

pub(crate) async fn memory_signals(
    pool: &sqlx::SqlitePool,
    memory_id: &str,
) -> Result<Vec<serde_json::Value>, String> {
    crate::vault_locks::ensure_memory_open(pool, memory_id).await?;

    let rows = sqlx::query(
        "SELECT id, signal_type, producer, confidence, data_json, version, created_at FROM memory_signals WHERE memory_id = $1 ORDER BY created_at DESC",
    )
    .bind(memory_id)
    .fetch_all(pool)
    .await
    .map_err(|e| format!("Failed to fetch signals: {}", e))?;

    use sqlx::Row;
    let signals: Vec<serde_json::Value> = rows
        .iter()
        .map(|row| {
            let data_str: String = row.get("data_json");
            let data: serde_json::Value =
                serde_json::from_str(&data_str).unwrap_or(serde_json::Value::Null);

            serde_json::json!({
                "id": row.get::<String, _>("id"),
                "signal_type": row.get::<String, _>("signal_type"),
                "producer": row.get::<String, _>("producer"),
                "confidence": row.get::<Option<f64>, _>("confidence"),
                "data": data,
                "version": row.get::<Option<String>, _>("version"),
                "created_at": row.get::<i64, _>("created_at"),
            })
        })
        .collect();

    Ok(signals)
}

#[tauri::command]
pub async fn get_memory_auto_tags(
    app: AppHandle,
    memory_id: String,
) -> Result<Vec<serde_json::Value>, String> {
    let pool = db::get_pool(&app)?;
    memory_auto_tags(&pool, &memory_id).await
}

pub(crate) async fn memory_auto_tags(
    pool: &sqlx::SqlitePool,
    memory_id: &str,
) -> Result<Vec<serde_json::Value>, String> {
    crate::vault_locks::ensure_memory_open(pool, memory_id).await?;

    let rows = sqlx::query(
        "SELECT tag_name, tag_key, confidence, source
         FROM memory_tags
         WHERE memory_id = $1 AND added_by = 'auto'
         ORDER BY confidence DESC, tag_key",
    )
    .bind(memory_id)
    .fetch_all(pool)
    .await
    .map_err(|e| format!("Failed to fetch auto tags: {}", e))?;

    use sqlx::Row;
    let tags: Vec<serde_json::Value> = rows
        .iter()
        .map(|row| {
            serde_json::json!({
                "tag_name": row.get::<String, _>("tag_name"),
                "tag_key": row.get::<String, _>("tag_key"),
                "added_by": "auto",
                "confidence": row.get::<Option<f64>, _>("confidence"),
                "source": row.get::<Option<String>, _>("source"),
            })
        })
        .collect();

    Ok(tags)
}

#[derive(serde::Serialize, sqlx::FromRow)]
pub struct ImageAnalysisStep {
    job_type: String,
    status: String,
    error: Option<String>,
    completed_at: Option<i64>,
}

#[derive(serde::Serialize)]
pub struct ImageAnalysisDetails {
    text: Option<String>,
    steps: Vec<ImageAnalysisStep>,
}

#[derive(serde::Serialize, sqlx::FromRow)]
pub struct CloudDescription {
    text: Option<String>,
    model: Option<String>,
    /// The memory's latest cloud job is waiting (queued, or held by a pause).
    waiting: bool,
    /// Why the latest cloud job failed, when it did.
    failed: Option<String>,
}

/// The cloud-written description of any memory kind, and whether a cloud job is still waiting.
#[tauri::command]
pub async fn cloud_description(app: AppHandle, memory_id: String) -> Result<CloudDescription, String> {
    use crate::enrichment::cloud::CLOUD_PRODUCER_PREFIX;
    let pool = db::get_pool(&app)?;
    crate::vault_locks::ensure_memory_open(&pool, &memory_id).await?;
    sqlx::query_as(
        "WITH latest AS (
           SELECT s.data_json FROM memory_signals s
            WHERE s.memory_id = $1 AND s.signal_type = 'caption'
              AND substr(s.producer, 1, length($2)) = $2
              AND trim(COALESCE(json_extract(s.data_json, '$.text'), '')) <> ''
            ORDER BY s.created_at DESC, s.rowid DESC LIMIT 1)
         SELECT json_extract(latest.data_json, '$.text') AS text,
                json_extract(latest.data_json, '$.model') AS model,
                EXISTS (SELECT 1 FROM enrichment_jobs j WHERE j.memory_id = m.id
                          AND j.job_type = 'vlm_tagging' AND j.status = 'pending') AS waiting,
                (SELECT CASE WHEN j.status = 'failed' THEN j.error END FROM enrichment_jobs j WHERE j.memory_id = m.id AND j.job_type = 'vlm_tagging'
                  ORDER BY j.created_at DESC, j.rowid DESC LIMIT 1) AS failed
           FROM memories m LEFT JOIN latest ON 1
          WHERE m.id = $1 AND m.deleted_at IS NULL",
    )
    .bind(&memory_id)
    .bind(CLOUD_PRODUCER_PREFIX)
    .fetch_optional(&pool)
    .await
    .map_err(|error| error.to_string())
    .map(|found| {
        found.unwrap_or(CloudDescription {
            text: None,
            model: None,
            waiting: false,
            failed: None,
        })
    })
}

/// Videos whose cloud job waits for the WebView to capture a few still frames.
#[tauri::command]
pub async fn cloud_videos_awaiting_frames(
    app: AppHandle,
) -> Result<Vec<crate::enrichment::cloud::AwaitingVideo>, String> {
    crate::enrichment::cloud::videos_awaiting_frames(&db::get_pool(&app)?).await
}

/// Stores a waiting video's still frames (base64 JPEG) and wakes the queue to send them.
#[tauri::command]
pub async fn save_cloud_video_frames(
    app: AppHandle,
    memory_id: String,
    frames: Vec<String>,
) -> Result<(), String> {
    crate::enrichment::cloud::save_video_frames(&db::get_pool(&app)?, &memory_id, &frames).await?;
    if let Some(runner) = app.try_state::<crate::enrichment::background::EnrichmentRunner>() {
        runner.wake();
    }
    Ok(())
}

/// The WebView couldn't take frames from a waiting video, so its cloud job fails instead of waiting forever.
#[tauri::command]
pub async fn fail_cloud_video_frames(app: AppHandle, memory_id: String) -> Result<(), String> {
    use tauri::Emitter;
    crate::enrichment::cloud::fail_video_frames(&db::get_pool(&app)?, &memory_id).await?;
    let _ = app.emit(
        "enrichment:progress",
        serde_json::json!({ "memory_id": memory_id, "job_type": "vlm_tagging", "status": "failed" }),
    );
    Ok(())
}

/// Removes the cloud-written description; the person's own description is a different field.
#[tauri::command]
pub async fn remove_cloud_description(app: AppHandle, memory_id: String) -> Result<(), String> {
    let pool = db::get_pool(&app)?;
    crate::enrichment::persist::clear_signals_by_producer_prefix(
        &pool,
        &memory_id,
        crate::media::SignalType::Caption,
        crate::enrichment::cloud::CLOUD_PRODUCER_PREFIX,
    )
    .await
    .map(|_| ())
}

#[tauri::command]
pub async fn image_analysis_details(
    app: AppHandle,
    memory_id: String,
) -> Result<ImageAnalysisDetails, String> {
    let pool = db::get_pool(&app)?;
    crate::vault_locks::ensure_memory_open(&pool, &memory_id).await?;
    let text = sqlx::query_scalar(
        "SELECT json_extract(s.data_json, '$.text')
           FROM memory_signals s JOIN memories m ON m.id = s.memory_id
          WHERE s.memory_id = ? AND m.type = 'image' AND m.deleted_at IS NULL
            AND s.signal_type = 'ocr' AND trim(json_extract(s.data_json, '$.text')) <> ''
          ORDER BY s.created_at DESC LIMIT 1",
    )
    .bind(&memory_id)
    .fetch_optional(&pool)
    .await
    .map_err(|error| error.to_string())?;
    let steps = sqlx::query_as(
        "WITH jobs AS (
           SELECT j.job_type, j.status, j.error, j.completed_at,
                  row_number() OVER (PARTITION BY j.job_type ORDER BY j.created_at DESC, j.rowid DESC) AS latest
             FROM enrichment_jobs j JOIN memories m ON m.id = j.memory_id
            WHERE j.memory_id = ? AND m.type = 'image' AND m.deleted_at IS NULL
         )
         SELECT job_type, status, error, completed_at FROM jobs WHERE latest = 1
         UNION ALL
         SELECT signal_type, 'completed', NULL, max(s.created_at)
           FROM memory_signals s JOIN memories m ON m.id = s.memory_id
          WHERE s.memory_id = ? AND m.type = 'image' AND m.deleted_at IS NULL
            AND s.signal_type IN ('color', 'ocr', 'embedding')
            AND NOT EXISTS (SELECT 1 FROM jobs WHERE job_type = s.signal_type)
          GROUP BY signal_type",
    )
    .bind(&memory_id)
    .bind(&memory_id)
    .fetch_all(&pool)
    .await
    .map_err(|error| error.to_string())?;
    Ok(ImageAnalysisDetails { text, steps })
}
