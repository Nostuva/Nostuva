use crate::media::VlmTag;
use crate::structs::settings::CloudModel;
use crate::tags::normalize_tag_key;
use base64::Engine;
use image::codecs::jpeg::JpegEncoder;
use reqwest::header::{HeaderMap, AUTHORIZATION, CONTENT_TYPE};
use serde::Deserialize;
use std::collections::HashSet;
use std::time::Duration;

const OPENROUTER_URL: &str = "https://openrouter.ai/api/v1/chat/completions";
const MAX_TAGS: usize = 20;
/// A short note or a one-line PDF may honestly have only a tag or two; none at all means a broken answer.
const MIN_TAGS: usize = 1;
const MAX_DESCRIPTION_CHARS: usize = 300;
/// Tags are short labels; anything longer could carry a transcript or a copied passage, so it is dropped.
const MAX_TAG_CHARS: usize = 48;
const MAX_TAG_WORDS: usize = 4;
/// Room for 20 tags and two sentences after a reasoning model's thinking (which counts here); bounds a runaway answer.
const MAX_ANSWER_TOKENS: u32 = 4000;
/// Keeps a request inside Gemini's 20 MB inline limit (about 20 minutes).
const MAX_AUDIO_BYTES: u64 = 10 * 1024 * 1024;
const MAX_IMAGE_SIDE: u32 = 1568;
/// About 5,000 tokens: enough to say what a note or page is about, and it bounds the cost.
const MAX_TEXT_CHARS: usize = 20_000;
/// Larger files are refused before upload; OpenRouter's request limit is in this range too.
const MAX_FILE_BYTES: u64 = 20 * 1024 * 1024;
const DEFAULT_RATE_PAUSE: Duration = Duration::from_secs(60);
const UNREACHABLE_PAUSE: Duration = Duration::from_secs(5 * 60);
const LONGEST_RATE_PAUSE: Duration = Duration::from_secs(24 * 60 * 60);
const SETTINGS_PLACE: &str = "Settings → Analysis";

#[derive(Debug, Deserialize)]
struct OpenRouterResponse {
    choices: Vec<OpenRouterChoice>,
}

#[derive(Debug, Deserialize)]
struct OpenRouterChoice {
    message: OpenRouterMessage,
    #[serde(default)]
    finish_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
struct OpenRouterMessage {
    content: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ModelAnswer {
    tags: Vec<VlmTag>,
    #[serde(default)]
    description: String,
}

#[derive(Debug)]
pub struct CloudAnalysis {
    pub tags: Vec<VlmTag>,
    pub description: String,
}

/// Why a cloud request didn't produce an analysis.
#[derive(Debug, PartialEq)]
pub enum CloudFailure {
    /// Every cloud job would fail the same way: wait `retry_after`, or until settings change when `None`.
    Pause {
        message: String,
        retry_after: Option<Duration>,
    },
    Fail(String),
    /// Refused before anything was sent (too large, wrong type): only this job fails, and it cost nothing.
    Refused(String),
    /// OpenRouter answered 502 or 503: probably not processed, but it may have been, so retries are counted.
    Unavailable,
}

pub struct CloudRequest<'a> {
    pub api_key: &'a str,
    pub model: &'a CloudModel,
    pub allow_data_collection: bool,
}

/// What one memory sends: nothing else from it leaves the device.
#[derive(Debug, Clone)]
pub enum CloudInput {
    Image { path: String },
    Note { text: String },
    Link { address: String, title: String, text: String },
    /// `ocr` reads it with Mistral OCR (billed per page) instead of the free converter.
    Pdf { path: String, ocr: bool },
    /// A recording, sent in its own format; only tags and a description come back.
    Audio { path: String, mime_type: String },
    /// JPEG stills captured from a video by the WebView; the video file itself is never sent.
    Frames { jpegs: Vec<Vec<u8>> },
}

impl CloudInput {
    /// A hash of what a note or link sends; files are sent once and need none.
    pub fn fingerprint(&self) -> Option<String> {
        use sha2::{Digest, Sha256};
        let text = match self {
            CloudInput::Note { text } => text.clone(),
            CloudInput::Link { address, title, text } => format!("{address}\n{title}\n{text}"),
            _ => return None,
        };
        Some(hex::encode(Sha256::digest(clip(&text).as_bytes())))
    }

