#[cfg(test)]
use super::document_tokens::bounded_token_batches;
use super::document_tokens::{plan_documents, DocumentInput, DOCUMENT_PREFIX, MAX_TEXT_TOKENS};
use crate::media::{ort_runtime, EmbeddingData, Signal, SignalType};
use image::imageops::FilterType;
use once_cell::sync::Lazy;
use ort::memory::Allocator;
use ort::session::{RunOptions, Session};
use ort::value::Tensor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::time::{Duration, Instant};
use tokenizers::Tokenizer;

pub const EMBEDDING_MODEL_KEY: &str = "local:embeddinggemma2";
pub const MODEL_VERSION: &str = "embeddinggemma-2-q4-d512-s280-v1";
pub const EMBEDDING_DIM: usize = 512;
pub const IMAGE_MATCH_FLOOR: f32 = 0.63;
pub const TEXT_MATCH_FLOOR: f32 = 0.66;
pub const TEXT_MODEL_FILE: &str = "model_q4.onnx";
pub const TEXT_MODEL_DATA_FILE: &str = "model_q4.onnx_data";
pub const VISION_MODEL_FILE: &str = "vision_encoder_q4.onnx";
pub const VISION_MODEL_DATA_FILE: &str = "vision_encoder_q4.onnx_data";
pub const TOKENIZER_FILE: &str = "tokenizer.json";

const NATIVE_DIM: usize = 768;
const SOFT_TOKEN_BUDGET: usize = 280;
const PATCH_SIDE: usize = 16;
const PATCH_VALUES: usize = PATCH_SIDE * PATCH_SIDE * 3;
const PATCHES_PER_SOFT_TOKEN: usize = 9;
const RESIZE_STEP: f64 = 48.0;
const IMAGE_FEATURE_WIDTH: i64 = 512;
const QUERY_PREFIX: &str = "task: search result | query: ";
const IMAGE_START: &str = "<|image>";
const IMAGE_SLOT: &str = "<|image|>";
const IMAGE_END: &str = "<image|>";

static IMAGE_MODEL: Lazy<Mutex<Option<Session>>> = Lazy::new(|| Mutex::new(None));
static TEXT_MODEL: Lazy<Mutex<Option<Session>>> = Lazy::new(|| Mutex::new(None));
/// Read-shared: a query tokenizes while a long document is being planned.
static TOKENIZER: Lazy<RwLock<Option<Tokenizer>>> = Lazy::new(|| RwLock::new(None));

/// Search queries share the text model with background embedding but never
/// wait behind it: a query stops the background inference in flight, and
/// background inference starts again only after searching has been quiet for
/// `SEARCH_QUIET`, so a typing burst does not restart the same chunk on every
/// keystroke.
static QUERIES_WAITING: AtomicUsize = AtomicUsize::new(0);
const SEARCH_QUIET: Duration = Duration::from_millis(1000);
static CLOCK: Lazy<Instant> = Lazy::new(Instant::now);
static LAST_QUERY_MS: AtomicU64 = AtomicU64::new(0);
static QUERIES_DONE: Lazy<(Mutex<()>, Condvar)> = Lazy::new(|| (Mutex::new(()), Condvar::new()));
static BACKGROUND_RUN: Lazy<Mutex<Option<Arc<BackgroundRun>>>> = Lazy::new(|| Mutex::new(None));

