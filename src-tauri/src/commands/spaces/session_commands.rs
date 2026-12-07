use std::sync::Arc;

use serde::Serialize;
use tauri::AppHandle;

use super::attempts::begin_attempt;
use super::protect::command::local_device_id;
use crate::db;
use crate::vault_conflicts::detect_on_unlock;
use crate::vault_session::{
    card_view, detail_view, space_view, summary, trashed_views,
    unlock_space as unlock_projected_space, unlock_with_password, MediaServer, MemoryDetailView,
    SearchHitView, Session, SessionEpoch, SessionError, SessionSummary, SpaceView,
    TrashedMemoryView, SESSIONS,
};

fn readable(error: SessionError) -> String {
    log::warn!("[vault_session] {error}");
    error.to_string()
}

async fn find_conflicts_after_unlock(pool: &sqlx::SqlitePool, session: &Session) {
    let device = match local_device_id(pool).await {
        Ok(device) => device,
        Err(error) => {
            log::warn!("[conflicts] no device identity to look for conflicts: {error}");
            return;
        }
    };
    if let Err(error) = detect_on_unlock(pool, &device, session).await {
        log::warn!("[conflicts] looking for conflicts after unlock failed: {error}");
    }
}

async fn tidy_after_unlock(app: &AppHandle, pool: &sqlx::SqlitePool, session: &Session) {
    super::vault_commands::repair_plain_files(app, session).await;
    find_conflicts_after_unlock(pool, session).await;
    super::vault_commands::collect_garbage_after_unlock(
        app,
        session.space_id().to_string(),
        session.epoch.0,
    );
}

#[tauri::command]
pub async fn verify_locked_password(
    app: AppHandle,
    password: String,
) -> Result<Option<SessionSummary>, String> {
    if password.trim().is_empty() {
        return Ok(None);
    }
    let ticket = begin_attempt(&app)?;
    let pool = db::get_pool(&app)?;
    match unlock_with_password(&SESSIONS, &pool, &password)
        .await
        .map_err(readable)?
    {
        Some(session) => {
            ticket.succeeded();
            tidy_after_unlock(&app, &pool, &session).await;
            Ok(Some(summary(&session)))
        }
        None => {
            let retired = crate::vault_session::retired_with_password(&pool, &password)
                .await
                .unwrap_or_default();
            if retired.is_empty() {
                let message = ticket.rejected();
                log::info!("[verify_locked_password] no protected space matched: {message}");
                return Err(message);
            }
            ticket.succeeded();
            for key in &retired {
                let found = super::vault_commands::salvage_on_this_device(&app, key).await;
                let _ = tauri::Emitter::emit(&app, "vault:retired-match", found);
            }
            Ok(None)
        }
    }
}

#[tauri::command]
pub async fn unlock_space(
    app: AppHandle,
    space_id: String,
    password: String,
) -> Result<SessionSummary, String> {
    if password.trim().is_empty() {
        return Err("Password is required".to_string());
    }
    let ticket = begin_attempt(&app)?;
    let pool = db::get_pool(&app)?;
    match unlock_projected_space(&SESSIONS, &pool, &space_id, &password).await {
        Ok(session) => {
            ticket.succeeded();
            tidy_after_unlock(&app, &pool, &session).await;
            Ok(summary(&session))
        }
        Err(SessionError::WrongPassword) => Err(ticket.rejected()),
        Err(other) => Err(readable(other)),
    }
}

static MEDIA_SERVER: tokio::sync::OnceCell<Arc<MediaServer>> = tokio::sync::OnceCell::const_new();

#[tauri::command]
pub async fn session_media_url(
    app: AppHandle,
    space_id: String,
    media_id: String,
    epoch: Option<u64>,
) -> Result<String, String> {
    let server = MEDIA_SERVER
        .get_or_try_init(|| async {
            let attachments = db::get_attachments_dir(&app)?;
            MediaServer::bind(&SESSIONS, attachments)
                .await
                .map_err(|e| format!("Could not start the protected media server: {e}"))
        })
        .await?;
    server
        .url_for(&space_id, epoch, &media_id)
        .map_err(readable)
}