    fn content(&self) -> Result<Vec<serde_json::Value>, String> {
        Ok(match self {
            CloudInput::Image { path } => vec![
                serde_json::json!({ "type": "text", "text": "Tag and describe this image." }),
                serde_json::json!({ "type": "image_url", "image_url": { "url": encode_image_as_data_url(path)? } }),
            ],
            CloudInput::Note { text } => vec![text_part(format!(
                "Tag and describe this note.\n\n{}",
                clip(text)
            ))],
            CloudInput::Link { address, title, text } => vec![text_part(format!(
                "Tag and describe this saved web page.\n\nAddress: {address}\nTitle: {title}\n\n{}",
                clip(text)
            ))],
            CloudInput::Audio { path, mime_type } => {
                let format = audio_format(mime_type)
                    .ok_or_else(|| format!("Cloud AI can't send {mime_type} recordings."))?;
                let bytes = read_audio(path, format)?;
                vec![
                    text_part("Tag and describe this recording. Do not transcribe it.".into()),
                    serde_json::json!({ "type": "input_audio", "input_audio": {
                        "data": base64::engine::general_purpose::STANDARD.encode(bytes),
                        "format": super::audio_strip::sent_format(format),
                    } }),
                ]
            }
            CloudInput::Frames { jpegs } => {
                let mut parts = vec![text_part(
                    "Tag and describe this video from these still frames, taken in order through it.".into(),
                )];
                for jpeg in jpegs {
                    let url = data_url("image/jpeg", jpeg);
                    parts.push(serde_json::json!({ "type": "image_url", "image_url": { "url": url } }));
                }
                parts
            }
            CloudInput::Pdf { path, .. } => vec![
                text_part("Tag and describe this PDF document.".into()),
                serde_json::json!({ "type": "file", "file": {
                    "filename": "document.pdf",
                    "file_data": data_url("application/pdf", &read_file(path, Some(b"%PDF-"))?),
                } }),
            ],
        })
    }

    /// OpenRouter plugins the input needs: a PDF names its converter so a paid engine is never picked by default.
    fn plugins(&self) -> Option<serde_json::Value> {
        match self {
            CloudInput::Pdf { ocr, .. } => Some(serde_json::json!([{
                "id": "file-parser",
                "pdf": { "engine": if *ocr { "mistral-ocr" } else { "cloudflare-ai" } }
            }])),
            _ => None,
        }
    }
}

/// OpenRouter's `input_audio` format name for a stored recording (`audio/ogg; codecs=opus` counts as Ogg).
fn audio_format(mime_type: &str) -> Option<&'static str> {
    let essence = mime_type.split(';').next().unwrap_or_default().trim().to_ascii_lowercase();
    Some(match essence.as_str() {
        "audio/ogg" | "audio/opus" | "audio/vorbis" => "ogg",
        "audio/mpeg" | "audio/mp3" => "mp3",
        "audio/wav" | "audio/x-wav" | "audio/wave" | "audio/vnd.wave" => "wav",
        "audio/mp4" | "audio/x-m4a" | "audio/m4a" => "m4a",
        "audio/aac" | "audio/x-aac" => "aac",
        "audio/flac" | "audio/x-flac" => "flac",
        "audio/aiff" | "audio/x-aiff" => "aiff",
        _ => return None,
    })
}

/// Reads a recording and returns the copy to send: too long is refused, and the copy is rebuilt from the
/// sound alone (`audio_strip`), leaving out tags, cover art, location and device. The stored file is never changed.
fn read_audio(path: &str, format: &str) -> Result<Vec<u8>, String> {
    super::audio_strip::check(format)?;
    if std::fs::metadata(path).map_err(|e| format!("Failed to read the file: {e}"))?.len() > MAX_AUDIO_BYTES {
        return Err(format!(
            "The recording is over {} MB (about 20 minutes), the most cloud AI sends.",
            MAX_AUDIO_BYTES / (1024 * 1024)
        ));
    }
    super::audio_strip::strip(format, &read_file(path, None)?)
}