struct BackgroundRun {
    options: RunOptions,
    stopped: AtomicBool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lane {
    Query,
    Background,
}

struct WaitingQuery;

impl WaitingQuery {
    fn enter() -> Self {
        QUERIES_WAITING.fetch_add(1, Ordering::SeqCst);
        if let Ok(run) = BACKGROUND_RUN.lock() {
            if let Some(run) = run.as_ref() {
                run.stopped.store(true, Ordering::SeqCst);
                let _ = run.options.terminate();
            }
        }
        Self
    }
}

impl Drop for WaitingQuery {
    fn drop(&mut self) {
        LAST_QUERY_MS.store(CLOCK.elapsed().as_millis() as u64 + 1, Ordering::SeqCst);
        if QUERIES_WAITING.fetch_sub(1, Ordering::SeqCst) == 1 {
            let (lock, done) = &*QUERIES_DONE;
            let _guard = lock.lock();
            done.notify_all();
        }
    }
}

fn wait_for_queries() {
    let (lock, done) = &*QUERIES_DONE;
    let Ok(mut guard) = lock.lock() else {
        return;
    };
    loop {
        let pause = if QUERIES_WAITING.load(Ordering::SeqCst) > 0 {
            Duration::from_millis(20)
        } else {
            let last = LAST_QUERY_MS.load(Ordering::SeqCst);
            let since = (CLOCK.elapsed().as_millis() as u64).saturating_sub(last);
            if last == 0 || since >= SEARCH_QUIET.as_millis() as u64 {
                return;
            }
            SEARCH_QUIET - Duration::from_millis(since)
        };
        guard = match done.wait_timeout(guard, pause) {
            Ok((guard, _)) => guard,
            Err(_) => return,
        };
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextRole {
    Query,
    Document,
}

impl TextRole {
    fn prefix(self) -> &'static str {
        match self {
            TextRole::Query => QUERY_PREFIX,
            TextRole::Document => DOCUMENT_PREFIX,
        }
    }
}

pub struct EmbeddingGemmaEncoder {
    directory: PathBuf,
}

impl EmbeddingGemmaEncoder {
    pub fn new(directory: PathBuf) -> Self {
        Self { directory }
    }

    pub fn directory(&self) -> &Path {
        &self.directory
    }

    pub fn text_model_fingerprint_path(&self) -> PathBuf {
        self.directory.join(TEXT_MODEL_DATA_FILE)
    }

    pub fn text_files_present(&self) -> bool {
        [TEXT_MODEL_FILE, TEXT_MODEL_DATA_FILE, TOKENIZER_FILE]
            .iter()
            .all(|name| self.directory.join(name).is_file())
    }

    pub fn image_files_present(&self) -> bool {
        self.text_files_present()
            && [VISION_MODEL_FILE, VISION_MODEL_DATA_FILE]
                .iter()
                .all(|name| self.directory.join(name).is_file())
    }

    pub async fn warm_text(&self) -> Result<(), String> {
        let directory = self.directory.clone();
        tauri::async_runtime::spawn_blocking(move || {
            load_tokenizer(&directory)?;
            load_text_model(&directory)
        })
        .await
        .map_err(|e| format!("Text model load panicked: {}", e))?
    }

    /// Background text encoding: yields the text model to search queries.
    pub async fn encode_text(&self, text: &str, role: TextRole) -> Result<Vec<f32>, String> {
        let directory = self.directory.clone();
        let text = text.to_string();
        tauri::async_runtime::spawn_blocking(move || {
            encode_text_blocking(&directory, &text, role, Lane::Background)
        })
        .await
        .map_err(|e| format!("Text encoding task panicked: {}", e))?
    }

    /// A search query, ahead of any background embedding.
    pub async fn encode_query(&self, text: &str) -> Result<Vec<f32>, String> {
        let directory = self.directory.clone();
        let text = text.to_string();
        tauri::async_runtime::spawn_blocking(move || {
            encode_text_blocking(&directory, &text, TextRole::Query, Lane::Query)
        })
        .await
        .map_err(|e| format!("Query encoding task panicked: {}", e))?
    }

    pub async fn encode_image(&self, image_path: &str) -> Result<Vec<f32>, String> {
        let directory = self.directory.clone();
        let image_path = image_path.to_string();
        tauri::async_runtime::spawn_blocking(move || encode_image_blocking(&directory, &image_path))
            .await
            .map_err(|e| format!("Encoding task panicked: {}", e))?
    }

    pub async fn encode_documents(
        &self,
        documents: Vec<DocumentInput>,
    ) -> Result<Vec<Vec<f32>>, String> {
        self.encode_documents_until(documents, || false).await
    }

    /// Like `encode_documents`, but `stop` is checked before every model call.
    pub async fn encode_documents_until(
        &self,
        documents: Vec<DocumentInput>,
        stop: impl Fn() -> bool + Send + 'static,
    ) -> Result<Vec<Vec<f32>>, String> {
        if documents.is_empty() {
            return Ok(Vec::new());
        }
        let directory = self.directory.clone();
        tauri::async_runtime::spawn_blocking(move || {
            load_tokenizer(&directory)?;
            let planned = {
                let guard = TOKENIZER
                    .read()
                    .map_err(|error| format!("Lock error: {error}"))?;
                let tokenizer = guard.as_ref().ok_or("Tokenizer not loaded")?;
                plan_documents(tokenizer, &documents)?
            };
            embed_planned(planned, &stop, |ids| {
                sentence_embedding(&directory, ids, Vec::new(), 0, Lane::Background)
            })
        })
        .await
        .map_err(|error| format!("Document encoding task panicked: {error}"))?
    }

    pub async fn encode_pixels(&self, image: image::DynamicImage) -> Result<Vec<f32>, String> {
        let directory = self.directory.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let image = super::ephemeral::EphemeralPixels(image);
            encode_pixels_blocking(&directory, &image)
        })
        .await
        .map_err(|_| "In-memory image embedding failed".to_string())?
    }
}

