use crate::db;
use crate::media::color::{hex_to_rgb, named_color_to_rgb, rgb_to_lab};
use crate::media::embeddings::{EmbeddingGemmaEncoder, EMBEDDING_MODEL_KEY, MODEL_VERSION};
use crate::media::ocr;
use crate::search::blocks::Block;
use crate::search::date_reader::LocalDates;
use crate::search::grammar::{parse_search_text_with, ParsedSearchText};
use crate::search::memory_search::{
    active_memory_ids, is_semantic_match,
    search_memories_while_embedding as search_while_embedding, semantic_words, SearchOutcome,
    COLOR_TOLERANCE,
};
use crate::search::query_embeddings::{self, QueryEmbeddings};
use crate::search::search_by_color;
use crate::search::semantic_readiness::{ModelFingerprint, SemanticReadiness, Verdict};
use crate::structs::SearchResultItem;
use crate::vectors::{StoredVector, VectorIndex};
use sqlx::Row;
use tauri::{AppHandle, Emitter, Manager};

const DEFAULT_LIMIT: usize = 50;
pub(crate) const SEMANTIC_SETTLED_EVENT: &str = "search:semantic-settled";

async fn exclude_inactive_memories(
    pool: &sqlx::SqlitePool,
    results: Vec<SearchResultItem>,
) -> Result<Vec<SearchResultItem>, String> {
    let ids: Vec<String> = results.iter().map(|item| item.memory_id.clone()).collect();
    let active = active_memory_ids(pool, &ids).await?;
    Ok(results
        .into_iter()
        .filter(|item| active.contains(&item.memory_id))
        .collect())
}

pub(crate) async fn exclude_content_locked(
    pool: &sqlx::SqlitePool,
    results: Vec<SearchResultItem>,
) -> Result<Vec<SearchResultItem>, String> {
    let ids: Vec<String> = results.iter().map(|item| item.memory_id.clone()).collect();
    let locked = locked_memory_ids(pool, &ids).await?;
    Ok(results
        .into_iter()
        .filter(|item| !locked.contains(&item.memory_id))
        .collect())
}

async fn locked_memory_ids(
    pool: &sqlx::SqlitePool,
    ids: &[String],
) -> Result<std::collections::HashSet<String>, String> {
    let mut locked = std::collections::HashSet::new();
    for chunk in ids.chunks(500) {
        let placeholders = vec!["?"; chunk.len()].join(",");
        let sql = format!(
            "SELECT m.id FROM memories m WHERE m.id IN ({placeholders}) AND {}",
            crate::vault_locks::memory_shows_held_sql("m.id")
        );
        let mut query = sqlx::query_scalar::<_, String>(&sql);
        for id in chunk {
            query = query.bind(id.as_str());
        }
        locked.extend(
            query
                .fetch_all(pool)
                .await
                .map_err(|e| format!("Failed to check memory locks: {e}"))?,
        );
    }
    Ok(locked)
}

pub(crate) async fn query_embedding(
    app: &AppHandle,
    index: &VectorIndex,
    text: &str,
) -> (Option<Vec<f32>>, bool) {
    embed_query(app, index, text, None).await
}

/// The search field's query: cached by words, and skipped when a later query
/// has arrived before this one reached the model.
async fn shell_query_embedding(
    app: &AppHandle,
    index: &VectorIndex,
    text: &str,
) -> (Option<Vec<f32>>, bool) {
    embed_query(app, index, text, Some(query_embeddings::shell())).await
}

