use tauri::AppHandle;

use super::images::{self, PreparedCapture};
use crate::aggregate::{MemoryAggregateV1, SignalRecord, TagOrigin, TagRecord};
use crate::enrichment::producer_enabled;
use crate::links::capture::CaptureCancellation;
use crate::media::document_tokens::{DocumentInput, TextPriority};
use crate::media::embeddings::{mean_embeddings, EmbeddingGemmaEncoder};
use crate::media::{tags, Signal};
use crate::structs::{EnrichmentSettings, JobType};

pub(super) async fn run(
    app: &AppHandle,
    memory_id: &str,
    text: Vec<DocumentInput>,
    prepared: &PreparedCapture,
    cancellation: &CaptureCancellation,
) -> Result<(Vec<SignalRecord>, Vec<TagRecord>), String> {
    if !crate::enrichment::analysis_enabled() {
        return Ok((Vec::new(), Vec::new()));
    }
    let settings = crate::enrichment::load_settings(&crate::db::get_pool(app)?).await?;
    if !settings.auto_enrich_on_import {
        return Ok((Vec::new(), Vec::new()));
    }
    let encoder = EmbeddingGemmaEncoder::new(crate::commands::models::embedding_model_dir(app)?);
    produce(memory_id, text, prepared, cancellation, &settings, &encoder).await
}

async fn produce(
    memory_id: &str,
    text: Vec<DocumentInput>,
    prepared: &PreparedCapture,
    cancellation: &CaptureCancellation,
    settings: &EnrichmentSettings,
    encoder: &EmbeddingGemmaEncoder,
) -> Result<(Vec<SignalRecord>, Vec<TagRecord>), String> {
    let mut signals = Vec::new();
    let vectors = if producer_enabled(settings, JobType::Embedding) && encoder.text_files_present()
    {
        embed(encoder, prepared, text, cancellation).await?
    } else {
        Vec::new()
    };
    cancellation.check()?;
    let automatic_tags = if !vectors.is_empty()
        && (settings.enabled_producers.is_empty()
            || settings
                .enabled_producers
                .iter()
                .any(|producer| producer == "tag_synthesis"))
    {
        let vocabulary = unless_cancelled(cancellation, tags::vocabulary_vectors(encoder))
            .await
            .map_err(|_| "Protected link tag analysis failed")?;
        let scored = tags::top_tags(&mean_embeddings(&vectors)?, vocabulary);
        cancellation.check()?;
        signals.push(tags::tag_signal(memory_id, scored.clone())?);
        scored
            .into_iter()
            .map(|tag| TagRecord {
                tag_key: crate::tags::tag_key(&tag.name),
                tag_name: Some(tag.name),
                added_by: TagOrigin::Auto,
                explicit: false,
                confidence: Some(f64::from(tag.confidence)),
                source: Some(tags::TAG_SOURCE.into()),
            })
            .collect()
    } else {
        Vec::new()
    };
    signals
        .into_iter()
        .map(portable)
        .collect::<Result<Vec<_>, _>>()
        .map(|signals| (signals, automatic_tags))
}

async fn embed(
    encoder: &EmbeddingGemmaEncoder,
    prepared: &PreparedCapture,
    text: Vec<DocumentInput>,
    cancellation: &CaptureCancellation,
) -> Result<Vec<Vec<f32>>, String> {
    let mut vectors = Vec::new();
    cancellation.check()?;
    let stop = cancellation.clone();
    let text_vectors = unless_cancelled(
        cancellation,
        encoder.encode_documents_until(text, move || stop.is_cancelled()),
    )
    .await
    .map_err(|_| "Protected page text analysis failed")?;
    cancellation.check()?;
    if !text_vectors.is_empty() {
        vectors.push(mean_embeddings(&text_vectors)?);
    }
    let mut image_vectors = Vec::new();
    for image in prepared
        .images
        .iter()
        .filter(|_| encoder.image_files_present())
    {
        cancellation.check()?;
        let pixels = unless_cancelled(cancellation, images::decode(image)).await?;
        image_vectors.push(
            unless_cancelled(cancellation, encoder.encode_pixels(pixels))
                .await
                .map_err(|_| "Protected page image analysis failed")?,
        );
    }
    if !image_vectors.is_empty() {
        vectors.push(mean_embeddings(&image_vectors)?);
    }
    Ok(vectors)
}

