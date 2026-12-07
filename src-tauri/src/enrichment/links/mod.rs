mod input;
mod persist;
#[cfg(test)]
mod tests;

use sqlx::SqlitePool;
use tauri::{AppHandle, Emitter, Manager};

use super::worker::WorkCompletion;
use crate::enrichment::{producer_enabled, queue};
use crate::media::document_tokens::{DocumentInput, TextPriority};
use crate::media::embeddings::{embedding_signal, mean_embeddings, EmbeddingGemmaEncoder};
use crate::media::{ocr, tags, Signal, SignalType};
use crate::structs::{EnrichmentJob, JobType};
use crate::vectors::{Modality, VectorIndex};
use input::{role_name, Snapshot};

pub async fn images_ready(
    app: &AppHandle,
    pool: &SqlitePool,
    job: &EnrichmentJob,
) -> Result<bool, String> {
    if !matches!(job.job_type, JobType::Ocr | JobType::Embedding) {
        return Ok(true);
    }
    let snapshot = match input::load(pool, &job.memory_id).await {
        Ok(Some(snapshot)) => snapshot,
        _ => return Ok(true),
    };
    let images = snapshot
        .images(
            pool,
            &crate::db::get_attachments_dir(app)?,
            job.job_type == JobType::Embedding,
        )
        .await?;
    let vision = job.job_type == JobType::Ocr
        || EmbeddingGemmaEncoder::new(crate::commands::models::embedding_model_dir(app)?)
            .image_files_present();
    let ready = images
        .as_ref()
        .is_some_and(|images| images.is_empty() || vision);
    if ready || job.job_type == JobType::Ocr {
        return Ok(ready);
    }
    if text_sources(&snapshot).is_empty() {
        return Ok(false);
    }
    let fingerprint: Option<String> = sqlx::query_scalar("SELECT json_extract(data_json, '$.linkTextFingerprint') FROM memory_signals WHERE memory_id = $1 AND signal_type = 'embedding' AND producer = $2")
        .bind(&snapshot.memory_id).bind(format!("{}:link:text", crate::media::embeddings::EMBEDDING_MODEL_KEY)).fetch_optional(pool).await.map_err(|error| error.to_string())?.flatten();
    Ok(fingerprint.as_deref() != Some(snapshot.text_fingerprint().as_str()))
}

pub async fn run(
    app: &AppHandle,
    pool: &SqlitePool,
    job: &EnrichmentJob,
) -> Result<Option<WorkCompletion>, String> {
    if !matches!(job.job_type, JobType::Ocr | JobType::Embedding) {
        return Ok(None);
    }
    let kind: Option<String> = sqlx::query_scalar("SELECT type FROM memories WHERE id = $1")
        .bind(&job.memory_id)
        .fetch_optional(pool)
        .await
        .map_err(|error| error.to_string())?;
    if kind.as_deref() != Some("link") {
        return Ok(None);
    }
    let Some(snapshot) = input::load(pool, &job.memory_id).await? else {
        return Ok(Some(WorkCompletion::Complete));
    };
    match job.job_type {
        JobType::Ocr => {
            read_screenshots(app, pool, &snapshot).await?;
            Ok(Some(WorkCompletion::Complete))
        }
        JobType::Embedding => embed(app, pool, &snapshot).await.map(|ready| {
            Some(if ready {
                WorkCompletion::Complete
            } else {
                WorkCompletion::Pending
            })
        }),
        _ => unreachable!(),
    }
}

async fn read_screenshots(
    app: &AppHandle,
    pool: &SqlitePool,
    snapshot: &Snapshot,
) -> Result<(), String> {
    let directory = crate::db::get_attachments_dir(app)?;
    let images = snapshot
        .images(pool, &directory, false)
        .await?
        .ok_or("Link images are not available yet")?;
    let files = ocr::ModelFiles::in_directory(&crate::commands::models::ocr_model_dir(app)?);
    let mut signals = Vec::with_capacity(images.len());
    for image in images {
        let role = image.role.ok_or("Screenshot role is missing")?;
        let reading = ocr::read_text(files.clone(), &image.path.to_string_lossy()).await?;
        let mut signal = ocr::ocr_signal(&snapshot.memory_id, &reading)?
            .with_producer(format!("local:link:ocr:{}", role_name(role)));
        signal.data["linkRole"] = role_name(role).into();
        signal.data["contentHash"] = image.content_hash.into();
        signal.data["backend"] = ocr::OCR_PRODUCER.into();
        signals.push(signal);
    }
    if persist::replace(pool, snapshot, SignalType::OCR, &signals, None).await? {
        let _ = app.emit(
            "links:changed",
            serde_json::json!({"memoryId":snapshot.memory_id}),
        );
        let settings = queue::load_settings(pool).await?;
        if producer_enabled(&settings, JobType::Embedding) {
            queue::create_jobs(pool, &snapshot.memory_id, &[JobType::Embedding]).await?;
        }
    }
    Ok(())
}

