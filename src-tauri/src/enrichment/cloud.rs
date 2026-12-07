//! Cloud AI for every memory kind: which kind a memory is, what it sends, and which new memories to queue.

use super::persist;
use super::worker::WorkCompletion;
use crate::media::vlm_tagging::{self, CloudInput};
use crate::media::{Signal, SignalType, VlmTagData};
use crate::structs::settings::CloudKind;
use crate::structs::{EnrichmentSettings, JobType};
use sqlx::{Row, SqlitePool};
use tauri::{AppHandle, Emitter};

pub const CLOUD_PRODUCER_PREFIX: &str = "openrouter:";
/// A note or link is sent once nobody has changed it for this long.
const SETTLE_MS: i64 = 2 * 60 * 1000;
const SCAN_BATCH: i64 = 200;

/// The memory and its primary attachment `a`, outside Trash and holding no attachment a vault holds.
fn subject_from() -> String {
    format!(
        "FROM memories m
    LEFT JOIN attachments a ON a.id = (
      SELECT ma.attachment_id FROM memory_attachments ma WHERE ma.memory_id = m.id
      ORDER BY ma.position ASC, ma.created_at ASC, ma.attachment_id ASC LIMIT 1)
    WHERE m.deleted_at IS NULL AND NOT {}",
        crate::vault_locks::memory_shows_held_sql("m.id")
    )
}
const KIND_SQL: &str = "CASE
      WHEN m.type = 'image' AND a.mime_type LIKE 'image/%' AND a.mime_type NOT LIKE '%svg%' THEN 'photos'
      WHEN m.type IN ('note', 'link') THEN 'notes_links'
      WHEN m.type = 'document' AND a.mime_type = 'application/pdf' THEN 'pdfs'
      WHEN m.type IN ('voice', 'audio') AND a.mime_type LIKE 'audio/%' THEN 'voice'
      WHEN m.type = 'video' AND a.mime_type LIKE 'video/%' THEN 'video'
    END";

fn kind_from_sql(kind: &str) -> Option<CloudKind> {
    serde_json::from_value(serde_json::Value::String(kind.to_string())).ok()
}

fn kind_to_sql(kind: CloudKind) -> String {
    serde_json::to_value(kind)
        .ok()
        .and_then(|value| value.as_str().map(str::to_string))
        .unwrap_or_default()
}

/// A memory's cloud kind and the primary file that kind would send, read together so they can't disagree.
struct Subject {
    kind: CloudKind,
    storage_relpath: Option<String>,
    mime_type: Option<String>,
}

async fn subject(pool: &SqlitePool, memory_id: &str) -> Result<Option<Subject>, String> {
    let row: Option<(Option<String>, Option<String>, Option<String>)> = sqlx::query_as(&format!(
        "SELECT {KIND_SQL} AS kind, a.storage_relpath, a.mime_type {} AND m.id = $1",
        subject_from()
    ))
    .bind(memory_id)
    .fetch_optional(pool)
    .await
    .map_err(|e| format!("Failed to check the memory before sending it: {e}"))?;
    Ok(row.and_then(|(kind, storage_relpath, mime_type)| {
        Some(Subject {
            kind: kind.as_deref().and_then(kind_from_sql)?,
            storage_relpath,
            mime_type,
        })
    }))
}

/// The cloud kind of an active memory, or `None` when no row covers it.
pub async fn kind_of(pool: &SqlitePool, memory_id: &str) -> Result<Option<CloudKind>, String> {
    Ok(subject(pool, memory_id).await?.map(|subject| subject.kind))
}