/// Reads a file to send, refusing one over the size limit or, when `magic` is given, one that doesn't start with it.
fn read_file(path: &str, magic: Option<&[u8]>) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let file = std::fs::File::open(path).map_err(|e| format!("Failed to read the file: {e}"))?;
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Failed to read the file: {e}"))?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(format!(
            "The file is over {} MB, the most cloud AI sends.",
            MAX_FILE_BYTES / (1024 * 1024)
        ));
    }
    // A PDF may carry a few bytes before `%PDF-` (the spec allows the first 1,024); other magics sit at byte 0.
    let found = |magic: &[u8]| {
        let window = if magic == b"%PDF-" { &bytes[..bytes.len().min(1024)] } else { &bytes[..bytes.len().min(magic.len())] };
        window.windows(magic.len()).any(|candidate| candidate == magic)
    };
    if magic.is_some_and(|magic| !found(magic)) {
        return Err("The file isn't the type its name says, so it wasn't sent.".into());
    }
    Ok(bytes)
}

fn data_url(mime_type: &str, bytes: &[u8]) -> String {
    let mut url = format!("data:{mime_type};base64,");
    base64::engine::general_purpose::STANDARD.encode_string(bytes, &mut url);
    url
}

fn text_part(text: String) -> serde_json::Value {
    serde_json::json!({ "type": "text", "text": text })
}

fn clip(text: &str) -> String {
    text.chars().take(MAX_TEXT_CHARS).collect()
}

pub async fn analyse(
    request: CloudRequest<'_>,
    input: CloudInput,
) -> Result<CloudAnalysis, CloudFailure> {
    if request.api_key.trim().is_empty() {
        return Err(pause_until_changed(format!(
            "Cloud AI is paused: no OpenRouter key is saved. Add one in {SETTINGS_PLACE}."
        )));
    }
    let plugins = input.plugins();
    // Reading and encoding a file of up to 20 MB stays off the async workers.
    let content = tauri::async_runtime::spawn_blocking(move || input.content())
        .await
        .map_err(|e| CloudFailure::Refused(format!("Failed to prepare the request: {e}")))?
        .map_err(CloudFailure::Refused)?;
    let mut body = build_request_body(request.model, request.allow_data_collection, content);
    if let Some(plugins) = plugins {
        body["plugins"] = plugins;
    }
    let body = serde_json::to_vec(&body)
        .map_err(|e| CloudFailure::Fail(format!("Failed to encode the request: {e}")))?;

    let client = crate::network::http::client_builder()
        .timeout(Duration::from_secs(90))
        // A stalled connection (no network, or Android blocking a background app) then counts as never sent.
        .connect_timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| CloudFailure::Fail(format!("Failed to create HTTP client: {}", e)))?;

    let response = client
        .post(OPENROUTER_URL)
        .header(AUTHORIZATION, format!("Bearer {}", request.api_key))
        .header(CONTENT_TYPE, "application/json")
        .body(body)
        .send()
        .await
        .map_err(send_failure)?;

    let status = response.status().as_u16();
    let reset = rate_limit_reset(response.headers());
    let text = response.text().await.map_err(|e| {
        CloudFailure::Fail(format!("Failed to read OpenRouter response body: {}", e))
    })?;
    if !(200..300).contains(&status) {
        return Err(classify_failure(status, &text, &request.model.id, reset));
    }
    parse_answer(&text).map_err(CloudFailure::Fail)
}

/// Only a request that never reached OpenRouter is retried: once delivered it may be billed (Mistral OCR
/// by the page), so a timeout fails its one job instead of looping.
fn send_failure(error: reqwest::Error) -> CloudFailure {
    if error.is_connect() {
        unreachable_pause()
    } else {
        CloudFailure::Fail(format!("OpenRouter request failed: {error}"))
    }
}

/// No connection or OpenRouter unavailable: every job would fail the same way, so wait and retry.
pub fn unreachable_pause() -> CloudFailure {
    CloudFailure::Pause {
        message: "Cloud AI is paused: OpenRouter can't be reached right now. It tries again in a few minutes.".into(),
        retry_after: Some(UNREACHABLE_PAUSE),
    }
}

fn pause_until_changed(message: String) -> CloudFailure {
    CloudFailure::Pause {
        message,
        retry_after: None,
    }
}

/// Seconds until OpenRouter's limit resets, from `X-RateLimit-Reset` (ms since epoch) or `Retry-After`.
fn rate_limit_reset(headers: &HeaderMap) -> Option<Duration> {
    let header = |name: &str| {
        headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.trim().parse::<u64>().ok())
    };
    if let Some(reset_ms) = header("x-ratelimit-reset") {
        let now_ms = chrono::Utc::now().timestamp_millis().max(0) as u64;
        return Some(Duration::from_millis(reset_ms.saturating_sub(now_ms)));
    }
    header("retry-after").map(Duration::from_secs)
}