async fn embed_query(
    app: &AppHandle,
    index: &VectorIndex,
    text: &str,
    shell: Option<&QueryEmbeddings>,
) -> (Option<Vec<f32>>, bool) {
    if !crate::enrichment::analysis_enabled()
        || (index.is_rebuilt() && index.len(EMBEDDING_MODEL_KEY) == 0)
    {
        return (None, false);
    }
    let encoder = match embedding_encoder(app) {
        Ok(encoder) => encoder,
        Err(error) => {
            log::warn!("Semantic search unavailable: {}", error);
            return (None, false);
        }
    };
    let readiness = app.state::<SemanticReadiness>();
    let fingerprint = text_model_fingerprint(&encoder);
    match readiness.verdict(fingerprint) {
        Verdict::Skip => (None, false),
        Verdict::Pending => (None, true),
        Verdict::Warm => {
            warm_text_model(app.clone(), encoder, fingerprint);
            (None, true)
        }
        Verdict::Use => {
            let Some(shell) = shell else {
                let _lane = query_embeddings::shell().lane().await;
                return encode_query(&encoder, &readiness, fingerprint, text).await;
            };
            if let Some(embedding) = shell.cached(fingerprint, text) {
                return (Some(embedding), false);
            }
            let ticket = shell.ticket();
            let _lane = shell.lane().await;
            if let Some(embedding) = shell.cached(fingerprint, text) {
                return (Some(embedding), false);
            }
            if !shell.is_latest(&ticket) {
                log::debug!("Search query superseded before its embedding");
                return (None, false);
            }
            let outcome = encode_query(&encoder, &readiness, fingerprint, text).await;
            if let (Some(embedding), _) = &outcome {
                shell.remember(fingerprint, text, embedding);
            }
            outcome
        }
    }
}

async fn encode_query(
    encoder: &EmbeddingGemmaEncoder,
    readiness: &SemanticReadiness,
    fingerprint: ModelFingerprint,
    text: &str,
) -> (Option<Vec<f32>>, bool) {
    match encoder.encode_query(text).await {
        Ok(embedding) => (Some(embedding), false),
        Err(error) => {
            log::warn!("Semantic search unavailable: {}", error);
            readiness.fail(fingerprint);
            (None, false)
        }
    }
}

pub(crate) fn automatic_query_fingerprint(app: &AppHandle) -> Result<ModelFingerprint, String> {
    Ok(text_model_fingerprint(&embedding_encoder(app)?))
}

fn text_model_fingerprint(encoder: &EmbeddingGemmaEncoder) -> ModelFingerprint {
    if encoder.text_files_present() {
        ModelFingerprint::of_file(&encoder.text_model_fingerprint_path())
    } else {
        ModelFingerprint::missing()
    }
}

fn warm_text_model(app: AppHandle, encoder: EmbeddingGemmaEncoder, fingerprint: ModelFingerprint) {
    tauri::async_runtime::spawn(async move {
        let outcome = async {
            let pool = db::get_pool(&app)?;
            let index = app.state::<VectorIndex>();
            index.ensure_rebuilt(&pool).await?;
            encoder.warm_text().await
        }
        .await;
        if let Err(error) = &outcome {
            log::warn!("Semantic search preparation failed: {}", error);
        }
        app.state::<SemanticReadiness>()
            .finish_loading(fingerprint, outcome.is_ok());
        log::debug!(
            "Semantic search preparation settled ready={}",
            outcome.is_ok()
        );
        let _ = app.emit(SEMANTIC_SETTLED_EVENT, ());
    });
}

fn embedding_encoder(app: &AppHandle) -> Result<EmbeddingGemmaEncoder, String> {
    Ok(EmbeddingGemmaEncoder::new(
        crate::commands::models::embedding_model_dir(app)?,
    ))
}

#[tauri::command]
pub fn parse_search_text(text: String) -> ParsedSearchText {
    parse_search_text_with(&text, &LocalDates)
}

/// Embeds the plain words of the text being typed while the search field
/// waits out its debounce, so its search finds them cached instead of
/// running the model beside the word search. Does nothing until a
/// search has loaded the model.
#[tauri::command]
pub async fn prepare_search_text(app: AppHandle, text: String) {
    let words = semantic_words(&searched_blocks(&text));
    if !words.is_empty() {
        prepare_query_embedding(&app, &words).await;
    }
}

fn searched_blocks(text: &str) -> Vec<Block> {
    parse_search_text_with(text, &LocalDates)
        .blocks
        .into_iter()
        .filter(|parsed| parsed.error.is_none())
        .map(|parsed| parsed.block)
        .collect()
}

