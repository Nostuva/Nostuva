use super::{engine, memory_queue, query::SavedQuery};
use crate::media::embeddings::EMBEDDING_MODEL_KEY;
use crate::search::{
    memory_search::{semantic_words, SemanticQuery},
    semantic_readiness::ModelFingerprint,
};
use crate::vectors::VectorIndex;
use sqlx::SqlitePool;
use std::collections::HashMap;
use tauri::{AppHandle, Emitter, Listener, Manager};

#[derive(Default)]
pub struct AutomaticSpaces {
    state: tokio::sync::Mutex<Runtime>,
    processing: tokio::sync::Mutex<()>,
    wake: tokio::sync::Notify,
}

#[derive(Default)]
struct Runtime {
    fingerprint: Option<ModelFingerprint>,
    index_generation: u64,
    analysis_enabled: bool,
    embeddings: HashMap<String, Vec<f32>>,
    semantic_spaces: HashMap<String, bool>,
    rejected_queries: HashMap<String, (String, String)>,
}

impl Runtime {
    fn reject(&mut self, id: &str, text: &str, error: &str) {
        let rejected = (text.to_string(), error.to_string());
        if self.rejected_queries.get(id) != Some(&rejected) {
            log::warn!("Automatic space [{id}] is unavailable: {error}");
            self.rejected_queries.insert(id.into(), rejected);
        }
    }

    async fn load_spaces(
        &mut self,
        pool: &SqlitePool,
    ) -> Result<Vec<(String, String, SavedQuery)>, String> {
        let rows: Vec<(String, String)> =
            sqlx::query_as("SELECT id, query_string FROM spaces WHERE is_automatic ORDER BY id")
                .fetch_all(pool)
                .await
                .map_err(|e| e.to_string())?;
        self.rejected_queries
            .retain(|id, _| rows.iter().any(|(active, _)| active == id));
        let mut spaces = Vec::new();
        for (id, text) in rows {
            match SavedQuery::read(&text) {
                Ok(saved) => spaces.push((id, text, saved)),
                Err(error) => self.reject(&id, &text, &error),
            }
        }
        Ok(spaces)
    }

    async fn prepare(&mut self, app: &AppHandle, pool: &SqlitePool) -> Result<(), String> {
        let index = app.state::<VectorIndex>();
        let fingerprint = crate::commands::search::automatic_query_fingerprint(app)?;
        let analysis = crate::enrichment::analysis_enabled();
        let generation = index.generation();
        let model_changed =
            self.fingerprint != Some(fingerprint) || self.analysis_enabled != analysis;
        if model_changed || self.index_generation != generation {
            engine::enqueue_all(pool).await?;
        }
        if model_changed {
            self.fingerprint = Some(fingerprint);
            self.analysis_enabled = analysis;
            self.embeddings.clear();
            self.semantic_spaces.clear();
        }
        self.index_generation = generation;
        Ok(())
    }

    async fn embedding(&mut self, app: &AppHandle, words: &str) -> Option<Vec<f32>> {
        if words.is_empty() {
            return None;
        }
        if let Some(embedding) = self.embeddings.get(words) {
            return Some(embedding.clone());
        }
        let index = app.state::<VectorIndex>();
        let embedding = crate::commands::search::query_embedding(app, &index, words)
            .await
            .0?;
        self.embeddings.insert(words.into(), embedding.clone());
        Some(embedding)
    }
}

pub fn wake(app: &AppHandle) {
    app.state::<AutomaticSpaces>().wake.notify_one();
}

pub async fn query_embedding(
    app: &AppHandle,
    query: &super::query::SpaceQuery,
) -> Result<Option<Vec<f32>>, String> {
    let pool = crate::db::get_pool(app)?;
    let managed = app.state::<AutomaticSpaces>();
    let mut state = managed.state.lock().await;
    state.prepare(app, &pool).await?;
    Ok(state.embedding(app, &semantic_words(&query.blocks)).await)
}