pub fn classify_failure(
    status: u16,
    body: &str,
    model_id: &str,
    reset: Option<Duration>,
) -> CloudFailure {
    let lower = body.to_lowercase();
    match status {
        429 => {
            let daily = lower.contains("per-day") || lower.contains("per day");
            let message = if daily {
                "Cloud AI is paused: today's free requests on OpenRouter are used up. It resumes on its own when the limit resets."
                    .to_string()
            } else {
                format!("Cloud AI is paused: {model_id} is rate-limited on OpenRouter right now. It resumes on its own.")
            };
            CloudFailure::Pause {
                message,
                retry_after: Some(
                    reset
                        .unwrap_or(DEFAULT_RATE_PAUSE)
                        .clamp(Duration::from_secs(5), LONGEST_RATE_PAUSE),
                ),
            }
        }
        401 => pause_until_changed(format!(
            "Cloud AI is paused: OpenRouter didn't accept the API key. Enter a new key in {SETTINGS_PLACE}."
        )),
        402 => CloudFailure::Pause {
            message: format!(
                "Cloud AI is paused: the OpenRouter account is out of credits. Add credits on openrouter.ai, or choose a free model in {SETTINGS_PLACE}."
            ),
            retry_after: Some(Duration::from_secs(60 * 60)),
        },
        _ if lower.contains("free model training") || lower.contains("free-model-training") => {
            CloudFailure::Pause {
                message: format!(
                    "Cloud AI is paused: {model_id} is free, and its provider may train on what you send. Turn on “Allow providers that may keep data” in {SETTINGS_PLACE}. If it's already on, allow free model training at openrouter.ai/settings/privacy, or choose another model."
                ),
                // The account setting on openrouter.ai is invisible to Nostuva, so try again later.
                retry_after: Some(Duration::from_secs(15 * 60)),
            }
        }
        _ if lower.contains("data policy") => pause_until_changed(format!(
            "Cloud AI is paused: no provider for {model_id} meets your data policy. Turn on “Allow providers that may keep data” in {SETTINGS_PLACE}, or choose another model."
        )),
        _ if lower.contains("not a valid model id")
            || lower.contains("no longer available")
            || (status == 404 && lower.contains("no endpoints found for")) =>
        {
            pause_until_changed(format!(
                "Cloud AI is paused: {model_id} is no longer available on OpenRouter. Choose another model in {SETTINGS_PLACE}."
            ))
        }
        400 if lower.contains("format") && (lower.contains("audio") || lower.contains("ogg")) => pause_until_changed(format!(
            "Cloud AI is paused: {model_id} can't read this recording's format. Voice recordings are Ogg files, which Google Gemini models read. Choose another model for Voice in {SETTINGS_PLACE}."
        )),
        _ if lower.contains("can handle the requested parameters") => pause_until_changed(format!(
            "Cloud AI is paused: no provider for {model_id} can return answers in the form Nostuva needs. Choose another model in {SETTINGS_PLACE}."
        )),
        502 | 503 => CloudFailure::Unavailable,
        _ => CloudFailure::Fail(format!("OpenRouter returned status {status}: {body}")),
    }
}

fn parse_answer(text: &str) -> Result<CloudAnalysis, String> {
    let completion: OpenRouterResponse = serde_json::from_str(text)
        .map_err(|e| format!("Failed to parse OpenRouter response JSON: {}", e))?;
    let choice = completion
        .choices
        .first()
        .ok_or_else(|| "OpenRouter response missing choices[0]".to_string())?;
    if matches!(choice.finish_reason.as_deref(), Some("length" | "content_filter")) {
        return Err("The model's answer was cut short, so nothing was stored.".to_string());
    }
    let content = choice
        .message
        .content
        .as_ref()
        .ok_or_else(|| "OpenRouter response missing choices[0].message.content".to_string())?;
    let parsed: ModelAnswer = serde_json::from_str(strip_code_fence(content))
        .map_err(|e| format!("Failed to parse structured tags JSON from model: {}", e))?;

    let returned = parsed.tags.len();
    let mut tags = sanitize_tags(parsed.tags);
    tags.truncate(MAX_TAGS);
    let description = clean_description(&parsed.description);
    // A short memory may have one or two honest tags. An answer with no description, no tags, or one that
    // lost most of its tags to the filters is broken and is not stored.
    if tags.len() < MIN_TAGS || tags.len() * 2 < returned.min(MAX_TAGS) || description.is_empty() {
        return Err("The model's answer was incomplete, so nothing was stored.".to_string());
    }
    Ok(CloudAnalysis { tags, description })
}