/// Returns as soon as a relock cancels; blocking model work stops at its next batch boundary.
async fn unless_cancelled<T>(
    cancellation: &CaptureCancellation,
    work: impl std::future::Future<Output = Result<T, String>>,
) -> Result<T, String> {
    tokio::select! {
        biased;
        _ = cancellation.cancelled() => Err("Protected analysis cancelled".into()),
        result = work => result,
    }
}

pub(super) fn text_sources(
    aggregate: &MemoryAggregateV1,
    prepared: &PreparedCapture,
) -> Vec<DocumentInput> {
    let heading = [
        prepared.details.title.as_deref().unwrap_or(""),
        prepared.details.description.as_deref().unwrap_or(""),
        "",
    ]
    .join("\n");
    let mut documents = vec![
        DocumentInput::whole(
            crate::media::document_text(
                aggregate.memory.title.as_deref(),
                aggregate.memory.body.as_deref(),
            ),
            TextPriority::User,
        ),
        DocumentInput::whole(
            aggregate.memory.description.clone().unwrap_or_default(),
            TextPriority::User,
        ),
        DocumentInput {
            text: format!("{heading}{}", prepared.details.readable_text),
            leading_bytes: heading.len(),
            priority: TextPriority::PageHeading,
        },
    ];
    let prior = aggregate
        .memory
        .payload_json
        .as_deref()
        .and_then(|payload| serde_json::from_str::<crate::links::model::LinkDetails>(payload).ok())
        .unwrap_or_default();
    for signal in &aggregate.signals {
        if signal.signal_type != "ocr" || !signal.producer.starts_with("local:link:ocr:") {
            continue;
        }
        let Some(data) = serde_json::from_str::<serde_json::Value>(&signal.data_json).ok() else {
            continue;
        };
        if !data
            .get("contentHash")
            .and_then(serde_json::Value::as_str)
            .is_some_and(|hash| {
                prior
                    .screenshots
                    .iter()
                    .any(|image| image.content_hash == hash)
            })
        {
            continue;
        }
        if let Some(text) = data.get("text").and_then(serde_json::Value::as_str) {
            documents.push(DocumentInput::whole(
                text.to_string(),
                TextPriority::Recognition,
            ));
        }
    }
    documents
        .into_iter()
        .filter(|input| !input.text.trim().is_empty())
        .collect()
}