fn embed_planned(
    planned: Vec<Vec<Vec<i64>>>,
    stop: &dyn Fn() -> bool,
    mut embed: impl FnMut(Vec<i64>) -> Result<Vec<f32>, String>,
) -> Result<Vec<Vec<f32>>, String> {
    planned
        .into_iter()
        .map(|batches| {
            let vectors = batches
                .into_iter()
                .map(|ids| {
                    if stop() {
                        return Err("Document encoding cancelled".to_string());
                    }
                    embed(ids)
                })
                .collect::<Result<Vec<_>, _>>()?;
            mean_embeddings(&vectors)
        })
        .collect()
}

pub fn mean_embeddings(vectors: &[Vec<f32>]) -> Result<Vec<f32>, String> {
    if vectors.is_empty() {
        return Err("No embeddings to combine".to_string());
    }
    let mut combined = vec![0.0; EMBEDDING_DIM];
    for vector in vectors {
        if vector.len() != EMBEDDING_DIM || vector.iter().any(|value| !value.is_finite()) {
            return Err("Invalid embedding to combine".to_string());
        }
        for (sum, value) in combined.iter_mut().zip(vector) {
            *sum += value;
        }
    }
    let norm = combined
        .iter()
        .map(|value| value * value)
        .sum::<f32>()
        .sqrt();
    if !norm.is_finite() || norm < 1e-12 {
        return Err("Combined embedding has no direction".to_string());
    }
    for value in &mut combined {
        *value /= norm;
    }
    Ok(combined)
}

fn encode_text_blocking(
    directory: &Path,
    text: &str,
    role: TextRole,
    lane: Lane,
) -> Result<Vec<f32>, String> {
    load_tokenizer(directory)?;
    let ids = {
        let guard = TOKENIZER.read().map_err(|e| format!("Lock error: {}", e))?;
        let tokenizer = guard.as_ref().ok_or("Tokenizer not loaded")?;
        let encoding = tokenizer
            .encode(format!("{}{}", role.prefix(), text), true)
            .map_err(|e| format!("Tokenize error: {}", e))?;
        clamp_ids(encoding.get_ids())
    };
    sentence_embedding(directory, ids, Vec::new(), 0, lane)
}

fn encode_image_blocking(directory: &Path, image_path: &str) -> Result<Vec<f32>, String> {
    let image = super::display::open_for_analysis(Path::new(image_path))
        .map_err(|e| format!("Failed to open image: {}", e))?;
    encode_pixels_blocking(directory, &image)
}

fn encode_pixels_blocking(
    directory: &Path,
    image: &image::DynamicImage,
) -> Result<Vec<f32>, String> {
    load_tokenizer(directory)?;
    load_image_model(directory)?;
    let ImagePatches {
        pixels,
        positions,
        soft_tokens,
    } = image_patches(&image);
    wait_for_queries();
    let features = image_features(pixels, positions, soft_tokens)?;
    let ids = {
        let guard = TOKENIZER.read().map_err(|e| format!("Lock error: {}", e))?;
        let tokenizer = guard.as_ref().ok_or("Tokenizer not loaded")?;
        let placeholder = format!("{IMAGE_START}{}{IMAGE_END}", IMAGE_SLOT.repeat(soft_tokens));
        tokenizer
            .encode(placeholder, true)
            .map_err(|e| format!("Tokenize error: {}", e))?
            .get_ids()
            .iter()
            .map(|&id| i64::from(id))
            .collect::<Vec<_>>()
    };
    sentence_embedding(directory, ids, features, soft_tokens, Lane::Background)
}

