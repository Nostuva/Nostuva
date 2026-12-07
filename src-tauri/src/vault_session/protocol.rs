use tauri::http::{Request, Response};
use tauri::AppHandle;

use super::error::{SessionError, SessionResult};
use super::media::{slice_in_memory, Delivery, MediaContext, MediaSlice};
use super::session::{Session, SESSIONS};
use crate::db;
use crate::media::display;
use std::sync::Arc;
use zeroize::Zeroizing;

pub fn respond(
    app: &AppHandle,
    request: &Request<Vec<u8>>,
    session: Arc<Session>,
    media_id: &str,
    wants_wav: bool,
) -> Response<Vec<u8>> {
    let app = app.clone();
    let media_id = media_id.to_string();
    let range = request
        .headers()
        .get("range")
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    let fetched = std::thread::spawn(move || {
        tauri::async_runtime::block_on(fetch(
            &app,
            &session,
            &media_id,
            range.as_deref(),
            wants_wav,
        ))
    })
    .join()
    .unwrap_or_else(|_| Err(SessionError::Files("media worker panicked".to_string())));
    match fetched {
        Ok(slice) => response_for(slice),
        Err(error) => failure(error),
    }
}

async fn fetch(
    app: &AppHandle,
    session: &Arc<Session>,
    media_id: &str,
    range: Option<&str>,
    wants_wav: bool,
) -> SessionResult<MediaSlice> {
    let attachments_dir = db::get_attachments_dir(app).map_err(SessionError::Files)?;
    let context = MediaContext {
        attachments_dir: &attachments_dir,
    };
    let entry_mime = session.media_entry(media_id)?.mime_type.clone();
    let slice = if wants_wav && entry_mime == "audio/ogg" {
        as_wav(session, &context, media_id, range).await?
    } else if display::needs_display_copy(&entry_mime) {
        as_display_copy(session, &context, media_id, entry_mime, range).await?
    } else {
        session.read_media(&context, media_id, range).await?
    };
    if SESSIONS.is_current(session.space_id(), session.epoch) {
        Ok(slice)
    } else {
        Err(SessionError::Stale)
    }
}

async fn read_whole(
    session: &Arc<Session>,
    context: &MediaContext<'_>,
    media_id: &str,
) -> SessionResult<Zeroizing<Vec<u8>>> {
    let mut whole = Zeroizing::new(Vec::new());
    let total = session.media_entry(media_id)?.plaintext_len;
    let mut offset = 0;
    while offset < total {
        let header = format!("bytes={offset}-");
        let piece = session.read_media(context, media_id, Some(&header)).await?;
        if piece.bytes.is_empty() {
            break;
        }
        offset += piece.bytes.len() as u64;
        whole.extend_from_slice(&piece.bytes);
    }
    Ok(whole)
}

async fn as_display_copy(
    session: &Arc<Session>,
    context: &MediaContext<'_>,
    media_id: &str,
    mime_type: String,
    range: Option<&str>,
) -> SessionResult<MediaSlice> {
    let whole = read_whole(session, context, media_id).await?;
    let copy = tokio::task::spawn_blocking(move || display::prepare(&whole, &mime_type))
        .await
        .map_err(|e| SessionError::Files(e.to_string()))?
        .map_err(SessionError::Files)?
        .1;
    let jpeg = Zeroizing::new(copy.jpeg);
    Ok(slice_in_memory("image/jpeg".to_string(), &jpeg, range))
}

#[cfg(audio_capture)]
async fn as_wav(
    session: &Arc<Session>,
    context: &MediaContext<'_>,
    media_id: &str,
    range: Option<&str>,
) -> SessionResult<MediaSlice> {
    let whole = read_whole(session, context, media_id).await?;
    let wav = zeroize::Zeroizing::new(
        crate::audio::playback::ogg_opus_to_wav(&whole).map_err(SessionError::Files)?,
    );
    Ok(slice_in_memory("audio/wav".to_string(), &wav, range))
}

#[cfg(not(audio_capture))]
async fn as_wav(
    session: &Arc<Session>,
    context: &MediaContext<'_>,
    media_id: &str,
    range: Option<&str>,
) -> SessionResult<MediaSlice> {
    session.read_media(context, media_id, range).await
}

fn response_for(slice: MediaSlice) -> Response<Vec<u8>> {
    let builder = Response::builder()
        .header("Content-Type", &slice.mime_type)
        .header("Cache-Control", "no-store")
        .header("Access-Control-Allow-Origin", "*")
        .header(
            "Access-Control-Expose-Headers",
            "Content-Range, Content-Length, Accept-Ranges",
        )
        .header("Accept-Ranges", "bytes");
    let bytes = slice.bytes.to_vec();
    match slice.delivery {
        Delivery::Whole => builder.status(200).body(bytes),
        Delivery::Partial { start, end } => builder
            .status(206)
            .header(
                "Content-Range",
                format!("bytes {start}-{end}/{}", slice.total),
            )
            .body(bytes),
        Delivery::Unsatisfiable => builder
            .status(416)
            .header("Content-Range", format!("bytes */{}", slice.total))
            .body(Vec::new()),
    }
    .expect("static headers are valid")
}

fn failure(error: SessionError) -> Response<Vec<u8>> {
    log::warn!("[vault_session] media request failed: {error}");
    let status = match error {
        SessionError::Stale | SessionError::Locked => 410,
        SessionError::NotFound(_) => 404,
        _ => 500,
    };
    Response::builder()
        .status(status)
        .header("Content-Type", "text/plain")
        .header("Cache-Control", "no-store")
        .body(error.to_string().into_bytes())
        .expect("static headers are valid")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_media_response_exposes_the_range_headers_to_the_webview() {
        let response = response_for(MediaSlice {
            mime_type: "application/pdf".to_string(),
            total: 1000,
            delivery: Delivery::Partial { start: 0, end: 99 },
            bytes: Zeroizing::new(vec![7; 100]),
        });
        assert_eq!(response.status(), 206);
        assert_eq!(
            response.headers()["content-range"].to_str().unwrap(),
            "bytes 0-99/1000"
        );
        assert_eq!(
            response.headers()["access-control-expose-headers"]
                .to_str()
                .unwrap(),
            "Content-Range, Content-Length, Accept-Ranges"
        );
    }
}