pub async fn flush(app: &AppHandle) -> Result<(), String> {
    flush_once(app).await.map(|_| ())
}

async fn flush_once(app: &AppHandle) -> Result<bool, String> {
    let pool = crate::db::get_pool(app)?;
    let managed = app.state::<AutomaticSpaces>();
    let _processing = managed.processing.lock().await;
    let mut state = managed.state.lock().await;
    let rows = state.load_spaces(&pool).await?;
    if rows.is_empty() {
        return Ok(false);
    }
    state.prepare(app, &pool).await?;
    let mut spaces = Vec::new();
    for (id, text, saved) in rows {
        let embedding = state
            .embedding(app, &semantic_words(&saved.query.blocks))
            .await;
        let semantic = embedding.is_some();
        if state.semantic_spaces.get(&id).copied().unwrap_or(false) != semantic {
            engine::enqueue_space(&pool, &id).await?;
        }
        state.semantic_spaces.insert(id.clone(), semantic);
        spaces.push((id, text, embedding));
    }
    drop(state);
    let mut changed = false;
    for (id, text, embedding) in &spaces {
        let semantic = embedding.as_deref().map(|embedding| SemanticQuery {
            model_key: EMBEDDING_MODEL_KEY,
            embedding,
        });
        match engine::recompute_space(&pool, id, semantic).await {
            Ok(updated) => {
                changed |= updated;
                managed.state.lock().await.rejected_queries.remove(id);
            }
            Err(error) => managed.state.lock().await.reject(id, text, &error),
        }
    }
    changed |=
        memory_queue::process_batch(&pool, &spaces, chrono::Utc::now().timestamp_millis()).await?;
    if changed {
        let _ = app.emit("spaces:membership-changed", ());
    }
    Ok(true)
}

pub fn start(app: AppHandle) {
    let sync_app = app.clone();
    app.listen("sync:applied", move |_| wake(&sync_app));
    let semantic_app = app.clone();
    app.listen(crate::commands::search::SEMANTIC_SETTLED_EVENT, move |_| {
        wake(&semantic_app)
    });
    tauri::async_runtime::spawn(async move {
        if let Ok(pool) = crate::db::get_pool(&app) {
            if let Err(error) = app.state::<VectorIndex>().ensure_rebuilt(&pool).await {
                log::warn!("Automatic spaces are waiting for the vector index: {error}");
            }
        }
        loop {
            let active = match flush_once(&app).await {
                Ok(active) => active,
                Err(error) => {
                    log::error!("Could not refresh automatic spaces: {error}");
                    false
                }
            };
            let managed = app.state::<AutomaticSpaces>();
            tokio::select! {
                _ = managed.wake.notified() => {},
                _ = tokio::time::sleep(std::time::Duration::from_millis(if active { 250 } else { 30_000 })) => {},
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn review_invalid_space_does_not_hide_healthy_pending_spaces() {
        let root = tempfile::tempdir().unwrap();
        let pool = crate::testing::migrated_pool(&root.path().join("library.db")).await;
        let (healthy, _) = crate::commands::spaces::automatic::save(
            &pool,
            Some("Coast".into()),
            super::super::query::SpaceQuery {
                blocks: vec![crate::search::blocks::Block::word("coast")],
                ..Default::default()
            },
        )
        .await
        .unwrap();
        sqlx::query("INSERT INTO spaces(id, slug, query_string) VALUES ('bad', 'bad', '{\"automatic\":true,\"future\":true}')").execute(&pool).await.unwrap();
        crate::testing::insert_memory(&pool, "note", Some("coast"), None).await;
        let mut runtime = Runtime::default();
        let spaces = runtime.load_spaces(&pool).await.unwrap();
        assert_eq!(spaces.len(), 1);
        assert_eq!(spaces[0].0, healthy);
        assert!(engine::recompute_space(&pool, &healthy, None)
            .await
            .unwrap());
        assert!(engine::members(&pool, &healthy)
            .await
            .unwrap()
            .contains("note"));
    }
}