/// Queues a cloud job for each memory a switched-on row covers, saved since the row went on.
pub async fn enqueue(pool: &SqlitePool, settings: &EnrichmentSettings) -> Result<usize, String> {
    // While cloud AI is paused nothing is sent, so nothing piles up either.
    if super::cloud_pause::current().is_some() {
        return Ok(0);
    }
    let now = chrono::Utc::now().timestamp_millis();
    let mut created = 0;
    for kind in CloudKind::ALL {
        let Some(since) = settings.cloud_ai.row(kind).since else {
            continue;
        };
        if settings.cloud_ai.model_for(kind).is_none() {
            continue;
        }
        // Notes and links are sent again after an edit (unchanged text is skipped in `run`); a file only
        // once, and not when another device already analysed it (its signal syncs, its job doesn't).
        let ids: Vec<String> = sqlx::query_scalar(&format!(
            "SELECT m.id {}
               AND {KIND_SQL} = $1 AND m.created_at >= $2 AND m.updated_at <= $3
               AND (m.type <> 'note' OR COALESCE(m.title, '') <> '' OR COALESCE(m.body, '') <> '')
               AND ($1 = 'notes_links' OR NOT EXISTS (SELECT 1 FROM memory_signals s
                 WHERE s.memory_id = m.id AND s.signal_type = 'vlm_tagging'
                   AND substr(s.producer, 1, length($6)) = $6))
               AND NOT EXISTS (SELECT 1 FROM link_capture_jobs l
                 WHERE l.memory_id = m.id AND l.fetch_state IN ('pending', 'retry'))
               AND NOT EXISTS (SELECT 1 FROM enrichment_jobs j
                 WHERE j.memory_id = m.id AND j.job_type = $4 AND j.status <> 'cancelled'
                   AND ($1 <> 'notes_links' OR j.status IN ('pending', 'running')
                        OR COALESCE(j.started_at, j.created_at) >= m.updated_at))
             LIMIT $5",
            subject_from()
        ))
        .bind(kind_to_sql(kind))
        .bind(since)
        .bind(now - SETTLE_MS)
        .bind(JobType::VlmTagging.to_string())
        .bind(SCAN_BATCH)
        .bind(CLOUD_PRODUCER_PREFIX)
        .fetch_all(pool)
        .await
        .map_err(|e| format!("Failed to find memories for cloud AI: {e}"))?;
        for id in ids {
            // One memory that can't take a job (it was just locked) must not stop the rest.
            match super::queue::create_jobs(pool, &id, &[JobType::VlmTagging]).await {
                Ok(jobs) => created += jobs.len(),
                Err(error) => log::warn!("No cloud job for memory {id}: {error}"),
            }
        }
    }
    Ok(created)
}

/// What a memory of `kind` sends, or `None` when it has nothing to send.
async fn input_for(
    app: &AppHandle,
    pool: &SqlitePool,
    memory_id: &str,
    subject: Subject,
    cloud: &crate::structs::settings::CloudAiConfig,
) -> Result<Option<CloudInput>, String> {
    crate::vault_locks::ensure_memory_open(pool, memory_id).await?;
    let file = || -> Result<String, String> {
        let relpath = subject.storage_relpath.as_deref().ok_or("No attachment found for memory")?;
        Ok(crate::db::get_attachments_dir(app)?.join(relpath).to_string_lossy().to_string())
    };
    Ok(match subject.kind {
        CloudKind::Photos => Some(CloudInput::Image { path: file()? }),
        CloudKind::NotesLinks => text_input(pool, memory_id).await?,
        CloudKind::Pdfs => Some(CloudInput::Pdf {
            path: file()?,
            ocr: cloud.pdf_ocr,
        }),
        CloudKind::Video => {
            take_frames(memory_id).map(|jpegs| CloudInput::Frames { jpegs })
        }
        CloudKind::Voice => Some(CloudInput::Audio {
            path: file()?,
            mime_type: subject.mime_type.clone().unwrap_or_default(),
        }),
    })
}