async fn prepare_query_embedding(app: &AppHandle, words: &str) {
    let index = app.state::<VectorIndex>();
    if !crate::enrichment::analysis_enabled()
        || !index.is_rebuilt()
        || index.len(EMBEDDING_MODEL_KEY) == 0
    {
        return;
    }
    let Ok(encoder) = embedding_encoder(app) else {
        return;
    };
    let readiness = app.state::<SemanticReadiness>();
    let fingerprint = text_model_fingerprint(&encoder);
    let shell = query_embeddings::shell();
    if !readiness.is_ready(fingerprint) || shell.cached(fingerprint, words).is_some() {
        return;
    }
    let preparation = shell.preparation();
    let _lane = shell.lane().await;
    if !shell.is_current(&preparation) || shell.cached(fingerprint, words).is_some() {
        return;
    }
    if let (Some(embedding), _) = encode_query(&encoder, &readiness, fingerprint, words).await {
        shell.remember(fingerprint, words, &embedding);
    }
}

#[tauri::command]
pub async fn search_memories(
    app: AppHandle,
    blocks: Vec<Block>,
    limit: Option<usize>,
    space_id: Option<String>,
) -> Result<SearchOutcome, String> {
    let pool = db::get_pool(&app)?;
    let index = app.state::<VectorIndex>();

    let words = semantic_words(&blocks);
    let pending = std::sync::atomic::AtomicBool::new(false);
    let embedding = async {
        if words.is_empty() {
            return None;
        }
        let (embedding, waiting) = shell_query_embedding(&app, &index, &words).await;
        pending.store(waiting, std::sync::atomic::Ordering::Relaxed);
        embedding
    };
    let mut outcome = search_while_embedding(
        &pool,
        &index,
        &blocks,
        EMBEDDING_MODEL_KEY,
        embedding,
        limit,
        space_id.as_deref(),
    )
    .await?;
    outcome.semantic_pending = pending.load(std::sync::atomic::Ordering::Relaxed);
    Ok(outcome)
}

#[tauri::command]
pub async fn search_by_color_hex(
    app: AppHandle,
    hex_color: String,
    limit: Option<usize>,
) -> Result<Vec<SearchResultItem>, String> {
    let pool = db::get_pool(&app)?;
    let limit = limit.unwrap_or(DEFAULT_LIMIT);

    let rgb = hex_to_rgb(&hex_color)
        .or_else(|| named_color_to_rgb(&hex_color))
        .ok_or_else(|| format!("Invalid color: {}", hex_color))?;

    let lab = rgb_to_lab(rgb);
    let color_results = search_by_color(&pool, &lab, COLOR_TOLERANCE, limit).await?;

    let unfiltered: Vec<SearchResultItem> = color_results
        .into_iter()
        .map(|cr| SearchResultItem {
            memory_id: cr.memory_id,
            score: cr.total_weight,
            match_sources: vec!["color".to_string()],
        })
        .collect();

    let active = exclude_inactive_memories(&pool, unfiltered).await?;

    exclude_content_locked(&pool, active).await
}

