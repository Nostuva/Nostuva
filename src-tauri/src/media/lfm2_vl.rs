use crate::media::{ort_runtime, VlmTag};
use image::{imageops::FilterType, DynamicImage};
use once_cell::sync::Lazy;
use ort::{
    memory::Allocator,
    session::{builder::GraphOptimizationLevel, Session, SessionInputValue, SessionInputs},
    value::Tensor,
};
use std::{borrow::Cow, path::PathBuf, sync::Mutex};
use tauri::{AppHandle, Manager};
use tauri_plugin_fs::FsExt;
use tokenizers::Tokenizer;

// ─── Constants ────────────────────────────────────────────────────────────────

const TILE_SIZE: u32 = 512;
const PATCH_SIZE: u32 = 16;
const PATCHES_PER_SIDE: usize = (TILE_SIZE / PATCH_SIZE) as usize; // 32
const PATCHES_PER_TILE: usize = PATCHES_PER_SIDE * PATCHES_PER_SIDE; // 1024
const PATCH_DIM: usize = (PATCH_SIZE * PATCH_SIZE * 3) as usize; // 768

const IMAGE_TOKEN_ID: i64 = 396;
const EOS_TOKEN_ID: i64 = 7;
const MIN_TILES: usize = 2;
const MAX_TILES: usize = 10;
const HIDDEN_DIM: usize = 2048;
const KV_HEADS: usize = 8;
const HEAD_DIM: usize = 64;

pub const MODEL_VERSION: &str = "lfm2p5-vl-v1.0";
const TOKENIZER_RESOURCE: &str = "models/LFM2p5-VL/tokenizer.json";

const STATE_MAP: &[(&str, &str)] = &[
    ("present_conv.0", "past_conv.0"),
    ("present_conv.1", "past_conv.1"),
    ("present.2.key", "past_key_values.2.key"),
    ("present.2.value", "past_key_values.2.value"),
    ("present_conv.3", "past_conv.3"),
    ("present_conv.4", "past_conv.4"),
    ("present.5.key", "past_key_values.5.key"),
    ("present.5.value", "past_key_values.5.value"),
    ("present_conv.6", "past_conv.6"),
    ("present_conv.7", "past_conv.7"),
    ("present.8.key", "past_key_values.8.key"),
    ("present.8.value", "past_key_values.8.value"),
    ("present_conv.9", "past_conv.9"),
    ("present.10.key", "past_key_values.10.key"),
    ("present.10.value", "past_key_values.10.value"),
    ("present_conv.11", "past_conv.11"),
    ("present.12.key", "past_key_values.12.key"),
    ("present.12.value", "past_key_values.12.value"),
    ("present_conv.13", "past_conv.13"),
    ("present.14.key", "past_key_values.14.key"),
    ("present.14.value", "past_key_values.14.value"),
    ("present_conv.15", "past_conv.15"),
];

// ─── Static sessions ──────────────────────────────────────────────────────────

static EMBED_IMAGES: Lazy<Mutex<Option<Session>>> = Lazy::new(|| Mutex::new(None));
static EMBED_TOKENS: Lazy<Mutex<Option<Session>>> = Lazy::new(|| Mutex::new(None));
static DECODER: Lazy<Mutex<Option<Session>>> = Lazy::new(|| Mutex::new(None));
static TOKENIZER: Lazy<Mutex<Option<Tokenizer>>> = Lazy::new(|| Mutex::new(None));

// ─── Public output type ───────────────────────────────────────────────────────

pub struct Lfm2VlOutput {
    pub caption: String,
    pub tags: Vec<VlmTag>,
}

// ─── Public struct ────────────────────────────────────────────────────────────

pub struct Lfm2Vl {
    embed_images_path: PathBuf,
    embed_tokens_path: PathBuf,
    decoder_path: PathBuf,
}

impl Lfm2Vl {
    pub fn new(
        embed_images_path: PathBuf,
        embed_tokens_path: PathBuf,
        decoder_path: PathBuf,
    ) -> Self {
        Self {
            embed_images_path,
            embed_tokens_path,
            decoder_path,
        }
    }

