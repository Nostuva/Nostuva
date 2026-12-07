use crate::db;
use crate::enrichment::{
    analysis_enabled, job_types_for_import, producer_enabled, queue, job_waits,
    EnrichmentWorker,
};
use crate::media::embeddings::{EmbeddingGemmaEncoder, EMBEDDING_MODEL_KEY, MODEL_VERSION};
use crate::structs::JobType;
use sqlx::{Row, SqlitePool};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::Notify;

const IDLE_INTERVAL: Duration = Duration::from_secs(30);
const PENDING_BATCH: i64 = 5000;
const BACKFILL_BATCH: i64 = 500;
#[cfg(not(feature = "captions"))]
const BACKFILL_JOB_TYPES: [JobType; 3] = [JobType::Color, JobType::Embedding, JobType::Ocr];
#[cfg(feature = "captions")]
const BACKFILL_JOB_TYPES: [JobType; 4] = [
    JobType::Color,
    JobType::Embedding,
    JobType::Ocr,
    JobType::Vlm,
];

pub struct EnrichmentRunner {
    wake: Notify,
}

impl EnrichmentRunner {
    pub fn new() -> Self {
        Self {
            wake: Notify::new(),
        }
    }

    pub fn wake(&self) {
        self.wake.notify_one();
    }
}

pub fn start(app: AppHandle) {
    if !analysis_enabled() {
        log::debug!("Background enrichment off in this dev build");
        return;
    }
    tauri::async_runtime::spawn(async move {
        run(app).await;
    });
}

async fn run(app: AppHandle) {
    let pool = match db::get_pool(&app) {
        Ok(pool) => pool,
        Err(error) => {
            log::error!("Background enrichment not started: {}", error);
            return;
        }
    };

    if let Err(error) = requeue_interrupted(&pool).await {
        log::warn!("Failed to requeue interrupted enrichment jobs: {}", error);
    }

    let runner = app.state::<EnrichmentRunner>();
    if let Some(policy) = app.try_state::<std::sync::Arc<crate::network::policy::NetworkPolicy>>() {
        tauri::async_runtime::spawn(wake_when_network_opens(
            app.clone(),
            policy.subscribe_allowed(),
        ));
    }
    let mut sweep = true;
    loop {
        if sweep {
            match enqueue_missing(&pool).await {
                Ok(0) => {}
                Ok(count) => log::info!("Queued {} enrichment job(s) for saved memories", count),
                Err(error) => log::warn!("Enrichment backfill failed: {}", error),
            }
        }
        match enqueue_edited_notes(&pool).await {
            Ok(0) => {}
            Ok(count) => log::info!("Queued {} note embedding job(s)", count),
            Err(error) => log::warn!("Note embedding backfill failed: {}", error),
        }
        if let Err(error) = enqueue_edited_links(&pool).await {
            log::warn!("Link analysis backfill failed: {error}");
        }
        match enqueue_cloud(&pool).await {
            Ok(0) => {}
            Ok(count) => {
                log::info!("Queued {count} cloud AI job(s)");
                // A queued video waits for the WebView to capture its frames.
                let _ = app.emit("enrichment:cloud-frames-needed", ());
            }
            Err(error) => log::warn!("Cloud AI queueing failed: {error}"),
        }
        if let Err(error) = super::cloud::sweep_frames(&pool).await {
            log::warn!("Cloud AI frame cleanup failed: {error}");
        }

        if let Err(error) = drain(&app, &pool).await {
            log::warn!("Background enrichment pass failed: {}", error);
        }

        sweep = tokio::time::timeout(IDLE_INTERVAL, runner.wake.notified())
            .await
            .is_ok();
    }
}

async fn wake_when_network_opens(app: AppHandle, mut allowed: tokio::sync::watch::Receiver<bool>) {
    while allowed.changed().await.is_ok() {
        if *allowed.borrow_and_update() {
            app.state::<EnrichmentRunner>().wake();
        }
    }
}