async fn text_input(pool: &SqlitePool, memory_id: &str) -> Result<Option<CloudInput>, String> {
    let row = sqlx::query("SELECT type, title, body, source_url, payload_json FROM memories WHERE id = $1")
        .bind(memory_id)
        .fetch_one(pool)
        .await
        .map_err(|e| format!("Failed to read the memory: {e}"))?;
    let title: Option<String> = row.get("title");
    if row.get::<String, _>("type") == "note" {
        // Veiled words never leave the note, as in notifications and sync summaries.
        let body = row.get::<Option<String>, _>("body").map(|body| crate::veil::mask_body(&body));
        let text = crate::media::document_text::document_text(title.as_deref(), body.as_deref());
        let has_words = text.chars().any(|c| c.is_alphanumeric());
        return Ok(has_words.then_some(CloudInput::Note { text }));
    }
    let details: crate::links::model::LinkDetails = row
        .get::<Option<String>, _>("payload_json")
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default();
    let text = [details.description.unwrap_or_default(), details.readable_text]
        .into_iter()
        .filter(|part| !part.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n\n");
    Ok(Some(CloudInput::Link {
        address: row.get::<Option<String>, _>("source_url").unwrap_or_default(),
        title: title
            .filter(|title| !title.trim().is_empty())
            .or(details.title)
            .unwrap_or_default(),
        text,
    }))
}

pub(super) async fn run(
    app: &AppHandle,
    pool: &SqlitePool,
    memory_id: &str,
) -> Result<WorkCompletion, String> {
    let cloud = super::queue::load_settings(pool).await?.cloud_ai;
    let Some(subject) = subject(pool, memory_id).await? else {
        return Ok(WorkCompletion::Complete);
    };
    let kind = subject.kind;
    let Some(model) = cloud.model_for(kind) else {
        return Ok(WorkCompletion::Complete);
    };
    if kind == CloudKind::Video && last_analysed(pool, memory_id).await? {
        remove_frames(memory_id);
        return Ok(WorkCompletion::Complete);
    }
    let Some(input) = input_for(app, pool, memory_id, subject, &cloud).await? else {
        // A video waits for the WebView to capture its frames; `waits_for_frames` keeps it out of the run.
        return Ok(if kind == CloudKind::Video {
            WorkCompletion::Pending
        } else {
            WorkCompletion::Complete
        });
    };
    let result = send(app, pool, memory_id, kind, model, input, &cloud).await;
    if kind == CloudKind::Video && !matches!(result, Ok(WorkCompletion::Pending)) {
        remove_frames(memory_id);
    }
    result
}

async fn send(
    app: &AppHandle,
    pool: &SqlitePool,
    memory_id: &str,
    kind: CloudKind,
    model: &crate::structs::settings::CloudModel,
    input: CloudInput,
    cloud: &crate::structs::settings::CloudAiConfig,
) -> Result<WorkCompletion, String> {
    let settings_seen = super::cloud_pause::settings_generation();
    let fingerprint = input.fingerprint();
    if fingerprint.is_some() && fingerprint == last_fingerprint(pool, memory_id).await? {
        return Ok(WorkCompletion::Complete);
    }
    // A PDF, recording or video is sent once, even if a job was queued before another device's analysis synced.
    if fingerprint.is_none() && kind != CloudKind::Photos && last_analysed(pool, memory_id).await? {
        return Ok(WorkCompletion::Complete);
    }
    let key_app = app.clone();
    let api_key = match tauri::async_runtime::spawn_blocking(move || {
        crate::secrets::openrouter_api_key(&key_app)
    })
    .await
    {
        Ok(Ok(key)) => key.unwrap_or_default(),
        _ => {
            pause(
                app,
                "Cloud AI is paused: this device's secure storage didn't return the OpenRouter key. It tries again in 15 minutes.".into(),
                Some(std::time::Duration::from_secs(15 * 60)),
            );
            return Ok(WorkCompletion::Pending);
        }
    };
    let request = vlm_tagging::CloudRequest {
        api_key: &api_key,
        model,
        allow_data_collection: cloud.allow_data_collection,
    };
    let failure = match vlm_tagging::analyse(request, input).await {
        Ok(analysis) => {
            outage_retries(memory_id, false);
            super::cloud_pause::reset_failures();
            persist_analysis(pool, memory_id, &model.id, analysis, fingerprint).await?;
            return Ok(WorkCompletion::Complete);
        }
        Err(vlm_tagging::CloudFailure::Refused(error)) => return Err(error),
        Err(vlm_tagging::CloudFailure::Fail(error)) => {
            // A failure from before a settings save says nothing about the new settings.
            if super::cloud_pause::settings_generation() == settings_seen
                && super::cloud_pause::count_failure() >= MAX_FAILURES_IN_A_ROW
            {
                super::cloud_pause::reset_failures();
                pause(
                    app,
                    format!("Cloud AI is paused: the last {MAX_FAILURES_IN_A_ROW} requests failed, so nothing more is sent until you check the model in Settings → Analysis. The latest: {}", readable(&error)),
                    None,
                );
            }
            return Err(error);
        }
        Err(vlm_tagging::CloudFailure::Unavailable) if outage_retries(memory_id, true) > MAX_OUTAGE_RETRIES => {
            outage_retries(memory_id, false);
            return Err("OpenRouter was unavailable several times for this memory, so it wasn't sent again.".into());
        }
        Err(vlm_tagging::CloudFailure::Unavailable) => vlm_tagging::unreachable_pause(),
        Err(pause) => pause,
    };
    // Settings were saved while the request was out (a new key, model or data policy): the job follows them
    // instead of pausing everything for a problem that may be fixed already.
    if super::cloud_pause::settings_generation() != settings_seen {
        let now = super::queue::load_settings(pool).await?.cloud_ai;
        return Ok(match now.model_for(kind) {
            None => WorkCompletion::Complete,
            Some(_) => WorkCompletion::Pending,
        });
    }
    if let vlm_tagging::CloudFailure::Pause { message, retry_after } = failure {
        pause(app, message, retry_after);
    }
    Ok(WorkCompletion::Pending)
}

/// Requests that reached OpenRouter and failed, one after another: past this, a bulk run stops spending.
const MAX_FAILURES_IN_A_ROW: u8 = 5;

/// The message inside an OpenRouter error body, for a person to read; the raw text when there is none.
fn readable(error: &str) -> String {
    let message = error
        .find('{')
        .and_then(|start| serde_json::from_str::<serde_json::Value>(&error[start..]).ok())
        .and_then(|body| body["error"]["message"].as_str().map(str::to_string))
        .unwrap_or_else(|| error.to_string());
    message.chars().take(160).collect()
}

/// A 502 or 503 may still have been processed (and billed, as Mistral OCR is), so one memory is retried at most this often.
const MAX_OUTAGE_RETRIES: u8 = 3;

fn outage_retries(memory_id: &str, count_one: bool) -> u8 {
    use std::collections::HashMap;
    use std::sync::Mutex;
    // ponytail: in memory, so a restart allows three more; a column on the job if that ever matters.
    static RETRIES: Mutex<Option<HashMap<String, u8>>> = Mutex::new(None);
    let mut retries = RETRIES.lock().unwrap_or_else(|e| e.into_inner());
    let map = retries.get_or_insert_with(HashMap::new);
    if !count_one {
        map.remove(memory_id);
        return 0;
    }
    let count = map.entry(memory_id.to_string()).or_insert(0);
    *count += 1;
    *count
}

fn pause(app: &AppHandle, message: String, retry_after: Option<std::time::Duration>) {
    super::cloud_pause::pause(message, retry_after);
    let _ = app.emit("enrichment:cloud-paused", ());
}

async fn last_analysed(pool: &SqlitePool, memory_id: &str) -> Result<bool, String> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM memory_signals WHERE memory_id = $1 AND signal_type = 'vlm_tagging'
                          AND substr(producer, 1, length($2)) = $2)",
    )
    .bind(memory_id)
    .bind(CLOUD_PRODUCER_PREFIX)
    .fetch_one(pool)
    .await
    .map_err(|e| format!("Failed to read the last cloud analysis: {e}"))
}