    /// Run caption and tag prompts in a single pass — image is encoded once.
    pub async fn run_all(&self, app: &AppHandle, image_path: &str) -> Result<Lfm2VlOutput, String> {
        ensure_tokenizer_loaded(app)?;
        let image_path = image_path.to_string();
        let embed_images_path = self.embed_images_path.clone();
        let embed_tokens_path = self.embed_tokens_path.clone();
        let decoder_path = self.decoder_path.clone();

        tauri::async_runtime::spawn_blocking(move || {
            run_all_blocking(
                embed_images_path,
                embed_tokens_path,
                decoder_path,
                image_path,
            )
        })
        .await
        .map_err(|e| format!("LFM2.5-VL task panicked: {}", e))?
    }
}

// ─── Session loading ──────────────────────────────────────────────────────────

fn ensure_embed_images_loaded(path: &PathBuf) -> Result<(), String> {
    let mut guard = EMBED_IMAGES
        .lock()
        .map_err(|e| format!("Lock error: {}", e))?;
    if guard.is_none() {
        let environment = ort_runtime::environment()?;
        let session = Session::builder(environment)
            .map_err(|e| format!("Failed to create session builder: {}", e))?
            .with_optimization_level(GraphOptimizationLevel::Level3)
            .map_err(|e| format!("Failed to set optimization level: {}", e))?
            .commit_from_file(path)
            .map_err(|e| format!("Failed to load embed_images model: {}", e))?;
        *guard = Some(session);
    }
    Ok(())
}

fn ensure_embed_tokens_loaded(path: &PathBuf) -> Result<(), String> {
    let mut guard = EMBED_TOKENS
        .lock()
        .map_err(|e| format!("Lock error: {}", e))?;
    if guard.is_none() {
        let environment = ort_runtime::environment()?;
        let session = Session::builder(environment)
            .map_err(|e| format!("Failed to create session builder: {}", e))?
            .with_optimization_level(GraphOptimizationLevel::Level3)
            .map_err(|e| format!("Failed to set optimization level: {}", e))?
            .commit_from_file(path)
            .map_err(|e| format!("Failed to load embed_tokens model: {}", e))?;
        *guard = Some(session);
    }
    Ok(())
}

fn ensure_decoder_loaded(path: &PathBuf) -> Result<(), String> {
    let mut guard = DECODER.lock().map_err(|e| format!("Lock error: {}", e))?;
    if guard.is_none() {
        let environment = ort_runtime::environment()?;
        let session = Session::builder(environment)
            .map_err(|e| format!("Failed to create session builder: {}", e))?
            .with_optimization_level(GraphOptimizationLevel::Level3)
            .map_err(|e| format!("Failed to set optimization level: {}", e))?
            .commit_from_file(path)
            .map_err(|e| format!("Failed to load decoder model: {}", e))?;
        *guard = Some(session);
    }
    Ok(())
}

fn ensure_tokenizer_loaded(app: &AppHandle) -> Result<(), String> {
    {
        let guard = TOKENIZER.lock().map_err(|e| format!("Lock error: {}", e))?;
        if guard.is_some() {
            return Ok(());
        }
    }
    let path = app
        .path()
        .resolve(TOKENIZER_RESOURCE, tauri::path::BaseDirectory::Resource)
        .map_err(|e| format!("Failed to resolve LFM2.5-VL tokenizer: {}", e))?;
    let bytes = app
        .fs()
        .read(path)
        .map_err(|e| format!("Failed to read LFM2.5-VL tokenizer: {}", e))?;
    let tokenizer = Tokenizer::from_bytes(&bytes)
        .map_err(|e| format!("Failed to parse LFM2.5-VL tokenizer: {}", e))?;
    *TOKENIZER.lock().map_err(|e| format!("Lock error: {}", e))? = Some(tokenizer);
    Ok(())
}

// ─── Image preprocessing ──────────────────────────────────────────────────────

fn compute_tile_grid(width: u32, height: u32) -> (u32, u32) {
    let aspect = width as f64 / height.max(1) as f64;
    let mut best = (1u32, 2u32);
    let mut best_score = f64::MAX;

    for total in MIN_TILES..=MAX_TILES {
        for rows in 1..=(total as u32) {
            let total = total as u32;
            if total % rows != 0 {
                continue;
            }
            let cols = total / rows;
            let diff = (cols as f64 / rows as f64 - aspect).abs();
            if diff < best_score {
                best_score = diff;
                best = (rows, cols);
            }
        }
    }
    best
}