fn clamp_ids(ids: &[u32]) -> Vec<i64> {
    let mut ids: Vec<i64> = ids.iter().map(|&id| i64::from(id)).collect();
    if ids.len() > MAX_TEXT_TOKENS {
        let end = *ids.last().unwrap_or(&0);
        ids.truncate(MAX_TEXT_TOKENS - 1);
        ids.push(end);
    }
    ids
}

fn image_features(
    pixels: Vec<f32>,
    positions: Vec<i64>,
    soft_tokens: usize,
) -> Result<Vec<f32>, String> {
    let mut guard = IMAGE_MODEL
        .lock()
        .map_err(|e| format!("Lock error: {}", e))?;
    let session = guard.as_mut().ok_or("Image model not loaded")?;
    let count = positions.len() / 2;
    let outputs = session
        .run(ort::inputs![
            "pixel_values" => Tensor::from_array(([1usize, count, PATCH_VALUES], pixels))
                .map_err(|e| format!("Failed to create pixel tensor: {}", e))?,
            "pixel_position_ids" => Tensor::from_array(([1usize, count, 2], positions))
                .map_err(|e| format!("Failed to create position tensor: {}", e))?,
        ])
        .map_err(|e| format!("Vision inference failed: {}", e))?;
    let (_, data) = outputs["image_features"]
        .try_extract_tensor::<f32>()
        .map_err(|e| format!("Failed to extract image features: {}", e))?;
    if data.len() != soft_tokens * IMAGE_FEATURE_WIDTH as usize {
        return Err(format!(
            "Unexpected image feature size: {} values for {} soft tokens",
            data.len(),
            soft_tokens
        ));
    }
    Ok(data.to_vec())
}

fn sentence_embedding(
    directory: &Path,
    ids: Vec<i64>,
    features: Vec<f32>,
    feature_count: usize,
    lane: Lane,
) -> Result<Vec<f32>, String> {
    if lane == Lane::Query {
        let _waiting = WaitingQuery::enter();
        load_text_model(directory)?;
        let mut guard = TEXT_MODEL
            .lock()
            .map_err(|e| format!("Lock error: {}", e))?;
        let session = guard.as_mut().ok_or("Text model not loaded")?;
        return run_text_model(session, &ids, &features, feature_count, None);
    }
    load_text_model(directory)?;
    loop {
        wait_for_queries();
        let mut guard = TEXT_MODEL
            .lock()
            .map_err(|e| format!("Lock error: {}", e))?;
        let run = Arc::new(BackgroundRun {
            options: RunOptions::new().map_err(|e| format!("Run options: {}", e))?,
            stopped: AtomicBool::new(false),
        });
        *BACKGROUND_RUN
            .lock()
            .map_err(|e| format!("Lock error: {}", e))? = Some(run.clone());
        let result = if QUERIES_WAITING.load(Ordering::SeqCst) > 0 {
            None
        } else {
            let session = guard.as_mut().ok_or("Text model not loaded")?;
            Some(run_text_model(
                session,
                &ids,
                &features,
                feature_count,
                Some(&run.options),
            ))
        };
        *BACKGROUND_RUN
            .lock()
            .map_err(|e| format!("Lock error: {}", e))? = None;
        drop(guard);
        match result {
            Some(Err(_)) if run.stopped.load(Ordering::SeqCst) => continue,
            Some(result) => return result,
            None => continue,
        }
    }
}

fn run_text_model(
    session: &mut Session,
    ids: &[i64],
    features: &[f32],
    feature_count: usize,
    options: Option<&RunOptions>,
) -> Result<Vec<f32>, String> {
    let length = ids.len();
    let allocator = Allocator::default();
    let empty_features = || {
        Tensor::<f32>::new(&allocator, [0_i64, IMAGE_FEATURE_WIDTH])
            .map_err(|e| format!("Failed to create empty feature tensor: {}", e))
    };
    let image_features = if feature_count == 0 {
        empty_features()?
    } else {
        Tensor::from_array((
            [feature_count, IMAGE_FEATURE_WIDTH as usize],
            features.to_vec(),
        ))
        .map_err(|e| format!("Failed to create feature tensor: {}", e))?
    };
    let inputs = ort::inputs![
        "input_ids" => Tensor::from_array(([1usize, length], ids.to_vec()))
            .map_err(|e| format!("Failed to create id tensor: {}", e))?,
        "attention_mask" => Tensor::from_array(([1usize, length], vec![1i64; length]))
            .map_err(|e| format!("Failed to create mask tensor: {}", e))?,
        "image_features" => image_features,
        "video_features" => empty_features()?,
        "audio_features" => empty_features()?,
    ];
    let outputs = match options {
        Some(options) => session.run_with_options(inputs, options),
        None => session.run(inputs),
    }
    .map_err(|e| format!("Inference failed: {}", e))?;
    let (_, data) = outputs["sentence_embedding"]
        .try_extract_tensor::<f32>()
        .map_err(|e| format!("Failed to extract sentence embedding: {}", e))?;
    truncate_and_normalize(data)
}

