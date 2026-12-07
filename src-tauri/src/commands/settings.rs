use crate::db;
use crate::secrets;
use crate::structs::{EnrichmentSettings, EnrichmentSettingsView};
use tauri::{AppHandle, Manager};

async fn secret_operation<T: Send + 'static>(
    operation: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    bounded_secret_operation(operation, std::time::Duration::from_secs(10)).await
}

async fn bounded_secret_operation<T: Send + 'static>(
    operation: impl FnOnce() -> Result<T, String> + Send + 'static,
    timeout: std::time::Duration,
) -> Result<T, String> {
    tokio::time::timeout(timeout, tauri::async_runtime::spawn_blocking(operation))
        .await
        .map_err(|_| "Secure storage timed out. Please try again.".to_string())?
        .map_err(|_| "Secure storage operation failed unexpectedly".to_string())?
        .inspect_err(|error| log::warn!("Secure storage operation failed: {error}"))
}

#[tauri::command]
pub async fn get_enrichment_settings(app: AppHandle) -> Result<EnrichmentSettingsView, String> {
    let pool = db::get_pool(&app)?;
    let secret_app = app.clone();
    let has_openrouter_key = secret_operation(move || secrets::openrouter_api_key(&secret_app))
        .await
        .inspect_err(|error| log::warn!("Could not read the OpenRouter key: {error}"))
        .ok()
        .flatten()
        .is_some();

    let settings = crate::enrichment::load_settings(&pool).await?;

    Ok(EnrichmentSettingsView {
        settings,
        has_openrouter_key,
        cloud_pause: crate::enrichment::cloud_pause::current(),
    })
}

#[tauri::command]
pub async fn save_enrichment_settings(
    app: AppHandle,
    mut settings: EnrichmentSettings,
) -> Result<(), String> {
    let pool = db::get_pool(&app)?;
    let before = crate::enrichment::load_settings(&pool).await.unwrap_or_default();
    settings
        .cloud_ai
        .keep_since(&before.cloud_ai, chrono::Utc::now().timestamp_millis());

    let new_key = settings
        .cloud_ai
        .api_key
        .as_deref()
        .map(str::trim)
        .filter(|key| !key.is_empty());
    if let Some(key) = new_key {
        let secret_app = app.clone();
        let key = key.to_string();
        secret_operation(move || secrets::set_openrouter_api_key(&secret_app, &key)).await?;
    }

    crate::enrichment::queue::store_settings(&pool, &settings).await?;

    crate::enrichment::cloud::cancel_unwanted(&pool, &settings.cloud_ai).await?;
    // An accepted library offer holds only for the terms it was accepted under.
    let changed = crate::enrichment::cloud::changed_terms(&before.cloud_ai, &settings.cloud_ai);
    crate::enrichment::cloud::stop_library(&pool, &changed).await?;
    crate::enrichment::cloud_pause::clear();
    if let Some(runner) = app.try_state::<crate::enrichment::background::EnrichmentRunner>() {
        runner.wake();
    }
    Ok(())
}

/// What the existing library holds for each switched-on kind, and what is being analysed now.
#[tauri::command]
pub async fn cloud_library_offer(
    app: AppHandle,
) -> Result<Vec<crate::enrichment::cloud::LibraryKind>, String> {
    crate::enrichment::cloud::library_offer(&db::get_pool(&app)?).await
}

/// Analyses memories saved before the given rows were switched on: the person accepted the offer.
#[tauri::command]
pub async fn analyse_existing_library(
    app: AppHandle,
    kinds: Vec<crate::structs::settings::CloudKind>,
) -> Result<(), String> {
    use tauri::Emitter;
    crate::enrichment::cloud::include_library(&db::get_pool(&app)?, &kinds).await?;
    let _ = app.emit("enrichment:cloud-frames-needed", ());
    if let Some(runner) = app.try_state::<crate::enrichment::background::EnrichmentRunner>() {
        runner.wake();
    }
    Ok(())
}

/// Stops analysing the existing library; memories already analysed keep their results.
#[tauri::command]
pub async fn stop_library_analysis(app: AppHandle) -> Result<(), String> {
    use tauri::Emitter;
    let all = crate::structs::settings::CloudKind::ALL;
    crate::enrichment::cloud::stop_library(&db::get_pool(&app)?, &all).await?;
    // Room freed by cancelled library videos goes to new ones.
    let _ = app.emit("enrichment:cloud-frames-needed", ());
    Ok(())
}

#[derive(serde::Serialize, Clone)]
pub struct ListedModel {
    id: String,
    name: String,
    inputs: Vec<String>,
    structured: bool,
    json_schema: bool,
    prompt_price: String,
    completion_price: String,
}

const MODEL_LIST_URL: &str = "https://openrouter.ai/api/v1/models";
const MODEL_LIST_FRESH: std::time::Duration = std::time::Duration::from_secs(6 * 60 * 60);

// ponytail: in-memory cache for the app session; a disk copy if the list must work offline.
static MODEL_LIST: std::sync::Mutex<Option<(std::time::Instant, Vec<ListedModel>)>> =
    std::sync::Mutex::new(None);