async fn requeue_interrupted(pool: &SqlitePool) -> Result<(), String> {
    sqlx::query(
        "UPDATE enrichment_jobs SET status = 'pending', started_at = NULL WHERE status = 'running'",
    )
    .execute(pool)
    .await
    .map_err(|e| format!("Failed to requeue running jobs: {}", e))?;
    sqlx::query("UPDATE enrichment_jobs SET status = 'cancelled' WHERE id IN (
        SELECT id FROM (SELECT j.id, row_number() OVER (PARTITION BY j.memory_id, j.job_type ORDER BY j.created_at DESC, j.id DESC) AS position
        FROM enrichment_jobs j JOIN memories m ON m.id = j.memory_id WHERE m.type = 'link' AND j.status = 'pending') WHERE position > 1)")
        .execute(pool).await.map_err(|error| error.to_string())?;
    Ok(())
}

pub async fn enqueue_missing(pool: &SqlitePool) -> Result<usize, String> {
    let settings = queue::load_settings(pool).await.unwrap_or_default();
    if !settings.auto_enrich_on_import {
        return Ok(0);
    }

    let mut created = 0;
    for job_type in BACKFILL_JOB_TYPES {
        let rows = sqlx::query(
            r#"SELECT m.id AS memory_id, primary_attachment.mime_type AS mime_type
            FROM memories m
            JOIN attachments primary_attachment ON primary_attachment.id = (
                SELECT ma.attachment_id FROM memory_attachments ma
                WHERE ma.memory_id = m.id
                ORDER BY ma.position ASC, ma.created_at ASC
                LIMIT 1
            )
            WHERE m.deleted_at IS NULL
              AND NOT EXISTS (SELECT 1 FROM held_attachments h WHERE h.attachment_id = primary_attachment.id)
              AND primary_attachment.mime_type LIKE 'image/%'
              AND primary_attachment.mime_type NOT LIKE '%svg%'
              AND NOT EXISTS (
                SELECT 1 FROM enrichment_jobs j
                WHERE j.memory_id = m.id AND j.job_type = $1 AND j.status != 'cancelled'
              )
            LIMIT $2"#,
        )
        .bind(job_type)
        .bind(BACKFILL_BATCH)
        .fetch_all(pool)
        .await
        .map_err(|e| format!("Failed to find memories without enrichment: {}", e))?;

        for row in rows {
            let memory_id: String = row.get("memory_id");
            let mime_type: String = row.get("mime_type");
            if !job_types_for_import(&settings, &mime_type, || false).contains(&job_type) {
                continue;
            }
            created += queue::create_jobs(pool, &memory_id, &[job_type])
                .await?
                .len();
        }
    }
    created += enqueue_outdated_embeddings(pool).await?;
    Ok(created)
}

async fn enqueue_outdated_embeddings(pool: &SqlitePool) -> Result<usize, String> {
    let mut created = 0;
    loop {
        let memory_ids: Vec<String> = sqlx::query_scalar(
            r#"SELECT DISTINCT s.memory_id
            FROM memory_signals s
            JOIN memories m ON m.id = s.memory_id
            WHERE s.signal_type = 'embedding'
              AND NOT (s.model_id = $1 AND COALESCE(s.version, '') = $2)
              AND m.deleted_at IS NULL
              AND NOT EXISTS (
                SELECT 1 FROM enrichment_jobs j
                WHERE j.memory_id = s.memory_id AND j.job_type = $3
                  AND (j.status IN ('pending', 'running')
                       OR (j.status = 'failed' AND j.created_at > s.created_at))
              )
            LIMIT $4"#,
        )
        .bind(EMBEDDING_MODEL_KEY)
        .bind(MODEL_VERSION)
        .bind(JobType::Embedding)
        .bind(BACKFILL_BATCH)
        .fetch_all(pool)
        .await
        .map_err(|e| format!("Failed to find outdated embeddings: {}", e))?;

        if memory_ids.is_empty() {
            return Ok(created);
        }
        for memory_id in &memory_ids {
            created += queue::create_jobs(pool, memory_id, &[JobType::Embedding])
                .await?
                .len();
        }
    }
}