/// JSON mode on some models still wraps the object in a Markdown fence.
fn strip_code_fence(content: &str) -> &str {
    let trimmed = content.trim();
    trimmed
        .strip_prefix("```json")
        .or_else(|| trimmed.strip_prefix("```"))
        .and_then(|rest| rest.strip_suffix("```"))
        .map(str::trim)
        .unwrap_or(trimmed)
}

fn clean_description(raw: &str) -> String {
    let joined = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    joined.chars().take(MAX_DESCRIPTION_CHARS).collect()
}

fn encode_image_as_data_url(file_path: &str) -> Result<String, String> {
    let image = super::display::open_for_analysis(std::path::Path::new(file_path))
        .map_err(|e| format!("Failed to open image: {}", e))?;
    let image = if image.width().max(image.height()) > MAX_IMAGE_SIDE {
        image.thumbnail(MAX_IMAGE_SIDE, MAX_IMAGE_SIDE)
    } else {
        image
    };
    let rgb = image.to_rgb8();
    let mut bytes = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut bytes, 85);
    encoder
        .encode_image(&rgb)
        .map_err(|e| format!("Failed to encode image as JPEG: {}", e))?;

    let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
    Ok(format!("data:image/jpeg;base64,{}", b64))
}

const INSTRUCTIONS: &str = "You tag and describe memories for a personal memory app: photos, notes, saved web pages, documents, recordings and videos. Return only a JSON object with two fields. \"tags\": up to 20 concise tags, each 1-3 words (a short memory may need only a few), as objects with \"name\", \"category\" (one of color, mood, object, style, entity) and \"confidence\" (0.0 to 1.0); use 'object' for subjects and topics, include the other categories when grounded in the memory, and use 'entity' only with confidence of at least 0.7. \"description\": one or two plain sentences saying what the memory shows or is about, in the words someone would search for. Never copy long passages from it, and never transcribe a recording: say what it is about.";

fn answer_schema() -> serde_json::Value {
    serde_json::json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "tags": {
                "type": "array",
                "minItems": MIN_TAGS,
                "maxItems": MAX_TAGS,
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "properties": {
                        "name": { "type": "string", "minLength": 1, "maxLength": 48 },
                        "category": {
                            "type": "string",
                            "enum": ["color", "mood", "object", "style", "entity"]
                        },
                        "confidence": { "type": "number", "minimum": 0, "maximum": 1 }
                    },
                    "required": ["name", "category", "confidence"]
                }
            },
            "description": { "type": "string", "minLength": 1, "maxLength": 300 }
        },
        "required": ["tags", "description"]
    })
}

fn build_request_body(
    model: &CloudModel,
    allow_data_collection: bool,
    content: Vec<serde_json::Value>,
) -> serde_json::Value {
    let response_format = if model.json_schema {
        serde_json::json!({
            "type": "json_schema",
            "json_schema": { "name": "memory_analysis", "strict": true, "schema": answer_schema() }
        })
    } else {
        serde_json::json!({ "type": "json_object" })
    };
    serde_json::json!({
        "model": model.id,
        "messages": [
            { "role": "system", "content": INSTRUCTIONS },
            { "role": "user", "content": content }
        ],
        "response_format": response_format,
        "max_tokens": MAX_ANSWER_TOKENS,
        "provider": {
            "data_collection": if allow_data_collection { "allow" } else { "deny" },
            "require_parameters": true
        }
    })
}

fn sanitize_tags(tags: Vec<VlmTag>) -> Vec<VlmTag> {
    let mut seen = HashSet::<String>::new();
    let mut out = Vec::<VlmTag>::new();

    for mut tag in tags {
        let cleaned = tag.name.trim();
        if cleaned.is_empty() {
            continue;
        }

        if cleaned.chars().count() > MAX_TAG_CHARS || cleaned.split_whitespace().count() > MAX_TAG_WORDS {
            continue;
        }

        let normalized = normalize_tag_key(cleaned);
        if normalized.is_empty() || !seen.insert(normalized) {
            continue;
        }

        tag.name = cleaned.to_string();
        tag.category = normalize_category(&tag.category);
        tag.confidence = tag.confidence.clamp(0.0, 1.0);
        out.push(tag);
    }

    out
}