fn extract_tile_patches(tile: &DynamicImage) -> Vec<f32> {
    let rgb = tile.to_rgb8();
    let mut patches = Vec::with_capacity(PATCHES_PER_TILE * PATCH_DIM);

    for py in 0..PATCHES_PER_SIDE {
        for px in 0..PATCHES_PER_SIDE {
            let ox = (px * PATCH_SIZE as usize) as u32;
            let oy = (py * PATCH_SIZE as usize) as u32;
            for y in oy..(oy + PATCH_SIZE) {
                for x in ox..(ox + PATCH_SIZE) {
                    let p = rgb.get_pixel(x, y);
                    for c in 0..3 {
                        let norm = (p[c] as f32 / 255.0 - 0.5) / 0.5;
                        patches.push(norm);
                    }
                }
            }
        }
    }
    patches
}

/// Returns `(pixel_values, num_tiles)`.
///
/// Layout: content tiles row-major (`rows × cols`), then thumbnail row (`cols` tiles wide).
/// Tiles must be encoded one at a time — the vision encoder's self-attention is O(patches²).
fn preprocess(img: &DynamicImage) -> (Vec<f32>, usize) {
    let (w, h) = (img.width(), img.height());
    let (rows, cols) = compute_tile_grid(w, h);
    // Thumbnail row fills the full canvas width → `cols` tiles
    let num_tiles = ((rows + 1) * cols) as usize;

    let resized = img.resize_exact(cols * TILE_SIZE, rows * TILE_SIZE, FilterType::Lanczos3);
    let thumbnail_row = img.resize_exact(cols * TILE_SIZE, TILE_SIZE, FilterType::Lanczos3);

    let mut pixel_values: Vec<f32> = Vec::with_capacity(num_tiles * PATCHES_PER_TILE * PATCH_DIM);

    // Content tiles (row-major)
    for r in 0..rows {
        for c in 0..cols {
            let tile = resized.crop_imm(c * TILE_SIZE, r * TILE_SIZE, TILE_SIZE, TILE_SIZE);
            pixel_values.extend(extract_tile_patches(&tile));
        }
    }
    // Thumbnail tiles (left-to-right)
    for c in 0..cols {
        let tile = thumbnail_row.crop_imm(c * TILE_SIZE, 0, TILE_SIZE, TILE_SIZE);
        pixel_values.extend(extract_tile_patches(&tile));
    }

    (pixel_values, num_tiles)
}

// ─── Tensor helpers ───────────────────────────────────────────────────────────

fn f32_tensor(shape: &[i64], data: Vec<f32>) -> Result<SessionInputValue<'static>, String> {
    let numel: usize = shape.iter().map(|&d| d.max(0) as usize).product();
    let t = if numel == 0 {
        // Zero-element tensors (empty KV cache [1,8,0,64]) can't be created from data
        let allocator = Allocator::default();
        Tensor::<f32>::new(&allocator, shape.to_vec())
            .map_err(|e| format!("Failed to create empty f32 tensor: {}", e))?
    } else {
        Tensor::<f32>::from_array((shape, data.into_boxed_slice()))
            .map_err(|e| format!("Failed to create f32 tensor: {}", e))?
    };
    Ok(t.upcast().into())
}

fn i64_tensor(shape: &[i64], data: Vec<i64>) -> Result<SessionInputValue<'static>, String> {
    let t = Tensor::<i64>::from_array((shape, data.into_boxed_slice()))
        .map_err(|e| format!("Failed to create i64 tensor: {}", e))?;
    Ok(t.upcast().into())
}

fn named(
    name: &str,
    val: SessionInputValue<'static>,
) -> (Cow<'static, str>, SessionInputValue<'static>) {
    (Cow::Owned(name.to_string()), val)
}

// ─── Session runners ──────────────────────────────────────────────────────────