async fn enqueue_edited_notes(pool: &SqlitePool) -> Result<usize, String> {
    let settings = queue::load_settings(pool).await.unwrap_or_default();
    if !settings.auto_enrich_on_import || !producer_enabled(&settings, JobType::Embedding) {
        return Ok(0);
    }
    let mut created = 0;
    loop {
        let memory_ids: Vec<String> = sqlx::query_scalar(
            r#"SELECT m.id
            FROM memories m
            WHERE m.deleted_at IS NULL
              AND m.type = 'note'
              AND (COALESCE(m.body, '') != '' OR COALESCE(m.title, '') != '')
              AND NOT EXISTS (SELECT 1 FROM memory_attachments ma WHERE ma.memory_id = m.id)
              AND NOT EXISTS (
                SELECT 1 FROM enrichment_jobs j
                WHERE j.memory_id = m.id AND j.job_type = $1
                  AND (j.status IN ('pending', 'running') OR j.created_at >= m.updated_at)
              )
            LIMIT $2"#,
        )
        .bind(JobType::Embedding)
        .bind(BACKFILL_BATCH)
        .fetch_all(pool)
        .await
        .map_err(|e| format!("Failed to find notes to embed: {}", e))?;

        if memory_ids.is_empty() {
            return Ok(created);
        }
        for memory_id in &memory_ids {
            created += queue::create_jobs(pool, memory_id, &[JobType::Embedding])
                .await?
                .len();
        }
    }
}

async fn enqueue_cloud(pool: &SqlitePool) -> Result<usize, String> {
    let settings = queue::load_settings(pool).await?;
    if !settings.auto_enrich_on_import {
        return Ok(0);
    }
    super::cloud::enqueue(pool, &settings).await
}

pub(crate) async fn enqueue_edited_links(pool: &SqlitePool) -> Result<usize, String> {
    let settings = queue::load_settings(pool).await?;
    if !settings.auto_enrich_on_import {
        return Ok(0);
    }
    let ocr = enqueue_link_ocr(pool, &settings).await?;
    if !producer_enabled(&settings, JobType::Embedding) {
        return Ok(ocr);
    }
    let ids: Vec<String> = sqlx::query_scalar(
        "SELECT m.id FROM memories m WHERE m.type = 'link' AND m.deleted_at IS NULL
        AND (COALESCE(m.title, '') != '' OR COALESCE(m.body, '') != '' OR COALESCE(m.description, '') != ''
          OR EXISTS (SELECT 1 FROM memory_attachments ma WHERE ma.memory_id = m.id)
          OR CASE WHEN json_valid(m.payload_json) THEN COALESCE(json_extract(m.payload_json, '$.readableText'), '') != '' ELSE 0 END)
        AND NOT EXISTS (SELECT 1 FROM memory_signals s WHERE s.memory_id = m.id AND s.signal_type = 'embedding'
          AND s.model_id = $1 AND s.version = $2 AND s.created_at >= m.updated_at
          AND s.created_at >= COALESCE((SELECT max(t.created_at) FROM memory_signals t WHERE t.memory_id = m.id AND t.signal_type IN ('ocr', 'caption')), 0))
        AND NOT EXISTS (SELECT 1 FROM enrichment_jobs j WHERE j.memory_id = m.id AND j.job_type = 'embedding'
          AND (j.status IN ('pending', 'running') OR (j.status = 'failed' AND j.created_at >= m.updated_at))) LIMIT $3",
    ).bind(EMBEDDING_MODEL_KEY).bind(MODEL_VERSION).bind(BACKFILL_BATCH).fetch_all(pool).await.map_err(|error| error.to_string())?;
    let mut created = ocr;
    for id in ids {
        created += queue::create_jobs(pool, &id, &[JobType::Embedding])
            .await?
            .len();
    }
    Ok(created)
}