#[tauri::command]
pub async fn session_save_copy(
    app: AppHandle,
    space_id: String,
    media_id: String,
    epoch: u64,
) -> Result<Option<crate::commands::save_copy::SavedCopy>, String> {
    use crate::commands::save_copy::{
        pick_protected_target, write_picked, ExportGuard, MAX_STORED_COPY_BYTES,
    };
    let epoch = SessionEpoch(epoch);
    let session = SESSIONS.get(&space_id, Some(epoch)).map_err(readable)?;
    let extension = session
        .export_extension(&media_id, MAX_STORED_COPY_BYTES)
        .map_err(readable)?;
    let mime = session
        .media_entry(&media_id)
        .map_err(readable)?
        .mime_type
        .clone();
    let guard = ExportGuard::Sealed(Box::new(session.still_open()));
    drop(session);
    let Some(target) = pick_protected_target(&app, &format!("Nostuva copy{extension}")).await?
    else {
        return Ok(None);
    };
    let attachments = db::get_attachments_dir(&app)?;
    let bytes = SESSIONS
        .export_after_pick(
            &space_id,
            epoch,
            &crate::vault_session::MediaContext {
                attachments_dir: &attachments,
            },
            &media_id,
            MAX_STORED_COPY_BYTES,
        )
        .await
        .map_err(readable)?;
    let clean = super::super::media_details::clean_copies(&app)?;
    let bytes = if clean {
        tauri::async_runtime::spawn_blocking(move || {
            let mut bytes = bytes;
            crate::media::location::clean(std::mem::take(&mut *bytes), &mime)
                .map(zeroize::Zeroizing::new)
        })
        .await
        .map_err(|error| error.to_string())??
    } else {
        bytes
    };
    write_picked(app, target, bytes, guard).await.map(Some)
}

#[tauri::command]
pub async fn session_media_details(
    app: AppHandle,
    space_id: String,
    media_id: String,
    epoch: u64,
) -> Result<crate::media::location::MediaMetadata, String> {
    let epoch = SessionEpoch(epoch);
    let session = SESSIONS.get(&space_id, Some(epoch)).map_err(readable)?;
    let mime = session
        .media_entry(&media_id)
        .map_err(readable)?
        .mime_type
        .clone();
    let attachments = db::get_attachments_dir(&app)?;
    let copy = session
        .original_copy(
            &crate::vault_session::MediaContext {
                attachments_dir: &attachments,
            },
            &media_id,
            crate::commands::save_copy::MAX_STORED_COPY_BYTES,
        )
        .await
        .map_err(readable)?;
    let details = tauri::async_runtime::spawn_blocking(move || {
        crate::media::location::inspect(&copy.bytes, &mime)
    })
    .await
    .map_err(|_| "Couldn't read the file details")?;
    SESSIONS.get(&space_id, Some(epoch)).map_err(readable)?;
    Ok(details)
}

#[tauri::command]
pub async fn session_save_export(
    app: AppHandle,
    request: tauri::ipc::Request<'_>,
) -> Result<Option<crate::commands::save_copy::SavedCopy>, String> {
    use crate::commands::save_copy::{
        decode_copy_bytes, pick_protected_target, write_picked, ExportGuard, MAX_STORED_COPY_BYTES,
    };
    let header = |name: &str| {
        request
            .headers()
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned)
            .ok_or_else(|| format!("missing {name}"))
    };
    let space_id = header("x-space-id")?;
    let epoch = SessionEpoch(
        header("x-epoch")?
            .parse()
            .map_err(|_| "invalid epoch".to_string())?,
    );
    let guard = ExportGuard::Sealed(Box::new(
        SESSIONS
            .get(&space_id, Some(epoch))
            .map_err(readable)?
            .still_open(),
    ));
    let bytes = zeroize::Zeroizing::new(decode_copy_bytes(
        request.body(),
        MAX_STORED_COPY_BYTES as usize,
    )?);
    let Some(target) = pick_protected_target(&app, "Nostuva export.pdf").await? else {
        return Ok(None);
    };
    write_picked(app, target, bytes, guard).await.map(Some)
}