fn normalize_category(input: &str) -> String {
    match normalize_tag_key(input).as_str() {
        "color" => "color",
        "mood" => "mood",
        "object" => "object",
        "style" => "style",
        "entity" => "entity",
        _ => "style",
    }
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(json_schema: bool) -> CloudModel {
        CloudModel {
            id: "google/gemma-4-31b-it:free".into(),
            inputs: vec!["image".into()],
            json_schema,
        }
    }

    #[test]
    fn a_rate_limit_pauses_until_openrouter_resets() {
        let reset = Some(Duration::from_secs(600));
        match classify_failure(429, r#"{"error":{"message":"Rate limit exceeded: free-models-per-day"}}"#, "m", reset) {
            CloudFailure::Pause { message, retry_after } => {
                assert_eq!(retry_after, reset);
                assert!(message.contains("today's free requests"));
            }
            other => panic!("expected a pause, got {other:?}"),
        }
    }

    #[test]
    fn an_upstream_rate_limit_without_a_reset_pauses_briefly() {
        let body = r#"{"error":{"message":"Provider returned error","code":429,"metadata":{"raw":"google/gemma-4-31b-it:free is temporarily rate-limited upstream."}}}"#;
        assert_eq!(
            classify_failure(429, body, "google/gemma-4-31b-it:free", None),
            CloudFailure::Pause {
                message: "Cloud AI is paused: google/gemma-4-31b-it:free is rate-limited on OpenRouter right now. It resumes on its own.".into(),
                retry_after: Some(DEFAULT_RATE_PAUSE),
            }
        );
    }

    #[test]
    fn the_data_policy_failure_names_the_switch() {
        let body = r#"{"error":{"message":"No endpoints found matching your data policy. Configure: https://openrouter.ai/settings/privacy","code":404}}"#;
        let CloudFailure::Pause { message, retry_after } = classify_failure(404, body, "x/y", None) else {
            panic!("expected a pause");
        };
        assert!(message.contains("Allow providers that may keep data"));
        assert_eq!(retry_after, None);
    }

    #[test]
    fn the_free_training_block_points_at_the_switch_and_the_openrouter_account() {
        let body = r#"{"error":{"message":"No endpoints found matching your data policy (Free model training). Configure: https://openrouter.ai/settings/privacy","code":404}}"#;
        let CloudFailure::Pause { message, retry_after } = classify_failure(404, body, "x/y:free", None) else {
            panic!("expected a pause");
        };
        assert!(message.contains("Allow providers that may keep data"));
        assert!(message.contains("openrouter.ai/settings/privacy"));
        assert!(retry_after.is_some(), "partly fixed outside the app, so it retries on its own");
    }

    #[test]
    fn a_vanished_model_pauses_with_a_clear_message() {
        let body = r#"{"error":{"message":"gone/model is not a valid model ID","code":400}}"#;
        let CloudFailure::Pause { message, retry_after } = classify_failure(400, body, "gone/model", None) else {
            panic!("expected a pause");
        };
        assert!(message.contains("gone/model is no longer available"));
        assert_eq!(retry_after, None);
    }

    #[test]
    fn a_delisted_model_pauses_too() {
        let body = r#"{"error":{"message":"google/gemini-2.5-flash is no longer available on OpenRouter: no provider serves this model anymore.","code":404}}"#;
        assert!(matches!(
            classify_failure(404, body, "google/gemini-2.5-flash", None),
            CloudFailure::Pause { retry_after: None, .. }
        ));
    }

    #[test]
    fn an_outage_or_unsupported_parameters_pause_every_job() {
        assert_eq!(classify_failure(503, "unavailable", "m", None), CloudFailure::Unavailable);
        let body = r#"{"error":{"message":"No endpoints found that can handle the requested parameters.","code":404}}"#;
        assert!(matches!(
            classify_failure(404, body, "m", None),
            CloudFailure::Pause { retry_after: None, .. }
        ));
    }

    #[test]
    fn unchanged_note_text_has_the_same_fingerprint() {
        let note = |text: &str| CloudInput::Note { text: text.into() }.fingerprint();
        assert_eq!(note("Buy milk"), note("Buy milk"));
        assert_ne!(note("Buy milk"), note("Buy oat milk"));
        assert!(CloudInput::Image { path: "x".into() }.fingerprint().is_none());
    }

    #[test]
    fn other_errors_fail_only_their_job() {
        assert!(matches!(
            classify_failure(500, "boom", "m", None),
            CloudFailure::Fail(_)
        ));
    }

    #[test]
    fn requests_deny_data_collection_unless_allowed() {
        let denied = build_request_body(&model(true), false, vec![]);
        assert_eq!(denied["provider"]["data_collection"], "deny");
        assert_eq!(denied["response_format"]["type"], "json_schema");
        let allowed = build_request_body(&model(false), true, vec![]);
        assert_eq!(allowed["provider"]["data_collection"], "allow");
        assert_eq!(allowed["response_format"]["type"], "json_object");
    }

    #[test]
    fn a_link_sends_its_address_title_and_captured_text_only() {
        let link = CloudInput::Link {
            address: "https://example.com/tide".into(),
            title: "Tide tables".into(),
            text: "q".repeat(MAX_TEXT_CHARS + 50),
        };
        let content = link.content().unwrap();
        assert_eq!(content.len(), 1, "one text part, no images or files");
        let text = content[0]["text"].as_str().unwrap();
        assert!(text.contains("Address: https://example.com/tide\nTitle: Tide tables"));
        assert_eq!(text.matches('q').count(), MAX_TEXT_CHARS, "long pages are cut");
    }

    #[test]
    fn a_short_memory_keeps_the_few_tags_it_got_but_none_is_a_broken_answer() {
        let answer = |tags: &str| {
            let content = format!("{{\"tags\":[{tags}],\"description\":\"A one-line PDF.\"}}");
            serde_json::json!({"choices":[{"message":{"content":content}}]}).to_string()
        };
        let two = r#"{"name":"invoice","category":"object","confidence":0.9},{"name":"paid","category":"object","confidence":0.8}"#;
        assert_eq!(parse_answer(&answer(two)).unwrap().tags.len(), 2);
        assert!(parse_answer(&answer("")).is_err());

        let no_description = serde_json::json!({"choices":[{"message":{"content":
            r#"{"tags":[{"name":"invoice","category":"object","confidence":0.9}]}"#}}]}).to_string();
        assert!(parse_answer(&no_description).is_err(), "a tag alone is not an answer");
        let cut_short = serde_json::json!({"choices":[{"finish_reason":"length","message":{"content":
            format!("{{\"tags\":[{two}],\"description\":\"A PDF.\"}}")}}]}).to_string();
        assert!(parse_answer(&cut_short).is_err());
        let mostly_junk = format!(r#"{two},{{"name":"","category":"object","confidence":0.5}},{{"name":"","category":"object","confidence":0.5}},{{"name":"","category":"object","confidence":0.5}},{{"name":"","category":"object","confidence":0.5}}"#);
        assert!(parse_answer(&answer(&mostly_junk)).is_err(), "most tags dropped means a broken answer");
    }

    #[test]
    fn a_pdf_names_its_converter_and_sends_no_file_name() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("Tax return 2026.pdf");
        std::fs::write(&path, b"%PDF-1.4").unwrap();
        let path = path.to_string_lossy().to_string();

        let free = CloudInput::Pdf { path: path.clone(), ocr: false };
        assert_eq!(free.plugins().unwrap()[0]["pdf"]["engine"], "cloudflare-ai");
        let file = &free.content().unwrap()[1]["file"];
        assert_eq!(file["filename"], "document.pdf");
        assert_eq!(file["file_data"], "data:application/pdf;base64,JVBERi0xLjQ=");

        let renamed = directory.path().join("notes.pdf");
        std::fs::write(&renamed, b"secret,csv").unwrap();
        let renamed = CloudInput::Pdf { path: renamed.to_string_lossy().to_string(), ocr: false };
        assert!(renamed.content().is_err(), "not a PDF, so nothing is sent");

        let ocr = CloudInput::Pdf { path, ocr: true };
        assert_eq!(ocr.plugins().unwrap()[0]["pdf"]["engine"], "mistral-ocr");
        assert!(CloudInput::Note { text: "x".into() }.plugins().is_none());
    }

    #[test]
    fn a_recording_is_sent_in_its_own_format_with_no_transcript_asked() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("memo.ogg");
        let fixture: &[u8] = include_bytes!("../../../src/lib/dev/fixtures/voice.ogg");
        std::fs::write(&path, fixture).unwrap();
        let voice = CloudInput::Audio {
            path: path.to_string_lossy().to_string(),
            mime_type: "audio/ogg".into(),
        };
        let content = voice.content().unwrap();
        assert!(content[0]["text"].as_str().unwrap().contains("Do not transcribe"));
        assert_eq!(content[1]["input_audio"]["format"], "ogg");
        let sent = base64::engine::general_purpose::STANDARD
            .decode(content[1]["input_audio"]["data"].as_str().unwrap())
            .unwrap();
        assert_eq!(sent, crate::media::audio_strip::strip("ogg", fixture).unwrap(), "the stripped copy is sent");
        assert_eq!(std::fs::read(&path).unwrap(), fixture, "the stored file is unchanged");
        assert!(voice.plugins().is_none() && voice.fingerprint().is_none());

        let midi = CloudInput::Audio { path: "x".into(), mime_type: "audio/midi".into() };
        assert!(midi.content().is_err());
        assert_eq!(audio_format("Audio/OGG; codecs=opus"), Some("ogg"));

        let fake = directory.path().join("fake.ogg");
        std::fs::write(&fake, b"name,secret").unwrap();
        let fake = CloudInput::Audio { path: fake.to_string_lossy().to_string(), mime_type: "audio/ogg".into() };
        assert!(fake.content().is_err(), "not an Ogg file, so nothing is sent");

        let memo: &[u8] = include_bytes!("../../fixtures/audio/tagged-memo.m4a");
        let path = directory.path().join("memo.m4a");
        std::fs::write(&path, memo).unwrap();
        let m4a = CloudInput::Audio { path: path.to_string_lossy().to_string(), mime_type: "audio/mp4".into() };
        assert_eq!(m4a.content().unwrap()[1]["input_audio"]["format"], "aac", "an M4A goes as its AAC frames");

        let flac = CloudInput::Audio { path: "/missing/memo.flac".into(), mime_type: "audio/flac".into() };
        assert!(flac.content().unwrap_err().contains("FLAC"), "refused before the file is read");
    }

    #[test]
    fn long_tags_that_could_hold_a_transcript_are_dropped() {
        let tag = |name: &str| VlmTag { name: name.into(), category: "object".into(), confidence: 0.9 };
        let kept = sanitize_tags(vec![
            tag("sea"),
            tag("so then I told her we would meet at the station"),
            tag(&"x".repeat(60)),
            tag("North Wind"),
        ]);
        assert_eq!(kept.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["sea", "North Wind"]);
    }

    #[test]
    fn a_video_sends_its_frames_as_images_and_never_the_file() {
        let jpegs = vec![vec![0xFF, 0xD8, 0xFF, 0xE0]; 4];
        let content = CloudInput::Frames { jpegs }.content().unwrap();
        assert_eq!(content.len(), 5);
        assert!(content[1..].iter().all(|part| part["type"] == "image_url"));
        assert!(content[1]["image_url"]["url"].as_str().unwrap().starts_with("data:image/jpeg;base64,"));
    }

    #[test]
    fn the_answer_holds_tags_and_a_tidy_description() {
        let content = "```json\n{\"tags\":[{\"name\":\"beach\",\"category\":\"object\",\"confidence\":0.9},{\"name\":\"sea\",\"category\":\"object\",\"confidence\":0.9},{\"name\":\"blue\",\"category\":\"color\",\"confidence\":0.8},{\"name\":\"calm\",\"category\":\"mood\",\"confidence\":0.7},{\"name\":\"sand\",\"category\":\"object\",\"confidence\":0.6}],\"description\":\"A quiet  beach\\nat dusk.\"}\n```";
        let body = serde_json::json!({"choices":[{"message":{"content":content}}]}).to_string();
        let answer = parse_answer(&body).unwrap();
        assert_eq!(answer.tags.len(), 5);
        assert_eq!(answer.description, "A quiet beach at dusk.");
    }
}
