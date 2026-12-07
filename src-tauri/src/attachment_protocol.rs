use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::http::{Request, Response, Uri};
use tauri::AppHandle;

use crate::media::{derived, display};
use crate::vault_locks::{
    route_attachment, sealed_placeholder, Route, LOCKED_MESSAGE, SEALED_PLACEHOLDER_MIME,
};
use crate::vault_session::SESSIONS;
use crate::{byte_range, commands, db, vault_session};

fn extract_attachment_id(uri: &Uri) -> &str {
    let authority = uri.authority().map(|value| value.as_str()).unwrap_or("");
    let path = uri.path().trim_matches('/');

    match (uri.scheme_str(), authority, path) {
        // attachment://localhost/<id>
        (Some("attachment"), "localhost", path) if !path.is_empty() => path,
        // attachment://<id>
        (Some("attachment"), authority, "") if !authority.is_empty() => authority.trim_matches('/'),
        // attachment:<id>, http://attachment.localhost/<id>, /<id>
        (_, _, path) if !path.is_empty() => path,
        _ => "",
    }
}

enum AttachmentSource {
    File { path: PathBuf, len: usize },
    Memory(Arc<Vec<u8>>),
}

impl AttachmentSource {
    fn open_file(path: &Path) -> Result<Self, String> {
        let len = fs::metadata(path).map_err(|e| e.to_string())?.len();
        Ok(Self::File {
            path: path.to_path_buf(),
            len: usize::try_from(len).map_err(|e| e.to_string())?,
        })
    }

    fn len(&self) -> usize {
        match self {
            Self::File { len, .. } => *len,
            Self::Memory(bytes) => bytes.len(),
        }
    }

    fn read_span(&self, start: usize, end: usize) -> Result<Vec<u8>, String> {
        match self {
            Self::File { path, .. } => {
                byte_range::read_file_span(path, start, end).map_err(|e| e.to_string())
            }
            Self::Memory(bytes) => Ok(bytes[start..=end].to_vec()),
        }
    }

    fn read_all(&self) -> Result<Vec<u8>, String> {
        match self.len() {
            0 => Ok(Vec::new()),
            len => self.read_span(0, len - 1),
        }
    }
}

#[cfg(audio_capture)]
fn open_attachment_source(
    attachment_id: &str,
    file_path: &Path,
    mime_type: &str,
    wants_wav: bool,
) -> Result<(AttachmentSource, String), String> {
    use std::sync::{Mutex, OnceLock};

    static LAST_WAV: OnceLock<Mutex<Option<(String, Arc<Vec<u8>>)>>> = OnceLock::new();

    if wants_wav && mime_type == "audio/ogg" {
        let cache = LAST_WAV.get_or_init(|| Mutex::new(None));
        let mut cache = cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((cached_id, wav)) = cache.as_ref() {
            if cached_id == attachment_id {
                return Ok((
                    AttachmentSource::Memory(Arc::clone(wav)),
                    "audio/wav".to_string(),
                ));
            }
        }
        let source = fs::read(file_path).map_err(|e| e.to_string())?;
        let wav = Arc::new(crate::audio::playback::ogg_opus_to_wav(&source)?);
        *cache = Some((attachment_id.to_string(), Arc::clone(&wav)));
        return Ok((AttachmentSource::Memory(wav), "audio/wav".to_string()));
    }
    AttachmentSource::open_file(file_path).map(|source| (source, mime_type.to_string()))
}

#[cfg(not(audio_capture))]
fn open_attachment_source(
    _attachment_id: &str,
    file_path: &Path,
    mime_type: &str,
    _wants_wav: bool,
) -> Result<(AttachmentSource, String), String> {
    AttachmentSource::open_file(file_path).map(|source| (source, mime_type.to_string()))
}

pub fn locked_response(accepts_image: bool) -> Response<Vec<u8>> {
    let builder = Response::builder()
        .header("Cache-Control", "no-store")
        .header("Access-Control-Allow-Origin", "*");
    if accepts_image {
        builder
            .status(200)
            .header("Content-Type", SEALED_PLACEHOLDER_MIME)
            .header("X-Nostuva-Sealed", "1")
            .body(sealed_placeholder().to_vec())
            .expect("static headers are valid")
    } else {
        builder
            .status(423)
            .header("Content-Type", "text/plain")
            .body(LOCKED_MESSAGE.as_bytes().to_vec())
            .expect("static headers are valid")
    }
}

