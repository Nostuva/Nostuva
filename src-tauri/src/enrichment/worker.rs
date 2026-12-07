use crate::enrichment::persist;
use crate::enrichment::queue;
use crate::media::embeddings::{embedding_signal, EmbeddingGemmaEncoder, TextRole};
use crate::media::{
    color::ColorExtractor, ocr, tags, ColorPaletteData, EmbeddingData, SignalProducer, SignalType,
};
#[cfg(feature = "captions")]
use crate::media::{lfm2_vl::Lfm2Vl, CaptionData, Signal, VlmTagData};
use crate::structs::{EnrichmentJob, JobType};
use crate::vectors::{Modality, VectorIndex};
use sqlx::SqlitePool;
use std::{future::Future, time::Duration};
use tauri::{AppHandle, Emitter, Manager};

const TAG_PRODUCER: &str = "tag_synthesis";

pub struct EnrichmentWorker;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum WorkCompletion {
    Complete,
    Pending,
}

impl EnrichmentWorker {
    pub fn new() -> Self {
        Self
    }

    pub async fn process_job(
        &self,
        app: &AppHandle,
        pool: &SqlitePool,
        job: &EnrichmentJob,
    ) -> Result<(), String> {
        if crate::enrichment::job_waits(app, job.job_type) {
            log::debug!(
                "[{:?}] job={} memory={} waits for Wi-Fi or a cloud pause",
                job.job_type,
                job.id,
                job.memory_id
            );
            return Ok(());
        }
        let result = execute_job(pool, job, job_timeout(job.job_type), async {
            let _ = app.emit(
                "enrichment:running",
                serde_json::json!({ "job_id": job.id, "memory_id": job.memory_id }),
            );
            self.run_job(app, pool, job).await
        })
        .await;
        if matches!(result, Ok(None)) {
            let _ = app.emit(
                "enrichment:cancelled",
                serde_json::json!({ "job_id": job.id }),
            );
            return Ok(());
        }

        let _ = app.emit(
            "enrichment:progress",
            serde_json::json!({
                "job_id": job.id,
                "memory_id": job.memory_id,
                "job_type": job.job_type,
                "status": match &result { Ok(Some(WorkCompletion::Pending)) => "pending", Ok(_) => "completed", Err(_) => "failed" },
                "error": result.as_ref().err(),
            }),
        );

        result.map(|_| ())
    }

    async fn run_job(
        &self,
        app: &AppHandle,
        pool: &SqlitePool,
        job: &EnrichmentJob,
    ) -> Result<WorkCompletion, String> {
        if let Some(completion) = super::links::run(app, pool, job).await? {
            return Ok(completion);
        }
        if job.job_type == JobType::Embedding {
            return self
                .run_embedding(app, pool, &job.memory_id)
                .await
                .map(|_| WorkCompletion::Complete);
        }
        if job.job_type == JobType::VlmTagging {
            return super::cloud::run(app, pool, &job.memory_id).await;
        }
        if job.job_type == JobType::Transcription {
            return self
                .run_transcription_scaffold(pool, &job.memory_id)
                .await
                .map(|_| WorkCompletion::Complete);
        }
        let file_path = persist::get_memory_file_path(app, pool, &job.memory_id).await?;
        let thumb_path = persist::get_memory_thumb_path(app, pool, &job.memory_id).await;

        match job.job_type {
            JobType::Color => {
                self.run_color(
                    pool,
                    &job.memory_id,
                    thumb_path.as_deref().unwrap_or(&file_path),
                )
                .await
            }
            JobType::Ocr => self.run_ocr(app, pool, &job.memory_id, &file_path).await,
            JobType::Vlm => self.run_vlm(app, pool, &job.memory_id, &file_path).await,
            JobType::Embedding | JobType::Transcription | JobType::VlmTagging => unreachable!(),
        }
        .map(|_| WorkCompletion::Complete)
    }

    pub async fn process_pending(
        &self,
        app: &AppHandle,
        pool: &SqlitePool,
        limit: i64,
    ) -> Result<i64, String> {
        let pending = queue::get_pending(pool, limit).await?;
        let count = pending.len() as i64;
        if count > 0 {
            log::debug!("processing {} pending enrichment job(s)", count);
        }
        for job in &pending {
            let _ = self.process_job(app, pool, job).await;
        }
        Ok(count)
    }

    async fn run_color(
        &self,
        pool: &SqlitePool,
        memory_id: &str,
        file_path: &str,
    ) -> Result<(), String> {
        let extractor = ColorExtractor::new();
        let signals = extractor.produce(memory_id, file_path).await?;

        for signal in &signals {
            persist::store_signal(pool, signal).await?;

            if let Ok(palette) = serde_json::from_value::<ColorPaletteData>(signal.data.clone()) {
                persist::store_color_index(pool, memory_id, &signal.id, &palette).await?;
            }
        }

        Ok(())
    }