/// Encode one 512×512 tile — avoids O(all_patches²) attention OOM.
/// Returns the projected features for this tile: [tokens_per_tile × HIDDEN_DIM] flat.
fn run_embed_images_tile(session: &mut Session, tile_patches: &[f32]) -> Result<Vec<f32>, String> {
    let inputs: Vec<(Cow<str>, SessionInputValue)> = vec![
        named(
            "pixel_values",
            f32_tensor(
                &[1, PATCHES_PER_TILE as i64, PATCH_DIM as i64],
                tile_patches.to_vec(),
            )?,
        ),
        named(
            "pixel_attention_mask",
            i64_tensor(&[1, PATCHES_PER_TILE as i64], vec![1i64; PATCHES_PER_TILE])?,
        ),
        // Single-tile canvas: spatial shape is always [32, 32]
        named(
            "spatial_shapes",
            i64_tensor(
                &[1, 2],
                vec![PATCHES_PER_SIDE as i64, PATCHES_PER_SIDE as i64],
            )?,
        ),
    ];

    let outputs = session
        .run(SessionInputs::<'_, '_, 0>::ValueMap(inputs))
        .map_err(|e| format!("embed_images tile run failed: {}", e))?;

    let (_shape, data) = outputs["image_features"]
        .try_extract_tensor::<f32>()
        .map_err(|e| format!("Failed to extract image_features: {}", e))?;

    Ok(data.to_vec())
}

/// Encode all tiles one at a time and concatenate.
/// Per-call attention complexity is O(1024²) ≈ 35 MB regardless of tile count.
fn run_embed_images(
    session: &mut Session,
    pixel_values: &[f32],
    num_tiles: usize,
) -> Result<Vec<f32>, String> {
    let tile_size = PATCHES_PER_TILE * PATCH_DIM;
    let mut all_features: Vec<f32> = Vec::new();
    for t in 0..num_tiles {
        let tile_patches = &pixel_values[t * tile_size..(t + 1) * tile_size];
        let feats = run_embed_images_tile(session, tile_patches)?;
        all_features.extend(feats);
    }
    Ok(all_features)
}

fn run_embed_tokens(session: &mut Session, token_ids: &[i64]) -> Result<Vec<f32>, String> {
    let seq_len = token_ids.len() as i64;
    let inputs: Vec<(Cow<str>, SessionInputValue)> = vec![named(
        "input_ids",
        i64_tensor(&[1, seq_len], token_ids.to_vec())?,
    )];

    let outputs = session
        .run(SessionInputs::<'_, '_, 0>::ValueMap(inputs))
        .map_err(|e| format!("embed_tokens run failed: {}", e))?;

    let (_shape, data) = outputs["inputs_embeds"]
        .try_extract_tensor::<f32>()
        .map_err(|e| format!("Failed to extract inputs_embeds: {}", e))?;

    Ok(data.to_vec())
}

// ─── KV cache ────────────────────────────────────────────────────────────────

struct KvCache {
    /// (past_input_name, flat_data, shape)
    states: Vec<(String, Vec<f32>, Vec<i64>)>,
}

impl KvCache {
    fn new_empty() -> Self {
        let conv_layers = [0usize, 1, 3, 4, 6, 7, 9, 11, 13, 15];
        let attn_layers = [2usize, 5, 8, 10, 12, 14];
        let mut states = Vec::new();

        for &l in &conv_layers {
            states.push((
                format!("past_conv.{l}"),
                vec![0.0f32; HIDDEN_DIM * 3],
                vec![1i64, HIDDEN_DIM as i64, 3],
            ));
        }
        for &l in &attn_layers {
            for suffix in ["key", "value"] {
                states.push((
                    format!("past_key_values.{l}.{suffix}"),
                    vec![],
                    vec![1i64, KV_HEADS as i64, 0, HEAD_DIM as i64],
                ));
            }
        }
        Self { states }
    }

    fn update_from_outputs(
        &mut self,
        outputs: &ort::session::SessionOutputs,
    ) -> Result<(), String> {
        for (present_name, past_name) in STATE_MAP {
            let (shape, data) = outputs[*present_name]
                .try_extract_tensor::<f32>()
                .map_err(|e| format!("Failed to extract {}: {}", present_name, e))?;

            let shape_vec: Vec<i64> = shape.iter().copied().collect();
            let data_vec = data.to_vec();

            let entry = self
                .states
                .iter_mut()
                .find(|(name, _, _)| name == past_name)
                .ok_or_else(|| format!("State {} not found in KV cache", past_name))?;

            entry.1 = data_vec;
            entry.2 = shape_vec;
        }
        Ok(())
    }

    fn as_session_inputs(&self) -> Result<Vec<(Cow<'_, str>, SessionInputValue<'static>)>, String> {
        let mut v = Vec::new();
        for (name, data, shape) in &self.states {
            v.push(named(name, f32_tensor(shape, data.clone())?));
        }
        Ok(v)
    }
}