/// OpenRouter's public model list (no key sent), cached for a few hours.
#[tauri::command]
pub async fn list_cloud_models(refresh: Option<bool>) -> Result<Vec<ListedModel>, String> {
    if !refresh.unwrap_or(false) {
        if let Some((fetched, models)) = MODEL_LIST.lock().map_err(|e| e.to_string())?.as_ref() {
            if fetched.elapsed() < MODEL_LIST_FRESH {
                return Ok(models.clone());
            }
        }
    }
    let body = crate::network::http::client_builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?
        .get(MODEL_LIST_URL)
        .send()
        .await
        .and_then(|response| response.error_for_status())
        .map_err(|e| format!("Couldn't load OpenRouter's model list: {e}"))?
        .text()
        .await
        .map_err(|e| format!("Couldn't load OpenRouter's model list: {e}"))?;
    let models = parse_model_list(&body)?;
    *MODEL_LIST.lock().map_err(|e| e.to_string())? = Some((std::time::Instant::now(), models.clone()));
    Ok(models)
}

fn parse_model_list(body: &str) -> Result<Vec<ListedModel>, String> {
    #[derive(serde::Deserialize)]
    struct List {
        data: Vec<Entry>,
    }
    #[derive(serde::Deserialize)]
    struct Entry {
        id: String,
        #[serde(default)]
        name: String,
        #[serde(default)]
        architecture: Architecture,
        #[serde(default)]
        pricing: Pricing,
        #[serde(default)]
        supported_parameters: Vec<String>,
        endpoints: Option<Vec<String>>,
    }
    #[derive(serde::Deserialize, Default)]
    struct Architecture {
        #[serde(default)]
        input_modalities: Vec<String>,
    }
    #[derive(serde::Deserialize, Default)]
    struct Pricing {
        #[serde(default)]
        prompt: String,
        #[serde(default)]
        completion: String,
    }
    let list: List = serde_json::from_str(body)
        .map_err(|e| format!("OpenRouter's model list has an unexpected shape: {e}"))?;
    let mut models: Vec<ListedModel> = list
        .data
        .into_iter()
        // Batch variants list only /api/v1/batches and refuse chat completions.
        .filter(|entry| {
            entry
                .endpoints
                .as_ref()
                .is_none_or(|served| served.iter().any(|e| e == "/api/v1/chat/completions"))
        })
        .map(|entry| {
            let has = |name: &str| entry.supported_parameters.iter().any(|p| p == name);
            let json_schema = has("structured_outputs");
            ListedModel {
                name: if entry.name.is_empty() { entry.id.clone() } else { entry.name },
                id: entry.id,
                inputs: entry.architecture.input_modalities,
                structured: json_schema || has("response_format"),
                json_schema,
                prompt_price: entry.pricing.prompt,
                completion_price: entry.pricing.completion,
            }
        })
        .collect();
    models.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(models)
}

#[tauri::command]
pub async fn clear_openrouter_api_key(app: AppHandle) -> Result<(), String> {
    secret_operation(move || secrets::clear_openrouter_api_key(&app)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn the_model_list_keeps_inputs_structure_support_and_prices() {
        let body = r#"{"data":[
            {"id":"google/gemma-4-31b-it:free","name":"Google: Gemma 4 31B (free)",
             "architecture":{"input_modalities":["image","text","video"]},
             "pricing":{"prompt":"0","completion":"0"},
             "supported_parameters":["response_format","max_tokens"]},
            {"id":"openai/gpt-5-mini","name":"OpenAI: GPT-5 Mini",
             "architecture":{"input_modalities":["text","image","file"]},
             "pricing":{"prompt":"0.00000025","completion":"0.000002"},
             "supported_parameters":["structured_outputs","response_format"]},
            {"id":"odd/entry"},
            {"id":"openai/gpt-5-mini:batch","name":"OpenAI: GPT-5 Mini (batch)",
             "architecture":{"input_modalities":["text","image"]},
             "supported_parameters":["structured_outputs"],
             "endpoints":["/api/v1/batches"]}
        ]}"#;
        let models = parse_model_list(body).unwrap();
        let ids: Vec<_> = models.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["google/gemma-4-31b-it:free", "odd/entry", "openai/gpt-5-mini"]);
        assert!(models[0].structured && !models[0].json_schema);
        assert!(models[2].structured && models[2].json_schema);
        assert_eq!(models[2].prompt_price, "0.00000025");
        assert!(!models[1].structured && models[1].inputs.is_empty());
    }

    #[test]
    fn secret_operation_returns_success_and_storage_errors() {
        tauri::async_runtime::block_on(async {
            assert_eq!(secret_operation(|| Ok(42)).await.unwrap(), 42);
            assert_eq!(
                secret_operation::<()>(|| Err("store unavailable".to_string())).await,
                Err("store unavailable".to_string())
            );
        });
    }

    #[test]
    fn secret_operation_turns_worker_panics_into_command_errors() {
        tauri::async_runtime::block_on(async {
            assert_eq!(
                secret_operation::<()>(|| panic!("uninitialized context")).await,
                Err("Secure storage operation failed unexpectedly".to_string())
            );
        });
    }

    #[test]
    fn secret_operation_does_not_wait_forever_for_storage() {
        tauri::async_runtime::block_on(async {
            let (release, wait) = std::sync::mpsc::channel::<()>();
            let result = bounded_secret_operation(
                move || {
                    wait.recv().unwrap();
                    Ok(())
                },
                Duration::from_millis(20),
            )
            .await;
            release.send(()).unwrap();
            assert_eq!(
                result,
                Err("Secure storage timed out. Please try again.".to_string())
            );
        });
    }
}