fn truncate_and_normalize(native: &[f32]) -> Result<Vec<f32>, String> {
    if native.len() != NATIVE_DIM {
        return Err(format!(
            "Unexpected embedding size: got {}, expected {}",
            native.len(),
            NATIVE_DIM
        ));
    }
    if native.iter().any(|value| !value.is_finite()) {
        return Err("Embedding contains non-finite values".to_string());
    }
    let kept = &native[..EMBEDDING_DIM];
    let norm = kept.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm < 1e-12 {
        return Err("Embedding has no magnitude".to_string());
    }
    Ok(kept.iter().map(|x| x / norm).collect())
}

fn load_image_model(directory: &Path) -> Result<(), String> {
    let mut guard = IMAGE_MODEL
        .lock()
        .map_err(|e| format!("Lock error: {}", e))?;
    if guard.is_none() {
        let session = ort_runtime::session_builder()?
            .commit_from_file(directory.join(VISION_MODEL_FILE))
            .map_err(|e| format!("Failed to load image model: {}", e))?;
        *guard = Some(session);
    }
    Ok(())
}

fn load_text_model(directory: &Path) -> Result<(), String> {
    let mut guard = TEXT_MODEL
        .lock()
        .map_err(|e| format!("Lock error: {}", e))?;
    if guard.is_none() {
        let session = ort_runtime::session_builder()?
            .commit_from_file(directory.join(TEXT_MODEL_FILE))
            .map_err(|e| format!("Failed to load text model: {}", e))?;
        *guard = Some(session);
    }
    Ok(())
}

fn load_tokenizer(directory: &Path) -> Result<(), String> {
    // A read lock is shared with document tokenizing; the write lock would wait for it.
    if TOKENIZER
        .read()
        .map_err(|e| format!("Lock error: {}", e))?
        .is_some()
    {
        return Ok(());
    }
    let mut guard = TOKENIZER
        .write()
        .map_err(|e| format!("Lock error: {}", e))?;
    if guard.is_none() {
        let mut tokenizer = Tokenizer::from_file(directory.join(TOKENIZER_FILE))
            .map_err(|e| format!("Failed to load tokenizer: {}", e))?;
        tokenizer
            .with_truncation(None)
            .map_err(|error| format!("Failed to configure tokenizer: {error}"))?;
        *guard = Some(tokenizer);
    }
    Ok(())
}

struct ImagePatches {
    pixels: Vec<f32>,
    positions: Vec<i64>,
    soft_tokens: usize,
}

fn image_patches(image: &image::DynamicImage) -> ImagePatches {
    let max_patches = SOFT_TOKEN_BUDGET * PATCHES_PER_SOFT_TOKEN;
    let scale = ((max_patches * PATCH_SIDE * PATCH_SIDE) as f64
        / (image.width() as f64 * image.height() as f64))
        .sqrt();
    let snapped = |side: u32| ((side as f64 * scale / RESIZE_STEP).floor() as usize).max(1) * 48;
    let width = snapped(image.width());
    let height = snapped(image.height());
    let rgb = image
        .resize_exact(width as u32, height as u32, FilterType::CatmullRom)
        .to_rgb8();
    let columns = width / PATCH_SIDE;
    let rows = height / PATCH_SIDE;
    let mut pixels = vec![0f32; max_patches * PATCH_VALUES];
    let mut positions = vec![-1i64; max_patches * 2];
    for row in 0..rows {
        for column in 0..columns {
            let patch = row * columns + column;
            positions[patch * 2] = column as i64;
            positions[patch * 2 + 1] = row as i64;
            for y in 0..PATCH_SIDE {
                for x in 0..PATCH_SIDE {
                    let source = rgb.get_pixel(
                        (column * PATCH_SIDE + x) as u32,
                        (row * PATCH_SIDE + y) as u32,
                    );
                    for channel in 0..3 {
                        pixels[patch * PATCH_VALUES + (y * PATCH_SIDE + x) * 3 + channel] =
                            source[channel] as f32 / 255.0;
                    }
                }
            }
        }
    }
    ImagePatches {
        pixels,
        positions,
        soft_tokens: columns * rows / PATCHES_PER_SOFT_TOKEN,
    }
}