const RESTORING_PLACEHOLDER: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="300" viewBox="0 0 400 300"><rect width="400" height="300" fill="#ece8e1"/><text x="200" y="158" font-family="-apple-system, system-ui, sans-serif" font-size="20" fill="#6b645a" text-anchor="middle">Still being restored</text></svg>"##;
pub const RESTORING_MESSAGE: &str = "Still being restored";

fn restoring_response(accepts_image: bool) -> Response<Vec<u8>> {
    let builder = Response::builder()
        .header("Cache-Control", "no-store")
        .header("Access-Control-Allow-Origin", "*")
        .header("X-Nostuva-Restoring", "1");
    if accepts_image {
        builder
            .status(200)
            .header("Content-Type", "image/svg+xml")
            .body(RESTORING_PLACEHOLDER.as_bytes().to_vec())
            .expect("static headers are valid")
    } else {
        builder
            .status(425)
            .header("Content-Type", "text/plain")
            .body(RESTORING_MESSAGE.as_bytes().to_vec())
            .expect("static headers are valid")
    }
}

fn being_restored(app: &AppHandle, attachment_id: &str) -> bool {
    let app = app.clone();
    let attachment_id = attachment_id.to_string();
    std::thread::spawn(move || {
        tauri::async_runtime::block_on(async move {
            let Ok(pool) = crate::db::get_pool(&app) else {
                return false;
            };
            sqlx::query_scalar::<_, bool>(
                "SELECT EXISTS(SELECT 1 FROM vault_restore_journal WHERE attachment_id = $1 AND placed = 0)",
            )
            .bind(&attachment_id)
            .fetch_one(&pool)
            .await
            .unwrap_or(false)
        })
    })
    .join()
    .unwrap_or(false)
}

fn accepts_image(request: &Request<Vec<u8>>) -> bool {
    request
        .headers()
        .get("accept")
        .and_then(|value| value.to_str().ok())
        .is_some_and(|accept| accept.contains("image/"))
}

fn display_source(path: PathBuf, mime_type: String) -> (PathBuf, String) {
    if !display::needs_display_copy(&mime_type) {
        return (path, mime_type);
    }
    match display::ensure_copy(&path, &mime_type) {
        Ok(copy) => (copy, "image/jpeg".to_string()),
        Err(error) => {
            log::warn!("No display copy for {}: {error}", path.display());
            (path, mime_type)
        }
    }
}

fn plain_failure(status: u16, message: String) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header("Content-Type", "text/plain")
        .body(message.into_bytes())
        .unwrap()
}

fn plain_response(
    app: &AppHandle,
    request: &Request<Vec<u8>>,
    attachment_id: &str,
    wants_wav: bool,
) -> Response<Vec<u8>> {
    let handle = app.clone();
    let app = app.clone();
    let attachment_id_owned = attachment_id.to_string();
    let result = std::thread::spawn(move || {
        tauri::async_runtime::block_on(commands::ingest::get_attachment_info(
            &app,
            &attachment_id_owned,
        ))
    })
    .join()
    .unwrap_or_else(|_| Err("Thread panic".to_string()));

    let (file_path, mime_type) = match result {
        Ok(found) => found,
        Err(e) if e == LOCKED_MESSAGE => return locked_response(accepts_image(request)),
        Err(e) => {
            log::error!("Failed to get attachment info: {}", e);
            return plain_failure(404, format!("Attachment not found: {}", e));
        }
    };
    let (file_path, mime_type) = display_source(file_path, mime_type);
    let (source, mime_type) =
        match open_attachment_source(attachment_id, &file_path, &mime_type, wants_wav) {
            Ok(opened) => opened,
            Err(_) if being_restored(&handle, attachment_id) => {
                return restoring_response(accepts_image(request));
            }
            Err(e) => {
                log::error!("Failed to read attachment file: {}", e);
                return plain_failure(404, format!("File not found: {}", e));
            }
        };
    let range_header = request
        .headers()
        .get("range")
        .and_then(|value| value.to_str().ok());
    respond_from_source(&source, &mime_type, range_header)
}