async fn enqueue_link_ocr(
    pool: &SqlitePool,
    settings: &crate::structs::EnrichmentSettings,
) -> Result<usize, String> {
    if !producer_enabled(settings, JobType::Ocr) {
        return Ok(0);
    }
    let ids: Vec<String> = sqlx::query_scalar(
        "SELECT m.id FROM memories m WHERE m.type = 'link' AND m.deleted_at IS NULL
        AND EXISTS(SELECT 1 FROM json_each(CASE WHEN json_valid(m.payload_json) THEN m.payload_json ELSE '{}' END, '$.screenshots') shot
          WHERE shot.type = 'object' AND NOT EXISTS(SELECT 1 FROM memory_signals s
            WHERE s.memory_id = m.id AND s.signal_type = 'ocr'
              AND json_extract(s.data_json, '$.linkRole') = json_extract(shot.value, '$.role')
              AND json_extract(s.data_json, '$.contentHash') = json_extract(shot.value, '$.contentHash')))
        AND NOT EXISTS(SELECT 1 FROM enrichment_jobs j WHERE j.memory_id = m.id AND j.job_type = 'ocr'
          AND (j.status IN ('pending','running') OR (j.status = 'failed' AND j.created_at >= m.updated_at))) LIMIT $1"
    ).bind(BACKFILL_BATCH).fetch_all(pool).await.map_err(|error| error.to_string())?;
    let mut created = 0;
    for id in ids {
        created += queue::create_jobs(pool, &id, &[JobType::Ocr]).await?.len();
    }
    Ok(created)
}

async fn drain(app: &AppHandle, pool: &SqlitePool) -> Result<(), String> {
    let worker = EnrichmentWorker::new();
    loop {
        let runnable = runnable_jobs(app, pool).await?;
        if runnable.is_empty() {
            return Ok(());
        }
        for job in &runnable {
            if let Err(error) = worker.process_job(app, pool, job).await {
                log::warn!(
                    "[{:?}] job={} memory={} failed ({} error characters; details in job state)",
                    job.job_type,
                    job.id,
                    job.memory_id,
                    error.len()
                );
            }
        }
    }
}

async fn runnable_jobs(
    app: &AppHandle,
    pool: &SqlitePool,
) -> Result<Vec<crate::structs::EnrichmentJob>, String> {
    let pending = queue::get_pending(pool, PENDING_BATCH).await?;
    let mut runnable = Vec::new();
    for job in pending {
        let text_only = job.job_type == JobType::Embedding && !sqlx::query_scalar::<_, bool>(
            "SELECT NOT EXISTS(SELECT 1 FROM memories WHERE id = $1 AND type = 'link') AND EXISTS(SELECT 1 FROM memory_attachments ma JOIN attachments a ON a.id = ma.attachment_id WHERE ma.memory_id = $1 AND a.mime_type LIKE 'image/%' AND a.mime_type NOT LIKE '%svg%')",
        ).bind(&job.memory_id).fetch_one(pool).await.map_err(|error| error.to_string())?;
        if !models_available(app, job.job_type, text_only)
            || job_waits(app, job.job_type)
            || (job.job_type == JobType::VlmTagging
                && super::cloud::waits_for_frames(pool, &job.memory_id).await.unwrap_or(true))
        {
            continue;
        }
        match super::links::images_ready(app, pool, &job).await {
            Ok(true) => {}
            Ok(false) => continue,
            Err(error) => {
                sqlx::query("UPDATE enrichment_jobs SET status = 'failed', error = $2, completed_at = $3 WHERE id = $1 AND status = 'pending'")
                    .bind(&job.id).bind(&error).bind(chrono::Utc::now().timestamp_millis()).execute(pool).await.map_err(|error| error.to_string())?;
                let _ = app.emit("enrichment:progress", serde_json::json!({"job_id":job.id,"memory_id":job.memory_id,"job_type":job.job_type,"status":"failed","error":error}));
                continue;
            }
        }
        match memory_state(pool, &job.memory_id).await? {
            MemoryState::Gone => {
                queue::cancel_jobs_for_memory(pool, &job.memory_id).await?;
            }
            MemoryState::Active => runnable.push(job),
        }
    }
    Ok(runnable)
}