pub fn embedding_signal(
    memory_id: &str,
    embedding: Vec<f32>,
    modality: &str,
) -> Result<Signal, String> {
    if embedding.len() != EMBEDDING_DIM {
        return Err(format!(
            "{} produced {} values, expected {}",
            EMBEDDING_MODEL_KEY,
            embedding.len(),
            EMBEDDING_DIM
        ));
    }
    let dimension = embedding.len();
    let data = EmbeddingData {
        embedding,
        modality: modality.to_string(),
    };
    let data_json =
        serde_json::to_value(&data).map_err(|e| format!("Failed to serialize data: {}", e))?;
    Ok(Signal::new(
        memory_id.to_string(),
        SignalType::Embedding,
        EMBEDDING_MODEL_KEY.to_string(),
        data_json,
    )
    .with_version(MODEL_VERSION.to_string())
    .with_vector_metadata(EMBEDDING_MODEL_KEY, dimension))
}

pub fn cosine(left: &[f32], right: &[f32]) -> f32 {
    left.iter().zip(right).map(|(a, b)| a * b).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stop_between_batches_skips_every_remaining_model_call() {
        let stopped = std::sync::atomic::AtomicBool::new(false);
        let mut calls = 0;
        let result = embed_planned(
            vec![vec![vec![1], vec![2]], vec![vec![3]]],
            &|| stopped.load(std::sync::atomic::Ordering::SeqCst),
            |_| {
                calls += 1;
                stopped.store(true, std::sync::atomic::Ordering::SeqCst);
                Ok(vec![1.0; EMBEDDING_DIM])
            },
        );
        assert!(result.is_err());
        assert_eq!(calls, 1);
    }

    #[test]
    fn long_unicode_documents_keep_every_character_inside_model_limits() {
        let text = format!("{}FINISH", "日本語🙂 ".repeat(900));
        let mut ids = vec![1, 2];
        ids.extend(text.chars().map(u32::from));
        ids.push(3);
        let batches = bounded_token_batches(&ids, 2, 1).unwrap();
        assert!(batches.len() > 1);
        assert!(batches.iter().all(|batch| batch.len() <= MAX_TEXT_TOKENS));
        let reconstructed: String = batches
            .iter()
            .flat_map(|batch| &batch[2..batch.len() - 1])
            .map(|id| char::from_u32(*id as u32).unwrap())
            .collect();
        assert_eq!(reconstructed, text);
    }

    #[test]
    fn combined_vectors_keep_independent_source_contributions() {
        let mut page = vec![0.0; EMBEDDING_DIM];
        let mut phone = page.clone();
        let mut desktop = page.clone();
        page[0] = 1.0;
        phone[1] = 1.0;
        desktop[2] = 1.0;
        let combined = mean_embeddings(&[page, phone, desktop]).unwrap();
        for value in &combined[..3] {
            assert!((*value - 1.0 / 3.0_f32.sqrt()).abs() < 0.00001);
        }
        assert!(mean_embeddings(&[]).is_err());
        assert!(mean_embeddings(&[vec![f32::NAN; EMBEDDING_DIM]]).is_err());
    }

    #[test]
    fn a_square_image_fills_the_soft_token_budget_with_a_padded_patch_grid() {
        let patches = image_patches(&image::DynamicImage::new_rgb8(512, 512));

        assert_eq!(patches.pixels.len(), 2520 * PATCH_VALUES);
        assert_eq!(patches.soft_tokens, 256);
        assert_eq!(&patches.positions[..6], &[0, 0, 1, 0, 2, 0]);
        assert_eq!(&patches.positions[2304 * 2..2304 * 2 + 2], &[-1, -1]);
    }

    #[test]
    fn patch_pixels_are_row_major_rgb_scaled_to_the_unit_range() {
        let mut image = image::RgbImage::new(768, 768);
        image.put_pixel(0, 0, image::Rgb([255, 0, 51]));
        let patches = image_patches(&image::DynamicImage::ImageRgb8(image));

        assert!((patches.pixels[0] - 1.0).abs() < 0.2);
        assert!(patches
            .pixels
            .iter()
            .all(|value| (0.0..=1.0).contains(value)));
    }

    #[test]
    fn a_wide_image_keeps_its_shape_in_whole_patch_steps() {
        let patches = image_patches(&image::DynamicImage::new_rgb8(2000, 500));
        let used = patches.positions.chunks(2).filter(|p| p[0] >= 0).count();

        assert_eq!(used % PATCHES_PER_SOFT_TOKEN, 0);
        assert_eq!(patches.soft_tokens, used / PATCHES_PER_SOFT_TOKEN);
        let columns = patches.positions.chunks(2).map(|p| p[0]).max().unwrap() + 1;
        let rows = patches.positions.chunks(2).map(|p| p[1]).max().unwrap() + 1;
        assert!(columns > rows * 3);
    }

    #[test]
    fn the_embedding_keeps_the_first_dimensions_and_is_unit_length() {
        let mut native = vec![0.0; NATIVE_DIM];
        native[0] = 3.0;
        native[1] = 4.0;
        native[EMBEDDING_DIM] = 100.0;

        let embedding = truncate_and_normalize(&native).unwrap();

        assert_eq!(embedding.len(), EMBEDDING_DIM);
        assert!((embedding[0] - 0.6).abs() < 1e-6);
        assert!((embedding[1] - 0.8).abs() < 1e-6);
    }

    #[test]
    fn an_embedding_of_the_wrong_size_or_with_nan_is_rejected() {
        assert!(truncate_and_normalize(&[1.0; 12]).is_err());
        let mut native = vec![1.0; NATIVE_DIM];
        native[7] = f32::NAN;
        assert!(truncate_and_normalize(&native).is_err());
        assert!(truncate_and_normalize(&vec![0.0; NATIVE_DIM]).is_err());
    }

    #[test]
    fn long_text_is_cut_but_keeps_its_closing_token() {
        let mut ids = vec![5u32; 3000];
        *ids.last_mut().unwrap() = 1;

        let clamped = clamp_ids(&ids);

        assert_eq!(clamped.len(), MAX_TEXT_TOKENS);
        assert_eq!(*clamped.last().unwrap(), 1);
        assert_eq!(clamp_ids(&[2, 7, 1]), [2, 7, 1]);
    }

    #[test]
    fn queries_and_documents_use_the_prefixes_the_benchmark_used() {
        assert_eq!(TextRole::Query.prefix(), "task: search result | query: ");
        assert_eq!(TextRole::Document.prefix(), "title: none | text: ");
    }

    #[test]
    fn the_signal_carries_the_model_key_version_dimension_and_modality() {
        let signal = embedding_signal("m", vec![0.5; EMBEDDING_DIM], "text").unwrap();

        assert_eq!(signal.producer, EMBEDDING_MODEL_KEY);
        assert_eq!(signal.version.as_deref(), Some(MODEL_VERSION));
        assert_eq!(signal.model_id.as_deref(), Some(EMBEDDING_MODEL_KEY));
        assert_eq!(signal.dimension, Some(512));
        assert_eq!(signal.data["modality"], "text");
    }

    #[test]
    fn a_vector_of_the_wrong_length_is_not_turned_into_a_signal() {
        for length in [0, 2, EMBEDDING_DIM - 1, NATIVE_DIM] {
            let error = embedding_signal("m", vec![1.0; length], "text").unwrap_err();
            assert!(error.contains("expected 512"), "{error}");
        }
    }

    #[test]
    fn text_files_are_reported_present_only_when_the_graph_data_and_tokenizer_exist() {
        let dir = tempfile::tempdir().unwrap();
        let encoder = EmbeddingGemmaEncoder::new(dir.path().to_path_buf());
        assert!(!encoder.text_files_present());
        for name in [TEXT_MODEL_FILE, TEXT_MODEL_DATA_FILE, TOKENIZER_FILE] {
            std::fs::write(dir.path().join(name), b"x").unwrap();
        }
        assert!(encoder.text_files_present());
        assert!(!encoder.image_files_present());
    }
}