#[tauri::command]
pub async fn session_relock_space(
    app: tauri::AppHandle,
    space_id: String,
    epoch: Option<u64>,
) -> Result<(), String> {
    SESSIONS.release_if_current(&space_id, epoch.map(SessionEpoch));
    crate::webview_history::forget_main(&app).await;
    if SESSIONS.get(&space_id, None).is_err() {
        crate::audio::cancel_sealed_recording(&app, Some(&space_id)).await;
    }
    Ok(())
}

#[tauri::command]
pub async fn session_relock_all(app: tauri::AppHandle) -> Result<usize, String> {
    let released = SESSIONS.release_all();
    crate::webview_history::forget_main(&app).await;
    crate::audio::cancel_sealed_recording(&app, None).await;
    Ok(released)
}

#[tauri::command]
pub async fn session_unlocked_spaces() -> Result<Vec<SessionSummary>, String> {
    Ok(SESSIONS.all().iter().map(|s| summary(s)).collect())
}

#[tauri::command]
pub async fn session_space_view(
    app: AppHandle,
    space_id: String,
    epoch: Option<u64>,
) -> Result<SpaceView, String> {
    let session = SESSIONS
        .get(&space_id, epoch.map(SessionEpoch))
        .map_err(readable)?;
    let mut view = space_view(&session);
    if session.projection.space.automatic {
        let pool = db::get_pool(&app)?;
        let mut conn = pool
            .acquire()
            .await
            .map_err(|_| "Could not read the protected space")?;
        let profile = crate::vault_session::latest_profile(&mut conn, &session.key())
            .await
            .map_err(readable)?;
        view.query_string = Some(profile.space.query_string);
    }
    session.ensure_open().map_err(readable)?;
    Ok(view)
}

#[derive(Debug, Serialize)]
pub struct IgnoredFilterView {
    pub text: String,
    pub reason: String,
}

#[derive(Debug, Serialize)]
pub struct SessionSearchView {
    pub hits: Vec<SearchHitView>,
    pub ignored: Vec<IgnoredFilterView>,
}

#[tauri::command]
pub async fn session_search(
    space_id: String,
    query: String,
    epoch: Option<u64>,
) -> Result<SessionSearchView, String> {
    let session = SESSIONS
        .get(&space_id, epoch.map(SessionEpoch))
        .map_err(readable)?;
    let found = session.projection.search_text(&query);
    Ok(SessionSearchView {
        hits: found
            .hits
            .into_iter()
            .map(|(memory, score)| SearchHitView {
                memory: card_view(memory),
                score,
            })
            .collect(),
        ignored: found
            .ignored
            .into_iter()
            .map(|block| IgnoredFilterView {
                text: block.text,
                reason: block.reason,
            })
            .collect(),
    })
}

#[tauri::command]
pub async fn session_memory_detail(
    space_id: String,
    memory_id: String,
    epoch: Option<u64>,
) -> Result<MemoryDetailView, String> {
    let session = SESSIONS
        .get(&space_id, epoch.map(SessionEpoch))
        .map_err(readable)?;
    let projected = session
        .projection
        .get(&memory_id)
        .ok_or_else(|| readable(SessionError::NotFound("memory")))?;
    Ok(detail_view(&session, projected))
}

#[tauri::command]
pub async fn session_trash_list(
    space_id: String,
    epoch: Option<u64>,
) -> Result<Vec<TrashedMemoryView>, String> {
    let session = SESSIONS
        .get(&space_id, epoch.map(SessionEpoch))
        .map_err(readable)?;
    session.ensure_open().map_err(readable)?;
    Ok(trashed_views(&session))
}