fn respond_from_source(
    source: &AttachmentSource,
    mime_type: &str,
    range_header: Option<&str>,
) -> Response<Vec<u8>> {
    let total = source.len();
    let builder = Response::builder()
        .header("Content-Type", mime_type)
        .header("Cache-Control", "max-age=31536000, immutable")
        .header("Access-Control-Allow-Origin", "*")
        .header(
            "Access-Control-Expose-Headers",
            "Content-Range, Content-Length, Accept-Ranges",
        )
        .header("Accept-Ranges", "bytes");
    let read_failure = |e: String| {
        log::error!("Failed to read attachment file: {}", e);
        plain_failure(404, format!("File not found: {}", e))
    };
    match byte_range::parse_bounded_range(range_header, total) {
        byte_range::RangeOutcome::Whole => match source.read_all() {
            Ok(bytes) => builder.status(200).body(bytes).unwrap(),
            Err(e) => read_failure(e),
        },
        byte_range::RangeOutcome::Partial { start, end } => match source.read_span(start, end) {
            Ok(bytes) => builder
                .status(206)
                .header("Content-Range", format!("bytes {start}-{end}/{total}"))
                .body(bytes)
                .unwrap(),
            Err(e) => read_failure(e),
        },
        byte_range::RangeOutcome::Unsatisfiable => builder
            .status(416)
            .header("Content-Range", format!("bytes */{total}"))
            .body(Vec::new())
            .unwrap(),
    }
}

pub fn handle(app: &AppHandle, request: Request<Vec<u8>>) -> Response<Vec<u8>> {
    let mut budget = request.headers().contains_key("range").then(|| {
        crate::diagnostics::budgets::BudgetGuard::start(
            crate::diagnostics::budgets::Operation::AttachmentRange,
        )
    });
    let response = handle_inner(app, request);
    if let Some(budget) = &mut budget {
        budget.set_bytes(response.body().len());
    }
    response
}

fn handle_inner(app: &AppHandle, request: Request<Vec<u8>>) -> Response<Vec<u8>> {
    derived::note_activity();
    let request_uri = request.uri();
    let attachment_id = extract_attachment_id(request_uri);

    if attachment_id.is_empty() || !attachment_id.chars().all(|c| c.is_ascii_hexdigit()) {
        log::warn!(
            "Invalid attachment request ({} URI characters)",
            request_uri.to_string().len()
        );
        return plain_failure(400, "Invalid attachment ID".to_string());
    }

    let wants_wav = request_uri
        .query()
        .is_some_and(|query| query.split('&').any(|pair| pair == "playback=wav"));
    let wants_thumbnail = request_uri
        .query()
        .is_some_and(|query| query.split('&').any(|pair| pair.starts_with("thumb")));
    let wants_derived = request_uri
        .query()
        .filter(|_| !wants_thumbnail && !wants_wav)
        .and_then(derived::Want::from_query);
    let app = app.clone();
    // The protocol runs on a blocking pool thread (lib.rs), where block_on is allowed.
    let routed = tauri::async_runtime::block_on(async {
        let pool = db::get_pool(&app)?;
        route_attachment(&pool, &SESSIONS, attachment_id, wants_thumbnail)
            .await
            .map_err(|e| e.to_string())
    });

    match routed {
        Err(e) => {
            log::error!("Failed to route attachment: {}", e);
            plain_failure(500, format!("Attachment lookup failed: {}", e))
        }
        Ok(Route::Locked) => locked_response(accepts_image(&request)),
        Ok(Route::Vault { session, media_id }) => {
            vault_session::respond_to_media_request(&app, &request, session, &media_id, wants_wav)
        }
        Ok(Route::Plain) if wants_thumbnail => {
            let response = commands::thumbnails::thumbnail_response(&app, attachment_id);
            if response.status() == 404 && being_restored(&app, attachment_id) {
                return restoring_response(true);
            }
            response
        }
        Ok(Route::Plain) => match wants_derived {
            Some(want) => derived_response(&app, &request, attachment_id, &want),
            None => plain_response(&app, &request, attachment_id, wants_wav),
        },
    }
}

/// `?fit=cover|contain&w=&h=`: the smallest display-sized copy that fills that many device
/// pixels, the original when it is the right picture, or a stand-in while a card's copies are
/// being built. Only plain attachments get here; protected media is answered from its session
/// above and never gets a copy on disk.
fn derived_response(
    app: &AppHandle,
    request: &Request<Vec<u8>>,
    attachment_id: &str,
    want: &derived::Want,
) -> Response<Vec<u8>> {
    let Some((pool, source)) = derived_source(app, attachment_id) else {
        return plain_response(app, request, attachment_id, false);
    };
    let still_plain = || tauri::async_runtime::block_on(derived::is_plain(&pool, &source.hash));
    let picked = match derived::pick(&source, want, &still_plain) {
        derived::Pick::NotYet => {
            if let Some(stand_in) = stand_in_response(app, attachment_id) {
                derived::ask(source.job());
                return stand_in;
            }
            derived::pick_built(&source, want, &still_plain)
        }
        picked => picked,
    };
    match picked {
        derived::Pick::Copy(path) => copy_response(&path)
            .unwrap_or_else(|| plain_response(app, request, attachment_id, false)),
        _ => plain_response(app, request, attachment_id, false),
    }
}