    async fn run_embedding(
        &self,
        app: &AppHandle,
        pool: &SqlitePool,
        memory_id: &str,
    ) -> Result<(), String> {
        let encoder =
            EmbeddingGemmaEncoder::new(crate::commands::models::embedding_model_dir(app)?);
        match persist::embedding_source(app, pool, memory_id).await? {
            persist::EmbeddingSource::Image(file_path) => {
                self.embed_image(app, pool, &encoder, memory_id, &file_path)
                    .await
            }
            persist::EmbeddingSource::Text(text) => {
                let embedding = encoder.encode_text(&text, TextRole::Document).await?;
                self.index_embedding(app, pool, memory_id, embedding, Modality::Text)
                    .await
                    .map(|_| ())
            }
            persist::EmbeddingSource::Nothing => {
                persist::remove_embeddings(pool, memory_id).await?;
                app.state::<VectorIndex>().remove_memory(memory_id)
            }
        }
    }

    async fn embed_image(
        &self,
        app: &AppHandle,
        pool: &SqlitePool,
        encoder: &EmbeddingGemmaEncoder,
        memory_id: &str,
        file_path: &str,
    ) -> Result<(), String> {
        let embedding = encoder.encode_image(file_path).await?;
        let embedding = self
            .index_embedding(app, pool, memory_id, embedding, Modality::Image)
            .await?;

        let settings = queue::load_settings(pool).await?;
        if !settings.enabled_producers.is_empty()
            && !settings
                .enabled_producers
                .iter()
                .any(|producer| producer == TAG_PRODUCER)
        {
            return Ok(());
        }
        let vocabulary = tags::vocabulary_vectors(encoder).await?;
        let scored = tags::top_tags(&embedding, vocabulary);
        let records: Vec<persist::AutoTagRecord> = scored
            .iter()
            .map(|tag| persist::AutoTagRecord {
                tag_name: tag.name.clone(),
                confidence: Some(tag.confidence),
                source: tags::TAG_SOURCE.to_string(),
            })
            .collect();
        let signal = tags::tag_signal(memory_id, scored)?;
        persist::store_signal(pool, &signal).await?;
        persist::clear_auto_tags_by_source_prefix(pool, memory_id, tags::TAG_SOURCE).await?;
        persist::store_auto_tags(pool, memory_id, &records).await
    }

    async fn index_embedding(
        &self,
        app: &AppHandle,
        pool: &SqlitePool,
        memory_id: &str,
        embedding: Vec<f32>,
        modality: Modality,
    ) -> Result<Vec<f32>, String> {
        let signal = embedding_signal(memory_id, embedding, modality.label())?;
        persist::store_signal(pool, &signal).await?;
        persist::remove_other_producers(pool, memory_id, SignalType::Embedding, &signal.producer)
            .await?;
        let data: EmbeddingData = serde_json::from_value(signal.data.clone())
            .map_err(|e| format!("Failed to read embedding back: {}", e))?;
        let model_id = signal
            .model_id
            .as_deref()
            .ok_or("Embedding signal has no model id")?;
        let index = app.state::<VectorIndex>();
        index.ensure_rebuilt(pool).await?;
        index.remove_memory(memory_id)?;
        index
            .upsert(model_id, modality, memory_id, &data.embedding)
            .map_err(|e| format!("Failed to store embedding in vector index: {}", e))?;
        Ok(data.embedding)
    }

    async fn run_ocr(
        &self,
        app: &AppHandle,
        pool: &SqlitePool,
        memory_id: &str,
        file_path: &str,
    ) -> Result<(), String> {
        let files = ocr::ModelFiles::in_directory(&crate::commands::models::ocr_model_dir(app)?);
        let reading = ocr::read_text(files, file_path).await?;
        let signal = ocr::ocr_signal(memory_id, &reading)?;
        persist::store_signal(pool, &signal).await?;
        persist::remove_other_producers(pool, memory_id, SignalType::OCR, &signal.producer).await
    }

    #[cfg(not(feature = "captions"))]
    async fn run_vlm(
        &self,
        _app: &AppHandle,
        _pool: &SqlitePool,
        _memory_id: &str,
        _file_path: &str,
    ) -> Result<(), String> {
        Err("Captions are not part of this build".to_string())
    }