fn argmax(logits: &[f32]) -> usize {
    logits
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.partial_cmp(b.1).unwrap())
        .map(|(i, _)| i)
        .unwrap_or(0)
}

// ─── Full generate ────────────────────────────────────────────────────────────

fn generate(
    embed_tokens_sess: &mut Session,
    decoder_sess: &mut Session,
    tokenizer: &Tokenizer,
    image_features: &[f32], // [num_image_tokens × HIDDEN_DIM] flat
    prompt: &str,
    max_tokens: usize,
) -> Result<String, String> {
    // num_image_tokens derived from actual output, not preprocessing formula
    let num_image_tokens = image_features.len() / HIDDEN_DIM;

    // Tokenize prefix and suffix around the image placeholder
    let before = "<|startoftext|><|im_start|>user\n".to_string();
    let after = format!("{prompt}<|im_end|>\n<|im_start|>assistant\n");

    let before_enc = tokenizer
        .encode(before.as_str(), false)
        .map_err(|e| format!("Tokenize error: {}", e))?;
    let after_enc = tokenizer
        .encode(after.as_str(), false)
        .map_err(|e| format!("Tokenize error: {}", e))?;

    let mut token_ids: Vec<i64> = Vec::new();
    token_ids.extend(before_enc.get_ids().iter().map(|&x| x as i64));
    let image_token_pos = token_ids.len();
    token_ids.push(IMAGE_TOKEN_ID);
    token_ids.extend(after_enc.get_ids().iter().map(|&x| x as i64));

    // Embed all tokens
    let text_embeds = run_embed_tokens(embed_tokens_sess, &token_ids)?;

    // Interleave image features at the image token position
    let text_seq_len = token_ids.len();
    let combined_seq_len = text_seq_len - 1 + num_image_tokens;
    let mut combined = vec![0.0f32; combined_seq_len * HIDDEN_DIM];

    let before_size = image_token_pos * HIDDEN_DIM;
    combined[..before_size].copy_from_slice(&text_embeds[..before_size]);

    let img_size = num_image_tokens * HIDDEN_DIM;
    let img_start = before_size;
    combined[img_start..img_start + img_size].copy_from_slice(image_features);

    let text_after_start = (image_token_pos + 1) * HIDDEN_DIM;
    let text_after_end = text_seq_len * HIDDEN_DIM;
    let combined_after_start = img_start + img_size;
    if text_after_start < text_after_end {
        combined[combined_after_start..]
            .copy_from_slice(&text_embeds[text_after_start..text_after_end]);
    }

    // Prefill
    let mut cache = KvCache::new_empty();
    let mut generated: Vec<i64> = Vec::new();

    let attn_ones = vec![1i64; combined_seq_len];
    let mut inputs: Vec<(Cow<str>, SessionInputValue<'static>)> = vec![
        named(
            "inputs_embeds",
            f32_tensor(&[1, combined_seq_len as i64, HIDDEN_DIM as i64], combined)?,
        ),
        named(
            "attention_mask",
            i64_tensor(&[1, combined_seq_len as i64], attn_ones)?,
        ),
    ];
    inputs.extend(cache.as_session_inputs()?);

    let outputs = decoder_sess
        .run(SessionInputs::<'_, '_, 0>::ValueMap(inputs))
        .map_err(|e| format!("Decoder prefill failed: {}", e))?;

    let (logits_shape, logits_data) = outputs["logits"]
        .try_extract_tensor::<f32>()
        .map_err(|e| format!("Failed to extract prefill logits: {}", e))?;

    let vocab_size = logits_shape[2] as usize;
    let seq_len_out = logits_shape[1] as usize;
    let last_logits = &logits_data[(seq_len_out - 1) * vocab_size..seq_len_out * vocab_size];
    let first_token = argmax(last_logits) as i64;
    generated.push(first_token);

    cache.update_from_outputs(&outputs)?;
    drop(outputs);

    let mut total_seq_len = combined_seq_len + 1;

    // Decode loop
    for step in 0..max_tokens {
        let last_token = *generated.last().unwrap();
        if last_token == EOS_TOKEN_ID {
            log::debug!("LFM2.5-VL EOS at decode step {}", step);
            break;
        }
        if generated.len() >= max_tokens {
            break;
        }

        let tok_embed = run_embed_tokens(embed_tokens_sess, &[last_token])?;

        let attn = vec![1i64; total_seq_len];
        let mut inputs: Vec<(Cow<str>, SessionInputValue<'static>)> = vec![
            named(
                "inputs_embeds",
                f32_tensor(&[1, 1, HIDDEN_DIM as i64], tok_embed)?,
            ),
            named(
                "attention_mask",
                i64_tensor(&[1, total_seq_len as i64], attn)?,
            ),
        ];
        inputs.extend(cache.as_session_inputs()?);

        let outputs = decoder_sess
            .run(SessionInputs::<'_, '_, 0>::ValueMap(inputs))
            .map_err(|e| format!("Decoder step {} failed: {}", step, e))?;

        let (_ls, ld) = outputs["logits"]
            .try_extract_tensor::<f32>()
            .map_err(|e| format!("Failed to extract logits at step {}: {}", step, e))?;

        let next_token = argmax(&ld[..vocab_size]) as i64;
        generated.push(next_token);

        cache.update_from_outputs(&outputs)?;
        drop(outputs);

        total_seq_len += 1;
    }

    let ids: Vec<u32> = generated
        .iter()
        .filter(|&&t| t != EOS_TOKEN_ID)
        .map(|&t| t as u32)
        .collect();

    tokenizer
        .decode(&ids, true)
        .map_err(|e| format!("Token decode error: {}", e))
}