enum MemoryState {
    Active,
    Gone,
}

async fn memory_state(pool: &SqlitePool, memory_id: &str) -> Result<MemoryState, String> {
    let row = sqlx::query(r#"SELECT m.deleted_at AS deleted_at FROM memories m WHERE m.id = $1"#)
        .bind(memory_id)
        .fetch_optional(pool)
        .await
        .map_err(|e| format!("Failed to check memory state: {}", e))?;

    Ok(match row {
        None => MemoryState::Gone,
        Some(row) if row.get::<Option<i64>, _>("deleted_at").is_some() => MemoryState::Gone,
        Some(_) => MemoryState::Active,
    })
}

fn models_available(app: &AppHandle, job_type: JobType, text_only: bool) -> bool {
    match job_type {
        JobType::Embedding => crate::commands::models::embedding_model_dir(app)
            .map(|dir| {
                let encoder = EmbeddingGemmaEncoder::new(dir);
                if text_only {
                    encoder.text_files_present()
                } else {
                    encoder.image_files_present()
                }
            })
            .unwrap_or(false),
        JobType::Ocr => crate::commands::models::ocr_model_dir(app)
            .map(|dir| crate::media::ocr::ModelFiles::in_directory(&dir).present())
            .unwrap_or(false),
        #[cfg(feature = "captions")]
        JobType::Vlm => crate::commands::models::caption_model_dir(app)
            .map(|dir| {
                [
                    "embed_images_fp16.onnx",
                    "embed_tokens_fp16.onnx",
                    "decoder_q4.onnx",
                ]
                .iter()
                .all(|name| dir.join(name).exists())
            })
            .unwrap_or(false),
        #[cfg(not(feature = "captions"))]
        JobType::Vlm => false,
        JobType::Color | JobType::VlmTagging | JobType::Transcription => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::*;

    async fn image_memory(pool: &SqlitePool, id: &str, mime_type: &str) {
        insert_memory(pool, id, None, None).await;
        sqlx::query(
            "INSERT INTO attachments (id, content_hash, mime_type, byte_size, storage_relpath) VALUES ($1, $1, $2, 1, 'x')",
        )
        .bind(id)
        .bind(mime_type)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query("INSERT INTO memory_attachments (memory_id, attachment_id) VALUES ($1, $1)")
            .bind(id)
            .execute(pool)
            .await
            .unwrap();
    }

    async fn job_types(pool: &SqlitePool, memory_id: &str) -> Vec<String> {
        sqlx::query_scalar(
            "SELECT job_type FROM enrichment_jobs WHERE memory_id = $1 ORDER BY priority",
        )
        .bind(memory_id)
        .fetch_all(pool)
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn queues_local_jobs_once_for_saved_images_only() {
        let dir = tempfile::tempdir().unwrap();
        let pool = migrated_pool(&dir.path().join("memories.db")).await;
        image_memory(&pool, "photo", "image/jpeg").await;
        image_memory(&pool, "logo", "image/svg+xml").await;
        image_memory(&pool, "trashed", "image/png").await;
        soft_delete(&pool, "trashed").await;
        insert_memory(&pool, "note", None, Some("text")).await;

        assert_eq!(enqueue_missing(&pool).await.unwrap(), 3);
        assert_eq!(
            job_types(&pool, "photo").await,
            ["color", "embedding", "ocr"]
        );
        assert!(job_types(&pool, "logo").await.is_empty());
        assert!(job_types(&pool, "trashed").await.is_empty());
        assert!(job_types(&pool, "note").await.is_empty());

        assert_eq!(enqueue_missing(&pool).await.unwrap(), 0);
    }

    #[tokio::test]
    async fn respects_the_import_setting() {
        let dir = tempfile::tempdir().unwrap();
        let pool = migrated_pool(&dir.path().join("memories.db")).await;
        image_memory(&pool, "photo", "image/png").await;
        sqlx::query("INSERT INTO app_meta (key, value) VALUES ('enrichment_settings', $1)")
            .bind(
                serde_json::json!({
                    "auto_enrich_on_import": false,
                    "enabled_producers": [],
                    "max_concurrent_jobs": 1,
                    "vlm_config": null
                })
                .to_string(),
            )
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(enqueue_missing(&pool).await.unwrap(), 0);
    }

    #[tokio::test]
    async fn interrupted_jobs_are_requeued() {
        let dir = tempfile::tempdir().unwrap();
        let pool = migrated_pool(&dir.path().join("memories.db")).await;
        image_memory(&pool, "photo", "image/png").await;
        queue::create_jobs(&pool, "photo", &[JobType::Color])
            .await
            .unwrap();
        sqlx::query("UPDATE enrichment_jobs SET status = 'running'")
            .execute(&pool)
            .await
            .unwrap();

        requeue_interrupted(&pool).await.unwrap();

        assert_eq!(queue::get_pending(&pool, 10).await.unwrap().len(), 1);
    }

    async fn stored_embedding(pool: &SqlitePool, memory_id: &str, version: Option<&str>) {
        insert_embedding(pool, memory_id, EMBEDDING_MODEL_KEY, &[1.0, 0.0]).await;
        sqlx::query("UPDATE memory_signals SET version = $1 WHERE memory_id = $2")
            .bind(version)
            .bind(memory_id)
            .execute(pool)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn embeddings_from_an_older_model_version_are_requeued_once() {
        let dir = tempfile::tempdir().unwrap();
        let pool = migrated_pool(&dir.path().join("memories.db")).await;
        for id in ["old", "unversioned", "current", "trashed"] {
            image_memory(&pool, id, "image/png").await;
        }
        stored_embedding(&pool, "old", Some("embeddinggemma-2-q4-d512-s280-v0")).await;
        stored_embedding(&pool, "unversioned", None).await;
        stored_embedding(&pool, "current", Some(MODEL_VERSION)).await;
        stored_embedding(&pool, "trashed", Some("older")).await;
        soft_delete(&pool, "trashed").await;

        assert_eq!(enqueue_outdated_embeddings(&pool).await.unwrap(), 2);
        assert_eq!(job_types(&pool, "old").await, ["embedding"]);
        assert_eq!(job_types(&pool, "unversioned").await, ["embedding"]);
        assert!(job_types(&pool, "current").await.is_empty());
        assert!(job_types(&pool, "trashed").await.is_empty());

        assert_eq!(enqueue_outdated_embeddings(&pool).await.unwrap(), 0);
    }

    #[tokio::test]
    #[ignore = "pre-release: requeues a real 503-row backfill (batch of 500 plus 3) through SQLite"]
    async fn outdated_embeddings_are_requeued_beyond_one_batch() {
        let dir = tempfile::tempdir().unwrap();
        let pool = migrated_pool(&dir.path().join("memories.db")).await;
        let count = BACKFILL_BATCH as usize + 3;
        for i in 0..count {
            let id = format!("m{i}");
            image_memory(&pool, &id, "image/png").await;
            stored_embedding(&pool, &id, Some("older")).await;
        }

        assert_eq!(enqueue_outdated_embeddings(&pool).await.unwrap(), count);
    }

    #[tokio::test]
    async fn a_failed_reembedding_is_not_retried_every_sweep() {
        let dir = tempfile::tempdir().unwrap();
        let pool = migrated_pool(&dir.path().join("memories.db")).await;
        image_memory(&pool, "broken", "image/png").await;
        stored_embedding(&pool, "broken", Some("older")).await;
        sqlx::query("UPDATE memory_signals SET created_at = 1")
            .execute(&pool)
            .await
            .unwrap();

        assert_eq!(enqueue_outdated_embeddings(&pool).await.unwrap(), 1);
        sqlx::query("UPDATE enrichment_jobs SET status = 'failed'")
            .execute(&pool)
            .await
            .unwrap();

        assert_eq!(enqueue_outdated_embeddings(&pool).await.unwrap(), 0);
    }

    #[tokio::test]
    async fn embeddings_from_another_model_are_requeued_too() {
        let dir = tempfile::tempdir().unwrap();
        let pool = migrated_pool(&dir.path().join("memories.db")).await;
        image_memory(&pool, "other", "image/png").await;
        insert_embedding(&pool, "other", "local:some-other-model", &[1.0, 0.0]).await;
        sqlx::query("UPDATE memory_signals SET version = $1")
            .bind(MODEL_VERSION)
            .execute(&pool)
            .await
            .unwrap();

        assert_eq!(enqueue_outdated_embeddings(&pool).await.unwrap(), 1);
        assert_eq!(job_types(&pool, "other").await, ["embedding"]);
    }

    async fn note(pool: &SqlitePool, id: &str, body: Option<&str>) {
        insert_memory(pool, id, None, body).await;
    }

    async fn touch(pool: &SqlitePool, id: &str, updated_at: i64) {
        sqlx::query("UPDATE memories SET updated_at = $1 WHERE id = $2")
            .bind(updated_at)
            .bind(id)
            .execute(pool)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn notes_with_text_are_queued_for_embedding_once_and_again_after_an_edit() {
        let dir = tempfile::tempdir().unwrap();
        let pool = migrated_pool(&dir.path().join("memories.db")).await;
        note(&pool, "filled", Some("water the tomatoes")).await;
        note(&pool, "empty", Some("")).await;
        note(&pool, "trashed", Some("old")).await;
        soft_delete(&pool, "trashed").await;
        image_memory(&pool, "photo", "image/png").await;
        touch(&pool, "filled", 1_000).await;

        assert_eq!(enqueue_edited_notes(&pool).await.unwrap(), 1);
        assert_eq!(job_types(&pool, "filled").await, ["embedding"]);
        assert!(job_types(&pool, "empty").await.is_empty());
        assert!(job_types(&pool, "trashed").await.is_empty());
        assert!(job_types(&pool, "photo").await.is_empty());

        sqlx::query("UPDATE enrichment_jobs SET status = 'completed'")
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(enqueue_edited_notes(&pool).await.unwrap(), 0);

        touch(&pool, "filled", i64::MAX / 2).await;
        assert_eq!(enqueue_edited_notes(&pool).await.unwrap(), 1);
    }

    #[tokio::test]
    async fn notes_are_not_queued_when_analysis_on_import_or_embedding_is_off() {
        let dir = tempfile::tempdir().unwrap();
        let pool = migrated_pool(&dir.path().join("memories.db")).await;
        note(&pool, "filled", Some("water the tomatoes")).await;
        sqlx::query("INSERT INTO app_meta (key, value) VALUES ('enrichment_settings', $1)")
            .bind(
                serde_json::json!({
                    "auto_enrich_on_import": true,
                    "enabled_producers": ["color", "ocr"],
                    "max_concurrent_jobs": 1,
                    "vlm_config": null
                })
                .to_string(),
            )
            .execute(&pool)
            .await
            .unwrap();

        assert_eq!(enqueue_edited_notes(&pool).await.unwrap(), 0);
    }
}