    #[cfg(feature = "captions")]
    async fn run_vlm(
        &self,
        app: &AppHandle,
        pool: &SqlitePool,
        memory_id: &str,
        file_path: &str,
    ) -> Result<(), String> {
        let onnx_dir = app
            .path()
            .app_data_dir()
            .map_err(|e| format!("Failed to resolve app data dir: {}", e))?
            .join("models")
            .join("lfm2p5-vl")
            .join("onnx");

        let lfm2 = Lfm2Vl::new(
            onnx_dir.join("embed_images_fp16.onnx"),
            onnx_dir.join("embed_tokens_fp16.onnx"),
            onnx_dir.join("decoder_q4.onnx"),
        );

        let output = lfm2.run_all(app, file_path).await?;

        // Store Caption signal
        let caption_data = CaptionData {
            text: output.caption,
            model: "local:lfm2_vl".to_string(),
        };
        let caption_json = serde_json::to_value(&caption_data)
            .map_err(|e| format!("Failed to serialize caption: {}", e))?;
        let caption_signal = Signal::new(
            memory_id.to_string(),
            SignalType::Caption,
            "local:lfm2_vl".to_string(),
            caption_json,
        )
        .with_version(crate::media::lfm2_vl::MODEL_VERSION.to_string());
        persist::store_signal(pool, &caption_signal).await?;

        // Store VlmTagging signal + auto tags
        let mut records = Vec::<persist::AutoTagRecord>::new();
        for tag in output.tags.iter() {
            records.push(persist::AutoTagRecord {
                tag_name: tag.name.clone(),
                confidence: Some(tag.confidence),
                source: format!("vlm_{}", tag.category),
            });
        }

        let tag_data = VlmTagData {
            tags: output.tags,
            model: "local:lfm2_vl".to_string(),
        };
        let tag_json = serde_json::to_value(&tag_data)
            .map_err(|e| format!("Failed to serialize VLM tags: {}", e))?;
        let tag_signal = Signal::new(
            memory_id.to_string(),
            SignalType::VlmTagging,
            "local:lfm2_vl".to_string(),
            tag_json,
        )
        .with_version(crate::media::lfm2_vl::MODEL_VERSION.to_string());
        persist::store_signal(pool, &tag_signal).await?;
        persist::clear_auto_tags_by_source_prefix(pool, memory_id, "vlm_").await?;
        persist::store_auto_tags(pool, memory_id, &records).await?;

        Ok(())
    }

    async fn run_transcription_scaffold(
        &self,
        pool: &SqlitePool,
        memory_id: &str,
    ) -> Result<(), String> {
        log::info!("Transcription scaffold: no STT model configured for memory {memory_id}");
        sqlx::query(
            "UPDATE voice_meta SET transcript_status = 'pending', updated_at = $1 WHERE memory_id = $2",
        )
        .bind(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0),
        )
        .bind(memory_id)
        .execute(pool)
        .await
        .map_err(|e| format!("Failed to update voice_meta transcript status: {e}"))?;
        Ok(())
    }
}

fn job_timeout(job_type: JobType) -> Duration {
    Duration::from_secs(match job_type {
        JobType::Color => 30,
        JobType::Embedding => 300,
        JobType::Ocr => 180,
        JobType::VlmTagging => 300,
        JobType::Vlm | JobType::Transcription => 900,
    })
}