fn text_sources(snapshot: &Snapshot) -> Vec<DocumentInput> {
    let mut sources = snapshot.page_sources();
    for (_, value) in &snapshot.text_signals {
        let Ok(data) = serde_json::from_str::<serde_json::Value>(value) else {
            continue;
        };
        if let Some(role) = data.get("linkRole").and_then(serde_json::Value::as_str) {
            let hash = data.get("contentHash").and_then(serde_json::Value::as_str);
            if !snapshot.details.screenshots.iter().any(|reference| {
                role_name(reference.role) == role && hash == Some(reference.content_hash.as_str())
            }) {
                continue;
            }
        }
        if let Some(text) = data
            .get("text")
            .and_then(serde_json::Value::as_str)
            .filter(|text| !text.trim().is_empty())
        {
            sources.push(DocumentInput::whole(
                text.to_string(),
                TextPriority::Recognition,
            ));
        }
    }
    sources
}

async fn embed(app: &AppHandle, pool: &SqlitePool, snapshot: &Snapshot) -> Result<bool, String> {
    let encoder = EmbeddingGemmaEncoder::new(crate::commands::models::embedding_model_dir(app)?);
    let mut signals = Vec::new();
    let mut vectors = Vec::new();
    let text_vectors = encoder.encode_documents(text_sources(snapshot)).await?;
    if !text_vectors.is_empty() {
        let vector = mean_embeddings(&text_vectors)?;
        let mut signal = link_embedding(&snapshot.memory_id, vector.clone(), Modality::Text)?;
        signal.data["linkTextFingerprint"] = snapshot.text_fingerprint().into();
        signals.push(signal);
        vectors.push((Modality::Text, vector));
    }
    let images = snapshot
        .images(pool, &crate::db::get_attachments_dir(app)?, true)
        .await?;
    let complete = images
        .as_ref()
        .is_some_and(|images| images.is_empty() || encoder.image_files_present());
    let mut image_vectors = Vec::new();
    for image in images
        .filter(|_| encoder.image_files_present())
        .unwrap_or_default()
    {
        image_vectors.push(encoder.encode_image(&image.path.to_string_lossy()).await?);
    }
    if !image_vectors.is_empty() {
        let vector = mean_embeddings(&image_vectors)?;
        signals.push(link_embedding(
            &snapshot.memory_id,
            vector.clone(),
            Modality::Image,
        )?);
        vectors.push((Modality::Image, vector));
    }
    let settings = queue::load_settings(pool).await?;
    let auto_tags = if (settings.enabled_producers.is_empty()
        || settings
            .enabled_producers
            .iter()
            .any(|producer| producer == "tag_synthesis"))
        && !vectors.is_empty()
    {
        let combined = mean_embeddings(
            &vectors
                .iter()
                .map(|(_, vector)| vector.clone())
                .collect::<Vec<_>>(),
        )?;
        let scored = tags::top_tags(&combined, tags::vocabulary_vectors(&encoder).await?);
        let records = scored
            .iter()
            .map(|tag| crate::enrichment::persist::AutoTagRecord {
                tag_name: tag.name.clone(),
                confidence: Some(tag.confidence),
                source: tags::TAG_SOURCE.to_string(),
            })
            .collect::<Vec<_>>();
        signals.push(tags::tag_signal(&snapshot.memory_id, scored)?);
        Some(records)
    } else {
        Some(Vec::new())
    };
    let index = app.state::<VectorIndex>();
    index.ensure_rebuilt(pool).await?;
    if persist::replace(
        pool,
        snapshot,
        SignalType::Embedding,
        &signals,
        auto_tags.as_deref(),
    )
    .await?
    {
        let _ = app.emit(
            "links:changed",
            serde_json::json!({"memoryId":snapshot.memory_id}),
        );
        index.remove_memory(&snapshot.memory_id)?;
        for (modality, vector) in vectors {
            index.upsert(
                crate::media::embeddings::EMBEDDING_MODEL_KEY,
                modality,
                &snapshot.memory_id,
                &vector,
            )?;
        }
    }
    Ok(complete)
}

fn link_embedding(memory_id: &str, vector: Vec<f32>, modality: Modality) -> Result<Signal, String> {
    let signal = embedding_signal(memory_id, vector, modality.label())?;
    let producer = format!("{}:link:{}", signal.producer, modality.label());
    Ok(signal.with_producer(producer))
}