fn portable(signal: Signal) -> Result<SignalRecord, String> {
    if signal.signal_type == crate::media::SignalType::Embedding {
        return Err("Device-local vectors cannot enter a sealed canonical package".into());
    }
    Ok(SignalRecord {
        id: signal.id,
        signal_type: signal.signal_type.to_string(),
        producer: signal.producer,
        confidence: signal.confidence.map(f64::from),
        data_json: serde_json::to_string(&signal.data)
            .map_err(|_| "Could not seal protected analysis")?,
        version: signal.version,
        created_at: signal.created_at,
        colors: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transient_vectors_never_enter_portable_signals() {
        let vector = crate::media::embeddings::embedding_signal(
            "protected-memory",
            vec![0.5; crate::media::embeddings::EMBEDDING_DIM],
            "text",
        )
        .unwrap();
        assert!(portable(vector).is_err());
        let tags = tags::tag_signal("protected-memory", Vec::new()).unwrap();
        assert_eq!(portable(tags).unwrap().signal_type, "tag_synthesis");
    }

    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
    #[tokio::test]
    async fn missing_optional_models_leave_pixels_and_details_available_without_analysis_files() {
        let directory = tempfile::tempdir().unwrap();
        let prepared = PreparedCapture {
            details: crate::links::model::LinkDetails {
                readable_text: "Private page text".into(),
                ..Default::default()
            },
            files: Vec::new(),
            images: vec![images::ImageInput {
                bytes: std::sync::Arc::new(zeroize::Zeroizing::new(vec![0])),
                mime_type: "image/webp".into(),
            }],
        };
        let aggregate = crate::commands::spaces::vault_commands::blank_for_tests("link");
        let (signals, tags) = produce(
            &aggregate.memory.id,
            text_sources(&aggregate, &prepared),
            &prepared,
            &CaptureCancellation::default(),
            &EnrichmentSettings::default(),
            &EmbeddingGemmaEncoder::new(directory.path().join("embedding")),
        )
        .await
        .unwrap();
        assert!(signals.is_empty());
        assert!(tags.is_empty());
        assert_eq!(prepared.details.readable_text, "Private page text");
        assert_eq!(&***prepared.images[0].bytes, &[0]);
        assert!(std::fs::read_dir(directory.path())
            .unwrap()
            .next()
            .is_none());
    }
    #[tokio::test]
    async fn relock_returns_from_a_model_or_vocabulary_wait_without_waiting_for_it() {
        let cancellation = CaptureCancellation::default();
        let relock = cancellation.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            relock.cancel();
        });
        let started = std::time::Instant::now();
        let result = unless_cancelled(
            &cancellation,
            std::future::pending::<Result<Vec<f32>, String>>(),
        )
        .await;
        assert!(result.is_err());
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
    }

    #[test]
    fn ram_page_text_uses_the_shared_token_and_call_budget() {
        use crate::media::document_tokens::{
            plan_documents, MAX_MEMORY_CONTENT_TOKENS, MAX_MEMORY_TEXT_BATCHES,
        };
        let mut aggregate = crate::commands::spaces::vault_commands::blank_for_tests("link");
        aggregate.memory.title = Some("user ".repeat(1000));
        let prepared = PreparedCapture {
            details: crate::links::model::LinkDetails {
                title: Some("heading".into()),
                description: Some("description".into()),
                readable_text: "page ".repeat(300_000),
                ..Default::default()
            },
            files: Vec::new(),
            images: Vec::new(),
        };
        let sources = text_sources(&aggregate, &prepared);
        let planned =
            plan_documents(&crate::media::document_tokens::tests::tokenizer(), &sources).unwrap();
        let ids = planned
            .iter()
            .flatten()
            .flatten()
            .copied()
            .collect::<Vec<_>>();
        assert_eq!(ids.iter().filter(|id| **id == 2).count(), 1000);
        assert_eq!(ids.iter().filter(|id| **id == 4).count(), 1);
        assert_eq!(ids.iter().filter(|id| **id == 5).count(), 1);
        assert_eq!(
            ids.iter().filter(|id| **id == 1).count(),
            MAX_MEMORY_CONTENT_TOKENS - 1002
        );
        assert!(planned.iter().map(Vec::len).sum::<usize>() <= MAX_MEMORY_TEXT_BATCHES);
        assert_eq!(
            prepared.details.readable_text.len(),
            "page ".len() * 300_000
        );
    }
    #[test]
    fn retained_screenshot_readings_cannot_bypass_the_nine_call_admission() {
        use crate::links::model::{LinkDetails, ScreenshotReference, ScreenshotRole};
        use crate::media::document_tokens::{plan_documents, MAX_MEMORY_TEXT_BATCHES};
        let mut aggregate = crate::commands::spaces::vault_commands::blank_for_tests("link");
        let hash = "a".repeat(64);
        let prior = LinkDetails {
            screenshots: vec![ScreenshotReference {
                role: ScreenshotRole::Phone,
                content_hash: hash.clone(),
                width: 390,
                height: 844,
            }],
            ..Default::default()
        };
        aggregate.memory.payload_json = Some(serde_json::to_string(&prior).unwrap());
        aggregate.signals = (0..MAX_MEMORY_TEXT_BATCHES + 1)
            .map(|index| SignalRecord {
                id: format!("ocr-{index}"),
                signal_type: "ocr".into(),
                producer: "local:link:ocr:phone".into(),
                confidence: None,
                data_json: serde_json::json!({"text":"ocr", "contentHash":hash}).to_string(),
                version: None,
                created_at: 1,
                colors: Vec::new(),
            })
            .collect();
        let prepared = PreparedCapture {
            details: LinkDetails::default(),
            files: Vec::new(),
            images: Vec::new(),
        };
        let sources = text_sources(&aggregate, &prepared);
        assert_eq!(sources.len(), MAX_MEMORY_TEXT_BATCHES + 1);
        assert!(
            plan_documents(&crate::media::document_tokens::tests::tokenizer(), &sources)
                .unwrap_err()
                .contains("independent")
        );
    }
}