/// What was last sent for a note or link, so an edit that leaves its text alone (pin, date, a ticked box) sends nothing.
async fn last_fingerprint(pool: &SqlitePool, memory_id: &str) -> Result<Option<String>, String> {
    sqlx::query_scalar(
        "SELECT json_extract(data_json, '$.inputHash') FROM memory_signals
          WHERE memory_id = $1 AND signal_type = 'vlm_tagging' AND substr(producer, 1, length($2)) = $2
          ORDER BY created_at DESC, rowid DESC LIMIT 1",
    )
    .bind(memory_id)
    .bind(CLOUD_PRODUCER_PREFIX)
    .fetch_optional(pool)
    .await
    .map(Option::flatten)
    .map_err(|e| format!("Failed to read the last cloud analysis: {e}"))
}

/// Cancels waiting cloud jobs that the current settings no longer allow, so switching a row off stops them.
pub async fn cancel_unwanted(
    pool: &SqlitePool,
    cloud: &crate::structs::settings::CloudAiConfig,
) -> Result<(), String> {
    let pending: Vec<(String, String)> = sqlx::query_as(
        "SELECT id, memory_id FROM enrichment_jobs WHERE job_type = $1 AND status = 'pending'",
    )
    .bind(JobType::VlmTagging.to_string())
    .fetch_all(pool)
    .await
    .map_err(|e| format!("Failed to read waiting cloud jobs: {e}"))?;
    for (job_id, memory_id) in pending {
        let wanted = kind_of(pool, &memory_id)
            .await?
            .is_some_and(|kind| cloud.model_for(kind).is_some());
        if !wanted {
            sqlx::query("UPDATE enrichment_jobs SET status = 'cancelled' WHERE id = $1 AND status = 'pending'")
                .bind(&job_id)
                .execute(pool)
                .await
                .map_err(|e| format!("Failed to cancel a cloud job: {e}"))?;
        }
    }
    Ok(())
}