#[tauri::command]
pub async fn semantic_search(
    app: AppHandle,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<SearchResultItem>, String> {
    if !crate::enrichment::analysis_enabled() {
        return Err(crate::enrichment::ANALYSIS_OFF_MESSAGE.to_string());
    }
    let limit = limit.unwrap_or(DEFAULT_LIMIT);
    let pool = db::get_pool(&app)?;
    let index = app.state::<VectorIndex>();
    index.ensure_rebuilt(&pool).await?;

    let query_embedding = embedding_encoder(&app)?.encode_query(&query).await?;
    let hits = index.search(EMBEDDING_MODEL_KEY, &query_embedding, limit)?;

    let unfiltered: Vec<SearchResultItem> = hits
        .into_iter()
        .filter(|hit| is_semantic_match(hit.similarity, hit.modality))
        .map(|hit| SearchResultItem {
            memory_id: hit.memory_id,
            score: hit.similarity,
            match_sources: vec![format!("semantic_{}", hit.modality.label())],
        })
        .collect();

    let active = exclude_inactive_memories(&pool, unfiltered).await?;
    exclude_content_locked(&pool, active).await
}

#[tauri::command]
pub async fn find_similar(
    app: AppHandle,
    memory_id: String,
    limit: Option<usize>,
) -> Result<Vec<SearchResultItem>, String> {
    let pool = db::get_pool(&app)?;
    let index = app.state::<VectorIndex>();
    similar_to(&pool, &index, &memory_id, limit.unwrap_or(20)).await
}

pub(crate) async fn similar_to(
    pool: &sqlx::SqlitePool,
    index: &VectorIndex,
    memory_id: &str,
    limit: usize,
) -> Result<Vec<SearchResultItem>, String> {
    crate::vault_locks::ensure_memory_open(pool, memory_id).await?;
    index.ensure_rebuilt(pool).await?;
    let row = sqlx::query(
        "SELECT model_id, dimension, data_json FROM memory_signals WHERE memory_id = $1 AND signal_type = 'embedding' AND NOT (model_id = $2 AND COALESCE(version, '') != $3) ORDER BY CASE WHEN json_extract(data_json, '$.modality') = 'text' THEN 0 ELSE 1 END, created_at DESC LIMIT 1",
    )
    .bind(memory_id)
    .bind(EMBEDDING_MODEL_KEY)
    .bind(MODEL_VERSION)
    .fetch_optional(pool)
    .await
    .map_err(|e| format!("Failed to query embedding: {}", e))?;
    let Some(row) = row else {
        return Err("No embedding found for this memory".to_string());
    };
    let stored = StoredVector::read(
        &row.get::<String, _>("model_id"),
        row.get("dimension"),
        &row.get::<String, _>("data_json"),
    )?;
    let hits = index.search(&stored.model_id, &stored.embedding, limit + 1)?;
    let unfiltered: Vec<SearchResultItem> = hits
        .into_iter()
        .filter(|hit| hit.memory_id != memory_id)
        .take(limit)
        .map(|hit| SearchResultItem {
            memory_id: hit.memory_id,
            score: hit.similarity,
            match_sources: vec![format!("similar_{}", hit.modality.label())],
        })
        .collect();
    let active = exclude_inactive_memories(pool, unfiltered).await?;
    exclude_content_locked(pool, active).await
}

pub(crate) async fn ocr_source_relpath(
    pool: &sqlx::SqlitePool,
    memory_id: &str,
) -> Result<String, String> {
    crate::vault_locks::ensure_memory_open(pool, memory_id).await?;
    let row = sqlx::query(
        r#"SELECT a.storage_relpath
        FROM memory_attachments ma
        JOIN attachments a ON a.id = ma.attachment_id
        WHERE ma.memory_id = $1
        ORDER BY ma.position ASC
        LIMIT 1"#,
    )
    .bind(memory_id)
    .fetch_optional(pool)
    .await
    .map_err(|e| format!("Failed to query attachment: {}", e))?;
    let row = row.ok_or("No attachment found for memory")?;
    Ok(row.get("storage_relpath"))
}

#[tauri::command]
pub async fn extract_text_ocr(
    app: AppHandle,
    memory_id: String,
) -> Result<serde_json::Value, String> {
    if !crate::enrichment::analysis_enabled() {
        return Err(crate::enrichment::ANALYSIS_OFF_MESSAGE.to_string());
    }
    let pool = db::get_pool(&app)?;
    let storage_relpath = ocr_source_relpath(&pool, &memory_id).await?;
    let attachments_dir = db::get_attachments_dir(&app)?;
    let file_path = attachments_dir.join(&storage_relpath);
    let files = ocr::ModelFiles::in_directory(&crate::commands::models::ocr_model_dir(&app)?);

    let reading = ocr::read_text(files, &file_path.to_string_lossy()).await?;
    let signal = ocr::ocr_signal(&memory_id, &reading)?;
    crate::enrichment::persist::store_signal(&pool, &signal).await?;
    crate::enrichment::persist::remove_other_producers(
        &pool,
        &memory_id,
        crate::media::SignalType::OCR,
        &signal.producer,
    )
    .await?;
    Ok(signal.data)
}