fn derived_source(
    app: &AppHandle,
    attachment_id: &str,
) -> Option<(sqlx::SqlitePool, derived::Source)> {
    let pool = db::get_pool(app).ok()?;
    let root = db::get_attachments_dir(app).ok()?;
    let row: (String, String, String, Option<i64>, Option<i64>) = tauri::async_runtime::block_on(
        sqlx::query_as(
            "SELECT content_hash, mime_type, storage_relpath, width, height
                   FROM attachments WHERE id = $1",
        )
        .bind(attachment_id)
        .fetch_optional(&pool),
    )
    .ok()??;
    let (hash, mime_type, relpath, width, height) = row;
    if !derived::may_derive(&mime_type) {
        return None;
    }
    let source = derived::Source {
        original: root.join(relpath),
        root,
        hash,
        mime_type,
        long_edge: derived::long_edge(width, height),
    };
    Some((pool, source))
}

fn copy_response(path: &Path) -> Option<Response<Vec<u8>>> {
    let content_type = match path.extension().and_then(|ext| ext.to_str()) {
        Some("webp") => "image/webp",
        _ => "image/jpeg",
    };
    let bytes = fs::read(path).ok()?;
    Some(
        Response::builder()
            .status(200)
            .header("Content-Type", content_type)
            .header("Cache-Control", "max-age=31536000, immutable")
            .header("Access-Control-Allow-Origin", "*")
            .body(bytes)
            .expect("static headers are valid"),
    )
}

/// What a card shows while its copies are built: the stored thumbnail, never cached, so the
/// card gets the copy the next time it asks.
fn stand_in_response(app: &AppHandle, attachment_id: &str) -> Option<Response<Vec<u8>>> {
    let mut thumbnail = commands::thumbnails::thumbnail_response(app, attachment_id);
    if thumbnail.status() != 200 {
        return None;
    }
    uncached(&mut thumbnail);
    Some(thumbnail)
}