/// Stores a cloud answer: its tags as auto tags and its description as a searchable caption.
pub(super) async fn persist_analysis(
    pool: &SqlitePool,
    memory_id: &str,
    model_id: &str,
    analysis: vlm_tagging::CloudAnalysis,
    fingerprint: Option<String>,
) -> Result<(), String> {
    let producer = format!("{CLOUD_PRODUCER_PREFIX}{model_id}");
    let records: Vec<persist::AutoTagRecord> = analysis
        .tags
        .iter()
        .map(|tag| persist::AutoTagRecord {
            tag_name: tag.name.clone(),
            confidence: Some(tag.confidence),
            source: format!("vlm_{}", tag.category),
        })
        .collect();
    let avg_confidence =
        analysis.tags.iter().map(|t| t.confidence).sum::<f32>() / analysis.tags.len().max(1) as f32;
    let mut data = serde_json::to_value(VlmTagData {
        tags: analysis.tags,
        model: model_id.to_string(),
    })
    .map_err(|e| format!("Failed to serialize VLM tag data: {}", e))?;
    if let Some(fingerprint) = fingerprint {
        data["inputHash"] = fingerprint.into();
    }
    let tag_signal = Signal::new(
        memory_id.to_string(),
        SignalType::VlmTagging,
        producer.clone(),
        data,
    )
    .with_version("openrouter-v2".to_string())
    .with_confidence(avg_confidence);

    let failed = |error: sqlx::Error| format!("Failed to save the cloud analysis: {error}");
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await.map_err(failed)?;
    // A memory sealed into a protected Space, held for sealing or trashed while the request ran gets nothing.
    let plain: bool = sqlx::query_scalar(&format!(
        "SELECT EXISTS (SELECT 1 FROM memories m WHERE m.id = $1 AND m.deleted_at IS NULL AND NOT {})",
        crate::vault_locks::memory_shows_held_sql("m.id")
    ))
    .bind(memory_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(failed)?;
    if !plain {
        return Ok(());
    }
    persist::store_signal_on(&mut tx, &tag_signal).await?;
    sqlx::query("DELETE FROM memory_tags WHERE memory_id = $1 AND added_by = 'auto' AND source LIKE 'vlm_%'")
        .bind(memory_id)
        .execute(&mut *tx)
        .await
        .map_err(failed)?;
    persist::store_auto_tags_on(&mut tx, memory_id, &records).await?;
    sqlx::query(
        "DELETE FROM memory_signals WHERE memory_id = $1 AND signal_type = $2 AND substr(producer, 1, length($3)) = $3",
    )
    .bind(memory_id)
    .bind(SignalType::Caption.to_string())
    .bind(CLOUD_PRODUCER_PREFIX)
    .execute(&mut *tx)
    .await
    .map_err(failed)?;
    if !analysis.description.is_empty() {
        let caption = Signal::new(
            memory_id.to_string(),
            SignalType::Caption,
            producer,
            serde_json::json!({ "text": analysis.description, "model": model_id }),
        )
        .with_version("openrouter-v2".to_string());
        persist::store_signal_on(&mut tx, &caption).await?;
    }
    tx.commit().await.map_err(failed)
}

/// One switched-on kind in the library offer.
#[derive(Debug, PartialEq, serde::Serialize)]
pub struct LibraryKind {
    kind: CloudKind,
    /// Memories saved before the row went on that were never analysed or queued.
    existing: i64,
    /// Library jobs still waiting or running after the person accepted.
    analysing: i64,
}

/// Library jobs carry this priority: after new memories, and the only jobs Stop and a change of terms cancel.
const LIBRARY_PRIORITY: i64 = 8;

/// Memories of kind `$1` saved before `$2` that the offer covers: no cloud result here or from another
/// device, and no cloud job waiting. One that failed or was skipped before is offered again.
fn offered_sql() -> String {
    format!(
        "{} AND {KIND_SQL} = $1 AND m.created_at < $2
           AND (m.type <> 'note' OR COALESCE(m.title, '') <> '' OR COALESCE(m.body, '') <> '')
           AND NOT EXISTS (SELECT 1 FROM enrichment_jobs j WHERE j.memory_id = m.id
                             AND j.job_type = 'vlm_tagging' AND j.status IN ('pending', 'running'))
           AND NOT EXISTS (SELECT 1 FROM memory_signals s WHERE s.memory_id = m.id
                             AND s.signal_type = 'vlm_tagging' AND substr(s.producer, 1, length($3)) = $3)",
        subject_from()
    )
}

/// Counts what the offer would send per switched-on kind, and what an accepted offer still has to do.
pub async fn library_offer(pool: &SqlitePool) -> Result<Vec<LibraryKind>, String> {
    let cloud = super::queue::load_settings(pool).await?.cloud_ai;
    let mut kinds = Vec::new();
    for kind in CloudKind::ALL {
        let Some(since) = cloud.row(kind).since else {
            continue;
        };
        if cloud.model_for(kind).is_none() {
            continue;
        }
        let existing: i64 = sqlx::query_scalar(&format!("SELECT count(*) {}", offered_sql()))
            .bind(kind_to_sql(kind))
            .bind(since)
            .bind(CLOUD_PRODUCER_PREFIX)
            .fetch_one(pool)
            .await
            .map_err(|e| format!("Failed to count the library: {e}"))?;
        let analysing: i64 = sqlx::query_scalar(&format!(
            "SELECT count(*) {} AND {KIND_SQL} = $1 AND EXISTS (SELECT 1 FROM enrichment_jobs j
               WHERE j.memory_id = m.id AND j.job_type = 'vlm_tagging' AND j.priority = $2
                 AND j.status IN ('pending', 'running'))",
            subject_from()
        ))
        .bind(kind_to_sql(kind))
        .bind(LIBRARY_PRIORITY)
        .fetch_one(pool)
        .await
        .map_err(|e| format!("Failed to count the library: {e}"))?;
        kinds.push(LibraryKind { kind, existing, analysing });
    }
    Ok(kinds)
}