// ─── Blocking implementations ─────────────────────────────────────────────────

fn run_all_blocking(
    embed_images_path: PathBuf,
    embed_tokens_path: PathBuf,
    decoder_path: PathBuf,
    image_path: String,
) -> Result<Lfm2VlOutput, String> {
    log::debug!("LFM2.5-VL: loading sessions");
    ensure_embed_images_loaded(&embed_images_path)?;
    ensure_embed_tokens_loaded(&embed_tokens_path)?;
    ensure_decoder_loaded(&decoder_path)?;

    log::debug!("LFM2.5-VL: preprocessing {}", image_path);
    let img = super::display::open_for_analysis(std::path::Path::new(&image_path))
        .map_err(|e| format!("Failed to open image: {}", e))?;
    let (pixel_values, num_tiles) = preprocess(&img);
    log::debug!("LFM2.5-VL: {} tiles", num_tiles);

    // Encode image — hold embed_images lock only for this block, then release
    let image_features = {
        let mut guard = EMBED_IMAGES
            .lock()
            .map_err(|e| format!("Lock error: {}", e))?;
        let sess = guard.as_mut().ok_or("embed_images session not loaded")?;
        run_embed_images(sess, &pixel_values, num_tiles)?
    };
    log::debug!(
        "LFM2.5-VL: {} image tokens",
        image_features.len() / HIDDEN_DIM
    );

    // Acquire remaining sessions and run all three prompts
    let mut et_guard = EMBED_TOKENS
        .lock()
        .map_err(|e| format!("Lock error: {}", e))?;
    let et_sess = et_guard.as_mut().ok_or("embed_tokens session not loaded")?;

    let mut dec_guard = DECODER.lock().map_err(|e| format!("Lock error: {}", e))?;
    let dec_sess = dec_guard.as_mut().ok_or("decoder session not loaded")?;

    let tok_guard = TOKENIZER.lock().map_err(|e| format!("Lock error: {}", e))?;
    let tokenizer = tok_guard.as_ref().ok_or("tokenizer not loaded")?;

    log::debug!("LFM2.5-VL: generating caption");
    let caption = generate(
        et_sess,
        dec_sess,
        tokenizer,
        &image_features,
        "Describe this image in detail.",
        200,
    )?;

    log::debug!("LFM2.5-VL: generating tags");
    let tags_text = generate(
        et_sess,
        dec_sess,
        tokenizer,
        &image_features,
        "List the main subjects, objects, colors, and themes as a comma-separated list of short tags.",
        100,
    )?;

    let tags = parse_tags(&tags_text);
    log::debug!("LFM2.5-VL: done ({} tags)", tags.len());

    Ok(Lfm2VlOutput { caption, tags })
}

// ─── Tag parsing ──────────────────────────────────────────────────────────────

fn parse_tags(text: &str) -> Vec<VlmTag> {
    text.split(',')
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| VlmTag {
            name: s.to_string(),
            category: "auto".to_string(),
            confidence: 1.0,
        })
        .collect()
}