fn uncached(response: &mut Response<Vec<u8>>) {
    response.headers_mut().insert(
        tauri::http::header::CACHE_CONTROL,
        tauri::http::HeaderValue::from_static("no-store"),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip_source(length: usize) -> (tempfile::TempDir, AttachmentSource) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("clip.mp4");
        fs::write(
            &path,
            (0..length).map(|i| (i % 251) as u8).collect::<Vec<u8>>(),
        )
        .unwrap();
        let source = AttachmentSource::open_file(&path).unwrap();
        (dir, source)
    }

    fn header<'a>(response: &'a Response<Vec<u8>>, name: &str) -> &'a str {
        response.headers().get(name).unwrap().to_str().unwrap()
    }

    #[test]
    fn no_range_answers_200_with_the_whole_file() {
        let (_dir, source) = clip_source(1000);
        let response = respond_from_source(&source, "video/mp4", None);
        assert_eq!(response.status(), 200);
        assert_eq!(response.body().len(), 1000);
        assert_eq!(header(&response, "accept-ranges"), "bytes");
        assert_eq!(
            header(&response, "access-control-expose-headers"),
            "Content-Range, Content-Length, Accept-Ranges"
        );
    }

    #[test]
    fn empty_file_answers_200_with_no_body() {
        let (_dir, source) = clip_source(0);
        let response = respond_from_source(&source, "video/mp4", None);
        assert_eq!(response.status(), 200);
        assert!(response.body().is_empty());
    }

    #[test]
    fn middle_range_answers_206_with_only_those_bytes() {
        let (_dir, source) = clip_source(1000);
        let response = respond_from_source(&source, "video/mp4", Some("bytes=300-399"));
        assert_eq!(response.status(), 206);
        assert_eq!(header(&response, "content-range"), "bytes 300-399/1000");
        assert_eq!(response.body().len(), 100);
        assert_eq!(response.body()[0], (300 % 251) as u8);
    }

    #[test]
    fn last_byte_answers_206_with_one_byte() {
        let (_dir, source) = clip_source(1000);
        let response = respond_from_source(&source, "video/mp4", Some("bytes=999-"));
        assert_eq!(response.status(), 206);
        assert_eq!(header(&response, "content-range"), "bytes 999-999/1000");
        assert_eq!(response.body(), &vec![(999 % 251) as u8]);
    }

    #[test]
    fn open_ended_range_answers_at_most_the_stream_span() {
        let length = byte_range::OPEN_SPAN_BYTES * 2 + 7;
        let (_dir, source) = clip_source(length);
        let response = respond_from_source(&source, "video/mp4", Some("bytes=0-"));
        assert_eq!(response.status(), 206);
        assert_eq!(response.body().len(), byte_range::OPEN_SPAN_BYTES);
        assert_eq!(
            header(&response, "content-range"),
            format!("bytes 0-{}/{length}", byte_range::OPEN_SPAN_BYTES - 1)
        );

        let resume = byte_range::OPEN_SPAN_BYTES * 2;
        let response = respond_from_source(&source, "video/mp4", Some(&format!("bytes={resume}-")));
        assert_eq!(response.status(), 206);
        assert_eq!(
            header(&response, "content-range"),
            format!("bytes {resume}-{}/{length}", length - 1)
        );
        assert_eq!(response.body().len(), 7);
        assert_eq!(response.body()[0], (resume % 251) as u8);
    }

    #[test]
    fn closed_range_larger_than_the_stream_span_answers_whole() {
        let length = byte_range::OPEN_SPAN_BYTES * 2;
        let (_dir, source) = clip_source(length);
        let end = 500 + byte_range::OPEN_SPAN_BYTES + 99;
        let response = respond_from_source(&source, "video/mp4", Some(&format!("bytes=500-{end}")));
        assert_eq!(response.status(), 206);
        assert_eq!(response.body().len(), byte_range::OPEN_SPAN_BYTES + 100);
        assert_eq!(
            header(&response, "content-range"),
            format!("bytes 500-{end}/{length}")
        );
    }

    #[test]
    fn suffix_range_answers_from_its_start() {
        let (_dir, source) = clip_source(1000);
        let response = respond_from_source(&source, "application/pdf", Some("bytes=-100"));
        assert_eq!(response.status(), 206);
        assert_eq!(header(&response, "content-range"), "bytes 900-999/1000");
        assert_eq!(response.body().len(), 100);
    }

    #[test]
    fn range_on_an_empty_file_answers_416() {
        let (_dir, source) = clip_source(0);
        let response = respond_from_source(&source, "video/mp4", Some("bytes=0-"));
        assert_eq!(response.status(), 416);
        assert_eq!(header(&response, "content-range"), "bytes */0");
        assert!(response.body().is_empty());
    }

    #[test]
    fn no_range_still_answers_200_with_a_file_larger_than_the_cap() {
        let length = byte_range::OPEN_SPAN_BYTES + 10;
        let (_dir, source) = clip_source(length);
        let response = respond_from_source(&source, "image/jpeg", None);
        assert_eq!(response.status(), 200);
        assert_eq!(response.body().len(), length);
    }

    #[test]
    fn start_past_the_end_answers_416() {
        let (_dir, source) = clip_source(1000);
        let response = respond_from_source(&source, "video/mp4", Some("bytes=1000-"));
        assert_eq!(response.status(), 416);
        assert_eq!(header(&response, "content-range"), "bytes */1000");
        assert!(response.body().is_empty());
    }

    #[test]
    fn converted_audio_in_memory_answers_ranges_too() {
        let source = AttachmentSource::Memory(Arc::new((0..100u8).collect()));
        let response = respond_from_source(&source, "audio/wav", Some("bytes=10-19"));
        assert_eq!(response.status(), 206);
        assert_eq!(response.body(), &(10..20u8).collect::<Vec<u8>>());
    }

    #[test]
    fn a_stand_in_is_never_cached() {
        let (_dir, source) = clip_source(10);
        let mut response = respond_from_source(&source, "image/jpeg", None);
        uncached(&mut response);
        assert_eq!(header(&response, "cache-control"), "no-store");
        assert_eq!(response.body().len(), 10);
    }

    #[test]
    fn file_that_vanished_answers_404() {
        let (dir, source) = clip_source(1000);
        drop(dir);
        let response = respond_from_source(&source, "video/mp4", Some("bytes=0-9"));
        assert_eq!(response.status(), 404);
    }
}