/// The person accepted the offer: one job for exactly the memories it counted, under today's settings.
/// Nothing saved, synced or restored later joins without a new offer.
pub async fn include_library(pool: &SqlitePool, kinds: &[CloudKind]) -> Result<u64, String> {
    let cloud = super::queue::load_settings(pool).await?.cloud_ai;
    let mut queued = 0;
    for kind in kinds {
        let (Some(since), Some(_)) = (cloud.row(*kind).since, cloud.model_for(*kind)) else {
            continue;
        };
        queued += sqlx::query(&format!(
            "INSERT INTO enrichment_jobs (memory_id, job_type, status, priority)
             SELECT m.id, 'vlm_tagging', 'pending', $4 {}",
            offered_sql()
        ))
        .bind(kind_to_sql(*kind))
        .bind(since)
        .bind(CLOUD_PRODUCER_PREFIX)
        .bind(LIBRARY_PRIORITY)
        .execute(pool)
        .await
        .map_err(|e| format!("Failed to queue the library: {e}"))?
        .rows_affected();
    }
    Ok(queued)
}

/// Ends an accepted offer for `kinds`, a request in flight included: its result is kept if it arrives, but it is never retried.
pub async fn stop_library(pool: &SqlitePool, kinds: &[CloudKind]) -> Result<(), String> {
    for kind in kinds {
        sqlx::query(&format!(
            "UPDATE enrichment_jobs SET status = 'cancelled'
              WHERE job_type = 'vlm_tagging' AND priority = $1 AND status IN ('pending', 'running')
                AND memory_id IN (SELECT m.id {} AND {KIND_SQL} = $2)",
            subject_from()
        ))
        .bind(LIBRARY_PRIORITY)
        .bind(kind_to_sql(*kind))
        .execute(pool)
        .await
        .map_err(|e| format!("Failed to stop the library analysis: {e}"))?;
    }
    sweep_frames(pool).await
}