async fn execute_job(
    pool: &SqlitePool,
    job: &EnrichmentJob,
    timeout: Duration,
    work: impl Future<Output = Result<WorkCompletion, String>>,
) -> Result<Option<WorkCompletion>, String> {
    let started_at = chrono::Utc::now().timestamp_millis();
    let claimed = sqlx::query(
        "UPDATE enrichment_jobs SET status = 'running', started_at = $1 WHERE id = $2 AND status = 'pending'",
    )
    .bind(started_at)
    .bind(&job.id)
    .execute(pool)
    .await
    .map_err(|error| format!("Failed to claim enrichment job: {error}"))?;
    if claimed.rows_affected() == 0 {
        return Ok(None);
    }

    log::debug!(
        "[{:?}] job={} memory={} starting",
        job.job_type,
        job.id,
        job.memory_id
    );
    let started = std::time::Instant::now();
    let result = tokio::time::timeout(timeout, work)
        .await
        .unwrap_or_else(|_| {
            Err(format!(
                "{} enrichment job {} timed out after {}ms; the queue will continue",
                job.job_type,
                job.id,
                timeout.as_millis()
            ))
        });
    let completed_at = chrono::Utc::now().timestamp_millis();
    let duration_ms = started.elapsed().as_millis();
    let status = match &result {
        Ok(WorkCompletion::Complete) => "completed",
        Ok(WorkCompletion::Pending) => "pending",
        Err(_) => "failed",
    };
    sqlx::query(
        "UPDATE enrichment_jobs SET status = $1, error = $2, completed_at = $3 WHERE id = $4 AND status = 'running'",
    )
    .bind(status)
    .bind(result.as_ref().err())
    .bind(if status == "pending" { None } else { Some(completed_at) })
    .bind(&job.id)
    .execute(pool)
    .await
    .map_err(|error| format!("Failed to record enrichment job result: {error}"))?;
    match result {
        Ok(completion) => {
            log::debug!(
                "[{:?}] job={} memory={} completed in {}ms",
                job.job_type,
                job.id,
                job.memory_id,
                duration_ms
            );
            Ok(Some(completion))
        }
        Err(error) => {
            log::error!(
                "[{:?}] job={} memory={} failed after {}ms ({} error characters; details in job state)",
                job.job_type,
                job.id,
                job.memory_id,
                duration_ms,
                error.len()
            );
            Err(error)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::*;
    use sqlx::Row;

    #[tokio::test]
    async fn excessive_text_sources_fail_once_and_leave_the_existing_vector_unchanged() {
        use crate::media::document_tokens::{
            plan_documents, DocumentInput, TextPriority, MAX_MEMORY_TEXT_BATCHES,
        };
        let directory = tempfile::tempdir().unwrap();
        let pool = migrated_pool(&directory.path().join("db")).await;
        insert_memory(&pool, "link", None, None).await;
        sqlx::query("UPDATE memories SET type = 'link' WHERE id = 'link'")
            .execute(&pool)
            .await
            .unwrap();
        let signal = embedding_signal(
            "link",
            vec![0.5; crate::media::embeddings::EMBEDDING_DIM],
            "text",
        )
        .unwrap();
        persist::store_signal(&pool, &signal).await.unwrap();
        let before: String =
            sqlx::query_scalar("SELECT data_json FROM memory_signals WHERE id = $1")
                .bind(&signal.id)
                .fetch_one(&pool)
                .await
                .unwrap();
        queue::create_jobs(&pool, "link", &[JobType::Embedding])
            .await
            .unwrap();
        let job = queue::get_pending(&pool, 10).await.unwrap().remove(0);
        let error = execute_job(&pool, &job, Duration::from_secs(1), async {
            let documents = (0..MAX_MEMORY_TEXT_BATCHES + 1)
                .map(|_| DocumentInput::whole("ocr".to_string(), TextPriority::Recognition))
                .collect::<Vec<_>>();
            plan_documents(
                &crate::media::document_tokens::tests::tokenizer(),
                &documents,
            )?;
            Ok(WorkCompletion::Complete)
        })
        .await
        .unwrap_err();
        assert!(error.contains("independent"));
        let row: (String, Option<String>, Option<i64>) =
            sqlx::query_as("SELECT status, error, completed_at FROM enrichment_jobs WHERE id = $1")
                .bind(&job.id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(row.0, "failed");
        assert_eq!(row.1.as_deref(), Some(error.as_str()));
        assert!(row.2.is_some());
        assert!(queue::get_pending(&pool, 10).await.unwrap().is_empty());
        assert_eq!(
            execute_job(&pool, &job, Duration::from_secs(1), async {
                panic!("failed source admission must not rerun")
            })
            .await
            .unwrap(),
            None
        );
        let after: String =
            sqlx::query_scalar("SELECT data_json FROM memory_signals WHERE id = $1")
                .bind(&signal.id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(after, before);
    }

    #[tokio::test]
    async fn deferred_analysis_stays_pending_and_a_sibling_job_completes() {
        let directory = tempfile::tempdir().unwrap();
        let pool = migrated_pool(&directory.path().join("db")).await;
        insert_memory(&pool, "link", None, None).await;
        queue::create_jobs(&pool, "link", &[JobType::Embedding, JobType::Ocr])
            .await
            .unwrap();
        let jobs = queue::get_pending(&pool, 10).await.unwrap();
        assert_eq!(
            execute_job(&pool, &jobs[0], Duration::from_secs(1), async {
                Ok(WorkCompletion::Pending)
            })
            .await
            .unwrap(),
            Some(WorkCompletion::Pending)
        );
        assert_eq!(
            execute_job(&pool, &jobs[1], Duration::from_secs(1), async {
                Ok(WorkCompletion::Complete)
            })
            .await
            .unwrap(),
            Some(WorkCompletion::Complete)
        );
        let pending = queue::get_pending(&pool, 10).await.unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].id, jobs[0].id);
    }

    #[tokio::test]
    async fn timeout_records_failure_and_the_next_job_completes() {
        let dir = tempfile::tempdir().unwrap();
        let pool = migrated_pool(&dir.path().join("memories.db")).await;
        insert_memory(&pool, "photo", None, None).await;
        queue::create_jobs(&pool, "photo", &[JobType::Embedding, JobType::Color])
            .await
            .unwrap();
        let pending = queue::get_pending(&pool, 10).await.unwrap();
        let stuck = pending
            .iter()
            .find(|job| job.job_type == JobType::Embedding)
            .unwrap();
        let next = pending
            .iter()
            .find(|job| job.job_type == JobType::Color)
            .unwrap();

        let error = execute_job(
            &pool,
            stuck,
            Duration::from_millis(10),
            std::future::pending(),
        )
        .await
        .unwrap_err();
        assert!(error.contains("embedding"));
        assert!(error.contains(&stuck.id));
        assert!(error.contains("timed out after 10ms"));
        let row = sqlx::query(
            "SELECT status, error, started_at, completed_at FROM enrichment_jobs WHERE id = $1",
        )
        .bind(&stuck.id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(row.get::<String, _>("status"), "failed");
        assert_eq!(row.get::<String, _>("error"), error);
        assert!(row.get::<Option<i64>, _>("started_at").is_some());
        assert!(row.get::<Option<i64>, _>("completed_at").is_some());

        assert_eq!(
            execute_job(&pool, next, Duration::from_secs(1), async {
                Ok(WorkCompletion::Complete)
            })
            .await
            .unwrap(),
            Some(WorkCompletion::Complete)
        );
        let status: String = sqlx::query_scalar("SELECT status FROM enrichment_jobs WHERE id = $1")
            .bind(&next.id)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(status, "completed");
        assert!(queue::get_pending(&pool, 10).await.unwrap().is_empty());
        assert_eq!(
            execute_job(&pool, stuck, Duration::from_secs(1), async {
                panic!("failed jobs must not run again")
            })
            .await
            .unwrap(),
            None
        );
    }

    #[tokio::test]
    async fn timed_out_blocking_work_cannot_persist_a_late_result() {
        let dir = tempfile::tempdir().unwrap();
        let pool = migrated_pool(&dir.path().join("memories.db")).await;
        insert_memory(&pool, "photo", None, None).await;
        queue::create_jobs(&pool, "photo", &[JobType::Embedding])
            .await
            .unwrap();
        let pending = queue::get_pending(&pool, 1).await.unwrap();
        let (release, blocked) = std::sync::mpsc::channel();
        let (finished, done) = tokio::sync::oneshot::channel();
        let persisted = std::sync::atomic::AtomicBool::new(false);
        let work = async {
            tokio::task::spawn_blocking(move || {
                blocked.recv().unwrap();
                finished.send(()).unwrap();
            })
            .await
            .unwrap();
            persisted.store(true, std::sync::atomic::Ordering::SeqCst);
            Ok(WorkCompletion::Complete)
        };

        assert!(
            execute_job(&pool, &pending[0], Duration::from_millis(10), work)
                .await
                .unwrap_err()
                .contains("timed out")
        );
        release.send(()).unwrap();
        tokio::time::timeout(Duration::from_secs(1), done)
            .await
            .unwrap()
            .unwrap();
        assert!(!persisted.load(std::sync::atomic::Ordering::SeqCst));
    }

    #[test]
    fn local_vlm_has_a_generous_but_finite_deadline() {
        assert_eq!(job_timeout(JobType::Vlm), Duration::from_secs(15 * 60));
        assert!(job_timeout(JobType::Vlm) > job_timeout(JobType::Embedding));
    }

    #[tokio::test]
    async fn a_colour_palette_fills_memory_colors_and_never_the_tag_pool() {
        let dir = tempfile::tempdir().unwrap();
        let pool = migrated_pool(&dir.path().join("memories.db")).await;
        insert_memory(&pool, "photo", None, None).await;
        let file = dir.path().join("photo.png");
        image::RgbImage::from_fn(32, 32, |x, _| {
            if x < 16 {
                image::Rgb([200, 30, 30])
            } else {
                image::Rgb([20, 40, 200])
            }
        })
        .save(&file)
        .unwrap();

        EnrichmentWorker::new()
            .run_color(&pool, "photo", file.to_str().unwrap())
            .await
            .unwrap();

        let swatches: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM memory_colors")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert!(swatches > 0);
        let tags: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM memory_tags")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(tags, 0);
        assert!(crate::tags::pool::pool_entries(&pool, "", 50)
            .await
            .unwrap()
            .is_empty());
    }
}
