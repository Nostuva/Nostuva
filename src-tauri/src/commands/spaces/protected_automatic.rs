use tauri::{AppHandle, Listener, Manager};

use super::vault_commands::{forget_vectors, WriteScope};
use crate::automatic_spaces::{protected, query::SavedQuery};
use crate::vault_session::{latest_profile, SessionEpoch, SESSIONS};

#[tauri::command]
pub async fn session_open_automatic_space(
    app: AppHandle,
    space_id: String,
    epoch: Option<u64>,
) -> Result<protected::Review, String> {
    let session = SESSIONS
        .get(&space_id, epoch.map(SessionEpoch))
        .map_err(|error| error.to_string())?;
    let epoch = Some(session.epoch.0);
    if !session.projection.space.automatic {
        return Ok(protected::ordinary_review());
    }
    let scope = WriteScope::open(&app).await?;
    let ctx = scope.context();
    let mut checked = session.automatic_check().await;
    if *checked
        == Some(
            protected::library_revision(ctx.pool)
                .await
                .map_err(|error| error.to_string())?,
        )
    {
        return protected::review(ctx.pool, &SESSIONS, &space_id, epoch.map(SessionEpoch))
            .await
            .map_err(|error| error.to_string());
    }
    let profile = {
        let mut conn = ctx
            .pool
            .acquire()
            .await
            .map_err(|error| error.to_string())?;
        let profile = latest_profile(&mut conn, &session.key())
            .await
            .map_err(|error| error.to_string())?;
        profile
    };
    if !profile.automatic {
        return protected::review_projection(&session, &profile).map_err(|error| error.to_string());
    }
    let saved = SavedQuery::read(&profile.space.query_string)
        .map_err(|_| "Couldn't read the protected search".to_string())?;
    let embedding = private_embedding(&app, &saved.query).await;
    let semantic =
        embedding
            .as_deref()
            .map(|embedding| crate::search::memory_search::SemanticQuery {
                model_key: crate::media::embeddings::EMBEDDING_MODEL_KEY,
                embedding,
            });
    let result = protected::open_prepared(
        &ctx,
        &SESSIONS,
        &space_id,
        epoch.map(SessionEpoch),
        profile,
        semantic,
        &mut checked,
    )
    .await
    .map_err(|error| error.to_string())?;
    if !result.joined.is_empty() {
        forget_vectors(&app, &result.joined);
        crate::scheduler::sync_os_alarms(&app).await;
    }
    Ok(result)
}

#[tauri::command]
pub async fn session_automatic_space_review(
    app: AppHandle,
    space_id: String,
    epoch: Option<u64>,
) -> Result<protected::Review, String> {
    let pool = crate::db::get_pool(&app)?;
    protected::review(&pool, &SESSIONS, &space_id, epoch.map(SessionEpoch))
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn session_keep_automatic_member(
    app: AppHandle,
    space_id: String,
    epoch: Option<u64>,
    memory_id: String,
) -> Result<(), String> {
    let scope = WriteScope::open(&app).await?;
    crate::vault_write::keep_automatic_member(
        &scope.context(),
        &SESSIONS,
        &space_id,
        epoch.map(SessionEpoch),
        &memory_id,
    )
    .await
    .map_err(|error| error.to_string())
}

async fn private_embedding(
    app: &AppHandle,
    query: &crate::automatic_spaces::query::SpaceQuery,
) -> Option<Vec<f32>> {
    let words = crate::search::memory_search::semantic_words(&query.blocks);
    if words.is_empty() {
        return None;
    }
    let settled = std::sync::Arc::new(tokio::sync::Notify::new());
    let notify = settled.clone();
    let listener = app.listen(crate::commands::search::SEMANTIC_SETTLED_EVENT, move |_| {
        notify.notify_one();
    });
    let index = app.state::<crate::vectors::VectorIndex>();
    let (mut embedding, pending) =
        crate::commands::search::query_embedding(app, &index, &words).await;
    if pending
        && tokio::time::timeout(std::time::Duration::from_secs(30), settled.notified())
            .await
            .is_ok()
    {
        embedding = crate::commands::search::query_embedding(app, &index, &words)
            .await
            .0;
    }
    app.unlisten(listener);
    embedding
}

#[tauri::command]
pub async fn session_preview_space_query(
    app: AppHandle,
    space_id: String,
    epoch: u64,
    query: crate::automatic_spaces::query::SpaceQuery,
) -> Result<protected::QueryPreview, String> {
    let session = SESSIONS
        .get(&space_id, Some(SessionEpoch(epoch)))
        .map_err(|error| error.to_string())?;
    let pool = crate::db::get_pool(&app)?;
    protected::preview_query(&pool, &session, query)
        .await
        .map_err(|_| "Couldn't preview the protected search".into())
}

#[tauri::command]
pub async fn session_save_space_query(
    app: AppHandle,
    space_id: String,
    epoch: u64,
    query: crate::automatic_spaces::query::SpaceQuery,
) -> Result<(), String> {
    let scope = WriteScope::open(&app).await?;
    crate::vault_write::save_automatic_query(
        &scope.context(),
        &SESSIONS,
        &space_id,
        SessionEpoch(epoch),
        query,
    )
    .await
    .map_err(|_| "Couldn't save the protected search".into())
}