/// What the person agreed to for one kind when accepting: its model, Mistral OCR for PDFs, and the data policy.
fn library_terms(cloud: &crate::structs::settings::CloudAiConfig, kind: CloudKind) -> String {
    let model = cloud.model_for(kind).map(|model| model.id.clone());
    let ocr = kind == CloudKind::Pdfs && cloud.pdf_ocr;
    serde_json::json!([model, ocr, cloud.allow_data_collection]).to_string()
}

/// Kinds whose accepted offer no longer holds because its terms changed.
pub fn changed_terms(
    before: &crate::structs::settings::CloudAiConfig,
    after: &crate::structs::settings::CloudAiConfig,
) -> Vec<CloudKind> {
    CloudKind::ALL
        .into_iter()
        .filter(|kind| library_terms(before, *kind) != library_terms(after, *kind))
        .collect()
}

const MAX_FRAMES: usize = 8;
const MAX_FRAME_BYTES: usize = 2 * 1024 * 1024;
/// Videos whose frames wait at once; more wait for the WebView's next pass.
const MAX_WAITING_VIDEOS: usize = 20;

type FrameStore = std::collections::HashMap<String, Vec<Vec<u8>>>;

/// Captured stills, kept only in memory until their job sends them: never a file, never synced.
fn frames() -> std::sync::MutexGuard<'static, FrameStore> {
    static FRAMES: std::sync::LazyLock<std::sync::Mutex<FrameStore>> =
        std::sync::LazyLock::new(Default::default);
    FRAMES.lock().unwrap_or_else(|e| e.into_inner())
}

fn take_frames(memory_id: &str) -> Option<Vec<Vec<u8>>> {
    frames().get(memory_id).cloned()
}

fn remove_frames(memory_id: &str) {
    frames().remove(memory_id);
}

/// A video cloud job can't run until the WebView has captured its frames, unless another device
/// analysed it already: then it runs at once and ends without sending.
pub async fn waits_for_frames(pool: &SqlitePool, memory_id: &str) -> Result<bool, String> {
    Ok(kind_of(pool, memory_id).await? == Some(CloudKind::Video)
        && !frames().contains_key(memory_id)
        && !last_analysed(pool, memory_id).await?)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AwaitingVideo {
    memory_id: String,
    attachment_id: String,
}

/// Videos whose cloud job waits for frames, oldest first, for the WebView to capture.
pub async fn videos_awaiting_frames(pool: &SqlitePool) -> Result<Vec<AwaitingVideo>, String> {
    let rows: Vec<(String, String)> = sqlx::query_as(&format!(
        "SELECT m.id, a.id {} AND {KIND_SQL} = 'video'
           AND EXISTS (SELECT 1 FROM enrichment_jobs j WHERE j.memory_id = m.id
                         AND j.job_type = 'vlm_tagging' AND j.status = 'pending')
           AND NOT EXISTS (SELECT 1 FROM memory_signals s WHERE s.memory_id = m.id
                         AND s.signal_type = 'vlm_tagging' AND substr(s.producer, 1, length($1)) = $1)
         ORDER BY m.created_at ASC",
        subject_from()
    ))
    .bind(CLOUD_PRODUCER_PREFIX)
    .fetch_all(pool)
    .await
    .map_err(|e| format!("Failed to find videos for cloud AI: {e}"))?;
    let store = frames();
    let room = MAX_WAITING_VIDEOS.saturating_sub(store.len());
    Ok(rows
        .into_iter()
        .filter(|(memory_id, _)| !store.contains_key(memory_id))
        .take(room)
        .map(|(memory_id, attachment_id)| AwaitingVideo { memory_id, attachment_id })
        .collect())
}

async fn video_waiting(pool: &SqlitePool, memory_id: &str) -> Result<bool, String> {
    let cloud = super::queue::load_settings(pool).await?.cloud_ai;
    let pending: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM enrichment_jobs WHERE memory_id = $1 AND job_type = 'vlm_tagging' AND status = 'pending')",
    )
    .bind(memory_id)
    .fetch_one(pool)
    .await
    .map_err(|e| e.to_string())?;
    Ok(pending
        && kind_of(pool, memory_id).await? == Some(CloudKind::Video)
        && cloud.model_for(CloudKind::Video).is_some())
}

/// Keeps the WebView's stills for a video whose cloud job is waiting; nothing is kept for any other memory.
pub async fn save_video_frames(pool: &SqlitePool, memory_id: &str, captured: &[String]) -> Result<(), String> {
    if !video_waiting(pool, memory_id).await? {
        return Err("This video isn't waiting for cloud AI.".into());
    }
    let images = decode_frames(captured)?;
    let mut store = frames();
    if store.len() >= MAX_WAITING_VIDEOS && !store.contains_key(memory_id) {
        return Err("Too many videos are waiting to be sent; this one is captured later.".into());
    }
    store.insert(memory_id.to_string(), images);
    Ok(())
}

/// The WebView couldn't read the video: its job fails with a plain reason instead of being retried every pass.
pub async fn fail_video_frames(pool: &SqlitePool, memory_id: &str) -> Result<(), String> {
    if !video_waiting(pool, memory_id).await? {
        return Ok(());
    }
    sqlx::query(
        "UPDATE enrichment_jobs SET status = 'failed', completed_at = $2,
                error = 'This device could not read the video to take still frames from it.'
          WHERE memory_id = $1 AND job_type = 'vlm_tagging' AND status = 'pending'",
    )
    .bind(memory_id)
    .bind(chrono::Utc::now().timestamp_millis())
    .execute(pool)
    .await
    .map(|_| ())
    .map_err(|e| format!("Failed to record the video failure: {e}"))
}

fn decode_frames(frames: &[String]) -> Result<Vec<Vec<u8>>, String> {
    use base64::Engine;
    if frames.is_empty() || frames.len() > MAX_FRAMES {
        return Err(format!("Expected 1 to {MAX_FRAMES} frames."));
    }
    frames
        .iter()
        .map(|frame| {
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(frame)
                .map_err(|_| "A frame isn't valid base64.".to_string())?;
            if bytes.len() > MAX_FRAME_BYTES || !bytes.starts_with(&[0xFF, 0xD8]) {
                return Err("A frame isn't a JPEG under 2 MB.".to_string());
            }
            Ok(bytes)
        })
        .collect()
}

/// Forgets frames whose video no longer has a waiting or running job, or left the plain library (Trash, a protected space).
pub async fn sweep_frames(pool: &SqlitePool) -> Result<(), String> {
    let ids: Vec<String> = frames().keys().cloned().collect();
    for memory_id in ids {
        let keep: bool = sqlx::query_scalar(&format!(
            "SELECT EXISTS (SELECT 1 {} AND m.id = $1 AND EXISTS (SELECT 1 FROM enrichment_jobs j
               WHERE j.memory_id = m.id AND j.job_type = 'vlm_tagging' AND j.status IN ('pending', 'running')))",
            subject_from()
        ))
        .bind(&memory_id)
        .fetch_one(pool)
        .await
        .map_err(|e| e.to_string())?;
        if !keep {
            remove_frames(&memory_id);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
