use crate::db;
use crate::enrichment;
use crate::media::{capture_date, display};
use crate::privacy::{self, LocationChoice};
use crate::storage_paths::{attachment_relpath, thumbnail_relpath};
use crate::structs::{IngestInput, IngestResult};
use crate::thumbnail_hash;
use base64::{engine::general_purpose, Engine as _};
use image::{DynamicImage, ImageReader};
use sha2::{Digest, Sha256};
use sqlx::{FromRow, Row};
use std::fs;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

const THUMB_MAX_DIMENSION: u32 = 400;
pub(crate) const MAX_PATH_INGEST_BYTES: u64 = 500 * 1024 * 1024;

#[derive(Debug, FromRow)]
pub(crate) struct StoredAttachment {
    pub id: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

#[derive(Default)]
pub(crate) struct PreparedAttachment {
    width: Option<u32>,
    height: Option<u32>,
    display: Option<display::DisplayCopy>,
    thumbnail: Option<(Vec<u8>, u32, u32)>,
}

pub(crate) fn is_thumbnail_supported(mime_type: &str) -> bool {
    matches!(
        mime_type,
        "image/jpeg" | "image/png" | "image/webp" | "image/gif" | "image/bmp" | "image/tiff"
    ) || display::is_container_format(mime_type)
}

pub(crate) fn memory_type_for_mime(mime_type: &str) -> &'static str {
    if mime_type.starts_with("image/") {
        "image"
    } else if mime_type.starts_with("video/") {
        "video"
    } else if mime_type.starts_with("audio/") {
        "audio"
    } else if matches!(
        mime_type,
        "application/pdf"
            | "application/msword"
            | "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
            | "application/vnd.ms-excel"
            | "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
            | "application/vnd.ms-powerpoint"
            | "application/vnd.openxmlformats-officedocument.presentationml.presentation"
    ) {
        "document"
    } else {
        "file"
    }
}

// Placeholder for future document text extraction.
// TODO: implement using crates like `pdf-extract` (PDF), `docx-rs` (DOCX), `calamine` (XLSX).
#[allow(unused_variables)]
fn extract_document_text(_bytes: &[u8], _mime_type: &str) -> Option<String> {
    None
}

fn generate_id() -> String {
    uuid::Uuid::new_v4().to_string().replace("-", "")
}

pub(crate) fn compute_hash(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

fn get_local_data_path(app: &AppHandle, path: &str) -> Result<PathBuf, String> {
    app.path()
        .app_local_data_dir()
        .map_err(|e| format!("Failed to get app local data dir: {}", e))
        .map(|p| p.join(path))
}

fn get_config_path(app: &AppHandle, path: &str) -> Result<PathBuf, String> {
    app.path()
        .app_config_dir()
        .map_err(|e| format!("Failed to get app config dir: {}", e))
        .map(|p| p.join(path))
}

pub(crate) fn thumbnail_from_image(img: &DynamicImage) -> Result<(Vec<u8>, u32, u32), String> {
    let thumb = img.thumbnail(THUMB_MAX_DIMENSION, THUMB_MAX_DIMENSION);
    let (width, height) = (thumb.width(), thumb.height());

    let mut thumb_bytes: Vec<u8> = Vec::new();
    let mut cursor = Cursor::new(&mut thumb_bytes);
    thumb
        .write_to(&mut cursor, image::ImageFormat::WebP)
        .map_err(|e| format!("Failed to encode thumbnail: {}", e))?;

    Ok((thumb_bytes, width, height))
}

pub(crate) fn generate_thumbnail(
    bytes: &[u8],
    mime_type: &str,
) -> Result<(Vec<u8>, u32, u32), String> {
    thumbnail_from_image(&display::decode(bytes, mime_type)?)
}

async fn prepare_display(
    bytes: &[u8],
    mime_type: &str,
) -> Option<(DynamicImage, display::DisplayCopy)> {
    if !display::needs_display_copy(mime_type) {
        return None;
    }
    let owned = bytes.to_vec();
    let mime = mime_type.to_string();
    let started = std::time::Instant::now();
    let prepared = tokio::task::spawn_blocking(move || display::prepare(&owned, &mime))
        .await
        .map_err(|e| format!("Display copy task failed: {e}"))
        .and_then(|result| result);
    match prepared {
        Ok((image, copy)) => {
            log::info!(
                "display copy mime={} {}x{} {}B in {} ms",
                mime_type,
                copy.width,
                copy.height,
                copy.jpeg.len(),
                started.elapsed().as_millis()
            );
            Some((image, copy))
        }
        Err(error) => {
            log::warn!("No display copy for {mime_type}: {error}");
            None
        }
    }
}

pub(crate) async fn prepare_attachment(bytes: &[u8], mime_type: &str) -> PreparedAttachment {
    let display = prepare_display(bytes, mime_type).await;
    let (width, height) = match &display {
        Some((_, copy)) => (Some(copy.width), Some(copy.height)),
        None if is_thumbnail_supported(mime_type) && !display::is_container_format(mime_type) => {
            ImageReader::new(Cursor::new(bytes))
                .with_guessed_format()
                .ok()
                .and_then(|reader| reader.into_dimensions().ok())
                .unzip()
        }
        None => (None, None),
    };
    let thumbnail = if is_thumbnail_supported(mime_type) {
        let generated = match &display {
            Some((image, _)) => thumbnail_from_image(image),
            None => generate_thumbnail(bytes, mime_type),
        };
        match generated {
            Ok(thumbnail) => Some(thumbnail),
            Err(error) => {
                log::warn!("Failed to generate thumbnail: {error}");
                None
            }
        }
    } else {
        None
    };
    PreparedAttachment {
        width,
        height,
        display: display.map(|(_, copy)| copy),
        thumbnail,
    }
}

async fn insert_attachment(
    conn: &mut sqlx::SqliteConnection,
    prepared: &PreparedAttachment,
    hash: &str,
    mime_type: &str,
    byte_size: u64,
    original_name: Option<&str>,
) -> Result<StoredAttachment, String> {
    let attachment_id = generate_id();
    sqlx::query(
        r#"INSERT INTO attachments (id, content_hash, mime_type, byte_size, width, height, original_name, storage_relpath)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8)"#,
    )
    .bind(&attachment_id)
    .bind(hash)
    .bind(mime_type)
    .bind(byte_size as i64)
    .bind(prepared.width)
    .bind(prepared.height)
    .bind(original_name.unwrap_or_default())
    .bind(attachment_relpath(hash, mime_type))
    .execute(&mut *conn)
    .await
    .map_err(|e| format!("Failed to insert attachment: {e}"))?;

    if let Some((bytes, width, height)) = &prepared.thumbnail {
        sqlx::query(
            r#"INSERT INTO attachment_thumbs (attachment_id, mime_type, byte_size, width, height, storage_relpath, content_sha256)
            VALUES ($1, $2, $3, $4, $5, $6, $7)"#,
        )
        .bind(&attachment_id)
        .bind("image/webp")
        .bind(bytes.len() as i64)
        .bind(width)
        .bind(height)
        .bind(thumbnail_relpath(hash))
        .bind(thumbnail_hash::of_bytes(bytes))
        .execute(conn)
        .await
        .map_err(|e| format!("Failed to insert thumbnail: {e}"))?;
    }

    Ok(StoredAttachment {
        id: attachment_id,
        width: prepared.width,
        height: prepared.height,
    })
}

/// The original file for a new attachment: bytes in RAM, or a file on disk copied without buffering.
#[derive(Clone, Copy)]
pub(crate) enum AttachmentSource<'a> {
    Bytes(&'a [u8]),
    File(&'a Path),
}

impl AttachmentSource<'_> {
    fn write_to(self, destination: &Path) -> std::io::Result<()> {
        match self {
            Self::Bytes(bytes) => {
                crate::vault_files::create_for_writing(destination)?.write_all(bytes)
            }
            Self::File(path) => {
                let mut source = fs::File::open(path)?;
                let mut file = crate::vault_files::create_for_writing(destination)?;
                std::io::copy(&mut source, &mut file).map(|_| ())
            }
        }
    }
}

/// Library files a write transaction created; removed on drop unless the transaction committed.
pub(crate) struct CreatedFiles {
    attachments: PathBuf,
    relpaths: Vec<String>,
}

impl CreatedFiles {
    fn new(attachments: &Path) -> Self {
        Self {
            attachments: attachments.to_path_buf(),
            relpaths: Vec::new(),
        }
    }

    fn committed(&mut self) {
        self.relpaths.clear();
    }
}

impl Drop for CreatedFiles {
    fn drop(&mut self) {
        for relpath in self.relpaths.drain(..) {
            if let Err(error) =
                crate::vault_files::remove_file_and_empty_parents(&self.attachments, &relpath)
            {
                log::warn!("Failed to clean up an uncommitted attachment: {error}");
            }
        }
    }
}

fn write_attachment_files(
    attachments: &Path,
    prepared: &PreparedAttachment,
    hash: &str,
    mime_type: &str,
    source: AttachmentSource<'_>,
) -> Result<CreatedFiles, String> {
    let mut created = CreatedFiles::new(attachments);
    let mut destination = |relpath: String| {
        let path = attachments.join(&relpath);
        if !path.exists() {
            created.relpaths.push(relpath);
        }
        path
    };
    source
        .write_to(&destination(attachment_relpath(hash, mime_type)))
        .map_err(|e| format!("Failed to write attachment file: {e}"))?;
    if let Some(copy) = &prepared.display {
        display::write_copy(
            &destination(crate::storage_paths::display_relpath(hash)),
            copy,
        )?;
    }
    if let Some((thumb, _, _)) = &prepared.thumbnail {
        crate::vault_files::create_for_writing(&destination(thumbnail_relpath(hash)))
            .and_then(|mut file| file.write_all(thumb))
            .map_err(|e| format!("Failed to write thumbnail: {e}"))?;
    }
    Ok(created)
}

async fn create_new_attachment(
    pool: &sqlx::SqlitePool,
    attachments_dir: &PathBuf,
    bytes: &[u8],
    hash: &str,
    mime_type: &str,
    byte_size: u64,
    original_name: Option<&str>,
) -> Result<(String, Option<u32>, Option<u32>), String> {
    let input = IngestInput {
        bytes_base64: String::new(),
        original_name: original_name.map(str::to_owned),
        mime_type: mime_type.to_owned(),
        create_memory: false,
        location_choice: None,
        space_id: None,
    };
    let imported =
        store_import(pool, &input, bytes, attachments_dir, hash, byte_size, None).await?;
    Ok((imported.attachment_id, imported.width, imported.height))
}

#[tauri::command]
pub async fn ingest_file(app: AppHandle, input: IngestInput) -> Result<IngestResult, String> {
    let bytes = general_purpose::STANDARD
        .decode(&input.bytes_base64)
        .map_err(|e| format!("Failed to decode file bytes: {}", e))?;

    ingest_bytes(&app, input, bytes).await
}

#[tauri::command]
pub async fn ingest_path(
    app: AppHandle,
    path: String,
    create_memory: bool,
    location_choice: Option<LocationChoice>,
    space_id: Option<String>,
) -> Result<IngestResult, String> {
    let source = tokio::task::spawn_blocking(move || read_source_file(Path::new(&path)))
        .await
        .map_err(|e| format!("Failed to read file: {}", e))??;

    log::info!(
        "ingest_path mime={} size={}B",
        source.mime_type,
        source.bytes.len()
    );

    let input = IngestInput {
        bytes_base64: String::new(),
        original_name: Some(source.name),
        mime_type: source.mime_type,
        create_memory,
        location_choice,
        space_id,
    };
    ingest_bytes(&app, input, source.bytes).await
}

#[tauri::command]
pub async fn ingest_document(
    app: AppHandle,
    uri: String,
    name: String,
    mime_type: String,
    create_memory: bool,
    location_choice: Option<LocationChoice>,
    space_id: Option<String>,
) -> Result<IngestResult, String> {
    let read_uri = uri.clone();
    let bytes = tauri::async_runtime::spawn_blocking(move || {
        super::document_files::read_all(&read_uri, MAX_PATH_INGEST_BYTES)
    })
    .await
    .map_err(|error| error.to_string())?;
    let result = match bytes {
        Ok(bytes) => {
            ingest_bytes(
                &app,
                IngestInput {
                    bytes_base64: String::new(),
                    original_name: Some(name),
                    mime_type,
                    create_memory,
                    location_choice,
                    space_id,
                },
                bytes,
            )
            .await
        }
        Err(error) => Err(error),
    };
    if let Err(error) = &result {
        log::warn!("Document import failed uri={uri}: {error}");
    }
    result
}

async fn prepare_import(
    pool: &sqlx::SqlitePool,
    bytes: Vec<u8>,
    mime_type: &str,
    location_choice: Option<LocationChoice>,
) -> Result<(Vec<u8>, Option<i64>), String> {
    if bytes.is_empty() {
        log::warn!("Import rejected: empty read mime={mime_type}");
        return Err(super::document_files::EMPTY_DOCUMENT.into());
    }
    let capture_date = capture_date::capture_date_ms(&bytes, mime_type);
    let prepared = privacy::prepare_for_storage(pool, bytes, mime_type, location_choice).await?;
    Ok((prepared, capture_date))
}

async fn ingest_bytes(
    app: &AppHandle,
    mut input: IngestInput,
    bytes: Vec<u8>,
) -> Result<IngestResult, String> {
    input.mime_type =
        crate::media::mime::resolve_mime_type(input.original_name.as_deref(), &input.mime_type);
    let attachments_dir = get_local_data_path(app, "attachments")?;
    let pool = db::get_pool(app)?;
    let (bytes, capture_date) =
        prepare_import(&pool, bytes, &input.mime_type, input.location_choice).await?;
    let hash = compute_hash(&bytes);
    let byte_size = bytes.len() as u64;

    ingest_file_inner(
        app,
        &pool,
        input,
        &bytes,
        &attachments_dir,
        &hash,
        byte_size,
        capture_date,
    )
    .await
}

pub(crate) struct SourceFile {
    pub(crate) bytes: Vec<u8>,
    pub(crate) name: String,
    pub(crate) mime_type: String,
}

pub(crate) fn read_source_file(path: &Path) -> Result<SourceFile, String> {
    if !path.is_absolute() {
        return Err(format!("Not an absolute path: {}", path.display()));
    }

    let metadata =
        fs::metadata(path).map_err(|e| format!("Cannot read {}: {}", path.display(), e))?;
    if !metadata.is_file() {
        return Err(format!("Not a regular file: {}", path.display()));
    }
    if metadata.len() > MAX_PATH_INGEST_BYTES {
        return Err(format!(
            "{} is {:.0} MB, which exceeds the {} MB import limit",
            path.display(),
            metadata.len() as f64 / 1_048_576.0,
            MAX_PATH_INGEST_BYTES / 1_048_576
        ));
    }

    let bytes = fs::read(path).map_err(|e| format!("Cannot read {}: {}", path.display(), e))?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_string());
    let mime_type = mime_type_from_extension(path).to_string();

    Ok(SourceFile {
        bytes,
        name,
        mime_type,
    })
}

pub(crate) fn mime_type_from_extension(path: &Path) -> &'static str {
    let extension = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "heic" => "image/heic",
        "heif" => "image/heif",
        "avif" => "image/avif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "svg" => "image/svg+xml",
        "tif" | "tiff" => "image/tiff",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "avi" => "video/x-msvideo",
        "mkv" => "video/x-matroska",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" | "opus" => "audio/ogg",
        "m4a" => "audio/mp4",
        "aac" => "audio/aac",
        "flac" => "audio/flac",
        "aif" | "aiff" => "audio/aiff",
        "pdf" => "application/pdf",
        "zip" => "application/zip",
        "tar" => "application/x-tar",
        "gz" => "application/gzip",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "ppt" => "application/vnd.ms-powerpoint",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "json" => "application/json",
        "txt" => "text/plain",
        "html" => "text/html",
        "css" => "text/css",
        "js" => "text/javascript",
        "md" => "text/markdown",
        _ => "application/octet-stream",
    }
}

pub(crate) async fn find_attachment<'e>(
    executor: impl sqlx::SqliteExecutor<'e>,
    hash: &str,
) -> Result<Option<StoredAttachment>, String> {
    sqlx::query_as("SELECT id, width, height FROM attachments WHERE content_hash = $1")
        .bind(hash)
        .fetch_optional(executor)
        .await
        .map_err(|e| format!("Failed to query existing attachment: {e}"))
}

/// A plain copy staged for an existing attachment whose file is missing; removed on drop unless placed.
pub(crate) struct StagedRestore {
    relpath: String,
    staged: CreatedFiles,
    /// A sibling `.part` file when no vault hold was released; `None` stages in `vault/restore/<id>`.
    part: Option<PathBuf>,
}

async fn stage_reimported_plain_file(
    conn: &mut sqlx::SqliteConnection,
    attachments: &Path,
    attachment_id: &str,
    source: AttachmentSource<'_>,
) -> Result<Option<StagedRestore>, String> {
    let relpath: String =
        sqlx::query_scalar("SELECT storage_relpath FROM attachments WHERE id = $1")
            .bind(attachment_id)
            .fetch_one(&mut *conn)
            .await
            .map_err(|error| error.to_string())?;
    let held = crate::vault_locks::attachment_lock(&mut *conn, attachment_id)
        .await
        .map_err(|error| error.to_string())?
        .is_locked();
    let target = attachments.join(&relpath);
    if !held && target.is_file() {
        return Ok(None);
    }
    // Without a hold, a committed restore may still own vault/restore/<id> until it is placed.
    let (path, part) = if held {
        (
            crate::vault_files::restore_path(attachments, attachment_id)?,
            None,
        )
    } else {
        let part = crate::vault_write::restore_journal::part_path(&target);
        (part.clone(), Some(part))
    };
    sqlx::query("DELETE FROM held_attachments WHERE attachment_id = $1")
        .bind(attachment_id)
        .execute(&mut *conn)
        .await
        .map_err(|error| error.to_string())?;
    crate::vault_locks::forget_scheduled_scrub(conn, &relpath)
        .await
        .map_err(|error| error.to_string())?;
    let mut staged = CreatedFiles::new(attachments);
    staged.relpaths.push(
        path.strip_prefix(attachments)
            .map_err(|error| error.to_string())?
            .to_string_lossy()
            .into_owned(),
    );
    source.write_to(&path).map_err(|error| error.to_string())?;
    Ok(Some(StagedRestore {
        relpath,
        staged,
        part,
    }))
}

pub(crate) fn finish_attachment_restore(
    attachments: &Path,
    attachment_id: &str,
    restore: Option<StagedRestore>,
) -> Result<(), String> {
    let Some(mut restore) = restore else {
        return Ok(());
    };
    match &restore.part {
        None => {
            restore.staged.committed();
            crate::vault_files::place_restored(attachments, attachment_id, &restore.relpath)?;
        }
        Some(part) => {
            let target = attachments.join(&restore.relpath);
            // An existing target holds the same content-addressed bytes; dropping `staged` removes the part.
            if target.is_file() {
                return Ok(());
            }
            match fs::rename(part, &target) {
                Ok(()) => restore.staged.committed(),
                Err(_) if target.is_file() => return Ok(()),
                Err(error) => return Err(error.to_string()),
            }
            crate::vault_files::sync_parent(&target).map_err(|error| error.to_string())?;
        }
    }
    log::info!("Restored a plain attachment from a new import attachment={attachment_id}");
    Ok(())
}

async fn insert_import_memory(
    conn: &mut sqlx::SqliteConnection,
    input: &IngestInput,
    bytes: &[u8],
    byte_size: u64,
    capture_date: Option<i64>,
) -> Result<String, String> {
    let memory_id = generate_id();
    let memory_type = memory_type_for_mime(&input.mime_type);
    let is_media = matches!(memory_type, "image" | "video" | "audio");

    if is_media {
        sqlx::query(
            r#"INSERT INTO memories (id, type, date_at, date_source)
            VALUES ($1, $2, COALESCE($3, unixepoch() * 1000), CASE WHEN $3 IS NULL THEN 'saved' ELSE 'capture' END)"#,
        )
        .bind(&memory_id)
        .bind(memory_type)
        .bind(capture_date)
        .execute(&mut *conn)
        .await
        .map_err(|e| format!("Failed to create memory: {}", e))?;
    } else {
        // Build payload_json with file metadata so UI components can display name/size/mime.
        let name = input.original_name.as_deref().unwrap_or("file").to_string();
        let payload = format!(
            r#"{{"name":{},"size":{},"mime_type":{}}}"#,
            serde_json::to_string(&name).unwrap_or_else(|_| "\"file\"".to_string()),
            byte_size,
            serde_json::to_string(&input.mime_type).unwrap_or_else(|_| "\"\"".to_string()),
        );

        // Extract text content for search/preview (currently a stub — returns None).
        let description = extract_document_text(bytes, &input.mime_type);

        sqlx::query(
            "INSERT INTO memories (id, type, title, description, payload_json) VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(&memory_id)
        .bind(memory_type)
        .bind(&input.original_name)
        .bind(description)
        .bind(&payload)
        .execute(&mut *conn)
        .await
        .map_err(|e| format!("Failed to create memory: {}", e))?;

        log::debug!("created {} memory={}", memory_type, memory_id);
    }

    if let Some(space_id) = &input.space_id {
        use super::spaces::automatic::{hand_edit_in, HandEdit};
        hand_edit_in(
            conn,
            space_id,
            std::slice::from_ref(&memory_id),
            HandEdit::Add,
        )
        .await?;
        let landed: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM space_memories WHERE space_id = ? AND memory_id = ?)",
        )
        .bind(space_id)
        .bind(&memory_id)
        .fetch_one(&mut *conn)
        .await
        .map_err(|error| error.to_string())?;
        if !landed {
            return Err("Couldn't add the file to this space".into());
        }
    }
    Ok(memory_id)
}

async fn link_import_attachment(
    conn: &mut sqlx::SqliteConnection,
    memory_id: &str,
    attachment_id: &str,
) -> Result<(), String> {
    sqlx::query("INSERT INTO memory_attachments (memory_id, attachment_id) VALUES ($1, $2)")
        .bind(memory_id)
        .bind(attachment_id)
        .execute(conn)
        .await
        .map_err(|e| format!("Failed to link memory to attachment: {e}"))?;
    Ok(())
}

pub(crate) struct AttachmentWrite {
    pub stored: StoredAttachment,
    pub new_file: bool,
    restored: Option<StagedRestore>,
    created: Option<CreatedFiles>,
}

impl AttachmentWrite {
    /// Call right after the transaction commits: keeps the new files and places a restored one.
    pub fn committed(&mut self, attachments: &Path) -> Result<(), String> {
        if let Some(created) = &mut self.created {
            created.committed();
        }
        finish_attachment_restore(attachments, &self.stored.id, self.restored.take())
    }
}

/// Inserts the attachment row and files for `source`, or reuses the stored copy of the same hash.
/// Files it creates are removed again if the result drops before `committed`.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn store_attachment(
    conn: &mut sqlx::SqliteConnection,
    attachments: &Path,
    prepared: Option<PreparedAttachment>,
    source: AttachmentSource<'_>,
    hash: &str,
    mime_type: &str,
    byte_size: u64,
    original_name: Option<&str>,
) -> Result<AttachmentWrite, String> {
    if let Some(existing) = find_attachment(&mut *conn, hash).await? {
        let restored = stage_reimported_plain_file(conn, attachments, &existing.id, source).await?;
        return Ok(AttachmentWrite {
            stored: existing,
            new_file: false,
            restored,
            created: None,
        });
    }
    let prepared = match (prepared, source) {
        (Some(prepared), _) => prepared,
        (None, AttachmentSource::Bytes(bytes)) => prepare_attachment(bytes, mime_type).await,
        (None, AttachmentSource::File(_)) => PreparedAttachment::default(),
    };
    let stored =
        insert_attachment(conn, &prepared, hash, mime_type, byte_size, original_name).await?;
    let created = write_attachment_files(attachments, &prepared, hash, mime_type, source)?;
    Ok(AttachmentWrite {
        stored,
        new_file: true,
        restored: None,
        created: Some(created),
    })
}

pub(crate) async fn store_import(
    pool: &sqlx::SqlitePool,
    input: &IngestInput,
    bytes: &[u8],
    attachments: &Path,
    hash: &str,
    byte_size: u64,
    capture_date: Option<i64>,
) -> Result<IngestResult, String> {
    let prepared = if find_attachment(pool, hash).await?.is_none() {
        Some(prepare_attachment(bytes, &input.mime_type).await)
    } else {
        None
    };
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|e| e.to_string())?;
    let memory_id = if input.create_memory {
        Some(insert_import_memory(&mut tx, input, bytes, byte_size, capture_date).await?)
    } else {
        None
    };

    let mut write = store_attachment(
        &mut tx,
        attachments,
        prepared,
        AttachmentSource::Bytes(bytes),
        hash,
        &input.mime_type,
        byte_size,
        input.original_name.as_deref(),
    )
    .await?;
    if let Some(id) = &memory_id {
        link_import_attachment(&mut tx, id, &write.stored.id).await?;
    }
    tx.commit().await.map_err(|e| e.to_string())?;
    write.committed(attachments)?;
    let AttachmentWrite {
        stored, new_file, ..
    } = write;

    if new_file {
        log::debug!(
            "stored attachment={} mime={} size={}B",
            stored.id,
            input.mime_type,
            byte_size
        );
        crate::media::derived::enqueue(crate::media::derived::Job {
            hash: hash.to_string(),
            mime_type: input.mime_type.clone(),
            long_edge: stored.width.zip(stored.height).map(|(w, h)| w.max(h)),
        });
    }
    Ok(IngestResult {
        attachment_id: stored.id,
        hash: hash.to_string(),
        mime_type: input.mime_type.clone(),
        byte_size,
        width: stored.width,
        height: stored.height,
        memory_id,
    })
}

#[allow(clippy::too_many_arguments)]
async fn ingest_file_inner(
    app: &AppHandle,
    pool: &sqlx::SqlitePool,
    input: IngestInput,
    bytes: &[u8],
    attachments_dir: &PathBuf,
    hash: &str,
    byte_size: u64,
    capture_date: Option<i64>,
) -> Result<IngestResult, String> {
    let imported = store_import(
        pool,
        &input,
        bytes,
        attachments_dir,
        hash,
        byte_size,
        capture_date,
    )
    .await?;
    if let Some(memory_id) = &imported.memory_id {
        if input.space_id.is_some() {
            crate::automatic_spaces::runtime::wake(app);
        }

        let settings = enrichment::load_settings(pool).await.unwrap_or_default();
        let job_types = enrichment::job_types_for_import(&settings, &input.mime_type, || {
            crate::secrets::openrouter_api_key(app)
                .ok()
                .flatten()
                .is_some()
        });
        if enrichment::analysis_enabled() && !job_types.is_empty() && settings.auto_enrich_on_import
        {
            match enrichment::create_jobs(pool, memory_id, &job_types).await {
                Ok(_) => app
                    .state::<enrichment::background::EnrichmentRunner>()
                    .wake(),
                Err(e) => log::warn!(
                    "Failed to create enrichment jobs for memory {}: {}",
                    memory_id,
                    e
                ),
            }
        }
    }

    Ok(imported)
}

#[tauri::command]
pub async fn link_memory_attachment(
    app: AppHandle,
    memory_id: String,
    attachment_id: String,
    position: Option<i32>,
) -> Result<(), String> {
    let pool = db::get_pool(&app)?;

    sqlx::query(
        "INSERT OR IGNORE INTO memory_attachments (memory_id, attachment_id, position) VALUES (?, ?, ?)",
    )
    .bind(&memory_id)
    .bind(&attachment_id)
    .bind(position)
    .execute(&pool)
    .await
    .map_err(|e| format!("Failed to link memory to attachment: {}", e))?;

    Ok(())
}

#[tauri::command]
pub async fn replace_attachment_bytes(
    app: AppHandle,
    attachment_id: String,
    bytes_base64: String,
    mime_type: String,
) -> Result<(), String> {
    let bytes = general_purpose::STANDARD
        .decode(bytes_base64.as_bytes())
        .map_err(|e| format!("Failed to decode attachment bytes: {}", e))?;

    let pool = db::get_pool(&app)?;
    let attachments_dir = db::get_attachments_dir(&app)?;
    replace_bytes(&pool, &attachments_dir, &attachment_id, &bytes, &mime_type).await
}

pub(crate) async fn replace_bytes(
    pool: &sqlx::SqlitePool,
    attachments_dir: &Path,
    attachment_id: &str,
    bytes: &[u8],
    mime_type: &str,
) -> Result<(), String> {
    crate::vault_locks::ensure_attachment_open(pool, attachment_id).await?;

    let existing = sqlx::query(
        "SELECT content_hash, storage_relpath, mime_type FROM attachments WHERE id = $1",
    )
    .bind(attachment_id)
    .fetch_optional(pool)
    .await
    .map_err(|e| format!("Failed to load attachment {}: {}", attachment_id, e))?;

    let Some(row) = existing else {
        return Err(format!("Attachment {} not found", attachment_id));
    };
    if mime_type == "application/pdf" || row.get::<String, _>("mime_type") == "application/pdf" {
        return Err("Original PDFs are immutable; save an annotation layer instead".to_string());
    }
    let old_hash: String = row.get("content_hash");
    let old_relpath: String = row.get("storage_relpath");

    let new_hash = compute_hash(bytes);
    if new_hash == old_hash {
        return Ok(());
    }

    let new_relpath = attachment_relpath(&new_hash, mime_type);
    let new_full_path = attachments_dir.join(&new_relpath);

    // If another attachment already owns these exact bytes, the file is already
    // on disk — only write when there's no such collision.
    let collision: Option<(String,)> =
        sqlx::query_as("SELECT id FROM attachments WHERE content_hash = $1 AND id != $2")
            .bind(&new_hash)
            .bind(attachment_id)
            .fetch_optional(pool)
            .await
            .map_err(|e| format!("Failed to check hash collision: {}", e))?;

    if collision.is_none() {
        if let Some(parent) = new_full_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create storage directory: {}", e))?;
        }
        fs::write(&new_full_path, bytes)
            .map_err(|e| format!("Failed to write attachment file: {}", e))?;
    }

    sqlx::query(
        "UPDATE attachments SET content_hash = $1, byte_size = $2, storage_relpath = $3, mime_type = $4 WHERE id = $5",
    )
    .bind(&new_hash)
    .bind(bytes.len() as i64)
    .bind(&new_relpath)
    .bind(mime_type)
    .bind(attachment_id)
    .execute(pool)
    .await
    .map_err(|e| format!("Failed to update attachment row: {}", e))?;

    if !is_thumbnail_supported(mime_type) {
        super::thumbnails::remove_card_thumbnail(pool, attachments_dir, attachment_id).await?;
    }

    // Remove the old file only if nothing else still references that hash.
    let old_refs: (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM attachments WHERE content_hash = $1")
            .bind(&old_hash)
            .fetch_one(pool)
            .await
            .map_err(|e| format!("Failed to count old attachment refs: {}", e))?;

    let old_held = crate::sync::snapshots::holds::is_held(pool, &old_hash)
        .await
        .map_err(|e| format!("Failed to check safety copies: {e}"))?;
    if old_refs.0 == 0 && old_relpath != new_relpath && !old_held {
        let old_full_path = attachments_dir.join(&old_relpath);
        if let Err(e) = fs::remove_file(&old_full_path) {
            log::warn!(
                "Failed to remove old attachment file {}: {}",
                old_relpath,
                e
            );
        }
    }

    log::info!(
        "replaced attachment={} new_hash={} size={}B",
        attachment_id,
        new_hash,
        bytes.len()
    );

    Ok(())
}

pub struct VoiceRecordingMeta<'a> {
    pub duration_ms: i64,
    pub sample_rate: u32,
    pub channels: u16,
    pub source: &'a str,
    pub waveform: &'a [u8],
}

pub struct SavedVoiceRecording {
    pub memory_id: String,
    pub attachment_id: String,
}

pub async fn finalize_voice_recording(
    app: &AppHandle,
    pool: &sqlx::SqlitePool,
    bytes: &[u8],
    meta: &VoiceRecordingMeta<'_>,
    title: Option<String>,
) -> Result<SavedVoiceRecording, String> {
    let hash = compute_hash(bytes);
    let byte_size = bytes.len() as u64;
    let mime_type = "audio/ogg";
    let attachments_dir = get_local_data_path(app, "attachments")?;

    let existing = sqlx::query_as::<_, StoredAttachment>(
        "SELECT id, width, height FROM attachments WHERE content_hash = $1",
    )
    .bind(&hash)
    .fetch_optional(pool)
    .await
    .map_err(|e| format!("Failed to query existing attachment: {e}"))?;

    let attachment_id = if let Some(existing) = existing {
        existing.id
    } else {
        create_new_attachment(
            pool,
            &attachments_dir,
            bytes,
            &hash,
            mime_type,
            byte_size,
            title.as_deref().or(Some("voice-note.opus")),
        )
        .await?
        .0
    };

    let memory_id = generate_id();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);

    sqlx::query(
        "INSERT INTO memories (id, type, title, created_at, updated_at) VALUES ($1, 'voice', $2, $3, $3)",
    )
    .bind(&memory_id)
    .bind(&title)
    .bind(now)
    .execute(pool)
    .await
    .map_err(|e| format!("Failed to create voice memory: {e}"))?;

    sqlx::query("INSERT INTO memory_attachments (memory_id, attachment_id) VALUES ($1, $2)")
        .bind(&memory_id)
        .bind(&attachment_id)
        .execute(pool)
        .await
        .map_err(|e| format!("Failed to link voice attachment: {e}"))?;

    sqlx::query(
        r#"INSERT INTO voice_meta
           (memory_id, attachment_id, duration_ms, sample_rate, channels, codec, source, waveform, created_at, updated_at)
           VALUES ($1, $2, $3, $4, $5, 'opus', $6, $7, $8, $8)"#,
    )
    .bind(&memory_id)
    .bind(&attachment_id)
    .bind(meta.duration_ms)
    .bind(meta.sample_rate as i64)
    .bind(meta.channels as i64)
    .bind(meta.source)
    .bind(waveform_json(meta.waveform))
    .bind(now)
    .execute(pool)
    .await
    .map_err(|e| format!("Failed to insert voice_meta: {e}"))?;

    Ok(SavedVoiceRecording {
        memory_id,
        attachment_id,
    })
}

fn waveform_json(waveform: &[u8]) -> Option<String> {
    if waveform.is_empty() {
        return None;
    }
    serde_json::to_string(waveform).ok()
}

pub async fn get_attachment_info(
    app: &AppHandle,
    attachment_id: &str,
) -> Result<(PathBuf, String), String> {
    let attachments_dir = get_local_data_path(app, "attachments")?;
    let pool = db::get_pool(app)?;
    attachment_info(&pool, &attachments_dir, attachment_id).await
}

pub(crate) async fn attachment_info(
    pool: &sqlx::SqlitePool,
    attachments_dir: &Path,
    attachment_id: &str,
) -> Result<(PathBuf, String), String> {
    crate::vault_locks::ensure_attachment_open(pool, attachment_id).await?;
    let result = sqlx::query("SELECT storage_relpath, mime_type FROM attachments WHERE id = ?")
        .bind(attachment_id)
        .fetch_optional(pool)
        .await
        .map_err(|e| format!("Failed to query attachment: {}", e))?;

    match result {
        Some(row) => {
            let storage_relpath: String = row.get("storage_relpath");
            let mime_type: String = row.get("mime_type");
            Ok((attachments_dir.join(storage_relpath), mime_type))
        }
        None => Err(format!("Attachment not found: {}", attachment_id)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage_paths::extension_for_mime;
    use crate::testing::migrated_pool;

    #[tokio::test]
    async fn ingest_does_not_place_bytes_while_a_scrub_holds_the_write_lock() {
        let dir = tempfile::tempdir().unwrap();
        let pool = migrated_pool(&dir.path().join("library.db")).await;
        let attachments = dir.path().join("attachments");
        let bytes = b"%PDF-synthetic import concurrent with protection scrub";
        let hash = compute_hash(bytes);
        let mut scrub = pool.begin_with("BEGIN IMMEDIATE").await.unwrap();
        let importing = create_new_attachment(
            &pool,
            &attachments,
            bytes,
            &hash,
            "application/pdf",
            bytes.len() as u64,
            None,
        );
        tokio::pin!(importing);
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(50), &mut importing)
                .await
                .is_err()
        );
        let path = attachments.join(attachment_relpath(&hash, "application/pdf"));
        assert!(!path.exists());
        sqlx::query("DELETE FROM vault_conversion_scrub")
            .execute(&mut *scrub)
            .await
            .unwrap();
        scrub.commit().await.unwrap();
        let (id, _, _) = importing.await.unwrap();
        assert_eq!(fs::read(path).unwrap(), bytes);
        let stored: String =
            sqlx::query_scalar("SELECT content_hash FROM attachments WHERE id = $1")
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(stored, hash);
    }

    #[tokio::test]
    async fn empty_import_is_rejected_before_storage() {
        let dir = tempfile::tempdir().unwrap();
        let pool = migrated_pool(&dir.path().join("library.db")).await;
        let error = prepare_import(&pool, Vec::new(), "application/pdf", None)
            .await
            .expect_err("an empty read must not become an attachment");
        assert!(error.contains("returned no data"));
        let counts: (i64, i64) = sqlx::query_as(
            "SELECT (SELECT COUNT(*) FROM memories), (SELECT COUNT(*) FROM attachments)",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(counts, (0, 0));
    }

    #[tokio::test]
    async fn reimporting_full_bytes_repairs_a_plain_attachment_with_an_old_hold() {
        use crate::commands::spaces::protect::tests::fixture::{World, PLAIN_SPACE_ID};
        let dir = tempfile::tempdir().unwrap();
        let world = World::open(dir.path()).await;
        let seeded = world.seed_space(PLAIN_SPACE_ID, 100).await;
        crate::commands::spaces::protect::protect_space(
            &world.pool,
            &world.dirs,
            world.protect_request(PLAIN_SPACE_ID),
        )
        .await
        .unwrap();
        let file = seeded
            .files
            .iter()
            .find(|file| file.attachment_id == seeded.shared_attachment_id)
            .unwrap();
        let vault_id: String = sqlx::query_scalar("SELECT space_id FROM vault_spaces")
            .fetch_one(&world.pool)
            .await
            .unwrap();
        let mut conn = world.pool.acquire().await.unwrap();
        crate::vault_locks::simulate_legacy_hold(&mut conn, &file.attachment_id, &vault_id)
            .await
            .unwrap();
        drop(conn);
        std::fs::remove_file(world.attachment_file(&file.relpath)).unwrap();
        let stored = create_new_attachment(
            &world.pool,
            &world.dirs.attachments,
            &file.bytes,
            &compute_hash(&file.bytes),
            mime_type_from_extension(Path::new(&file.relpath)),
            file.bytes.len() as u64,
            None,
        )
        .await
        .unwrap();
        assert_eq!(stored.0, file.attachment_id);
        assert_eq!(
            std::fs::read(world.attachment_file(&file.relpath)).unwrap(),
            file.bytes
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM held_attachments")
                .fetch_one(&world.pool)
                .await
                .unwrap(),
            0
        );
    }

    #[tokio::test]
    async fn an_unheld_reimport_never_touches_a_committed_restore_awaiting_placement() {
        let dir = tempfile::tempdir().unwrap();
        let pool = migrated_pool(&dir.path().join("library.db")).await;
        let attachments = dir.path().join("attachments");
        let bytes = b"%PDF-synthetic restore awaiting placement";
        let (hash, mime) = (compute_hash(bytes), "application/pdf");
        let (id, _, _) = create_new_attachment(&pool, &attachments, bytes, &hash, mime, 42, None)
            .await
            .unwrap();
        let target = attachments.join(attachment_relpath(&hash, mime));
        fs::remove_file(&target).unwrap();
        let committed_restore = crate::vault_files::restore_path(&attachments, &id).unwrap();
        crate::vault_files::create_for_writing(&committed_restore)
            .unwrap()
            .write_all(bytes)
            .unwrap();
        let parts = || -> Vec<String> {
            let Ok(entries) = fs::read_dir(target.parent().unwrap()) else {
                return Vec::new();
            };
            entries
                .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                .filter(|name| name.ends_with(".part"))
                .collect()
        };
        let reimport = |pool: sqlx::SqlitePool| {
            let attachments = attachments.clone();
            let hash = hash.clone();
            async move {
                let mut tx = pool.begin_with("BEGIN IMMEDIATE").await.unwrap();
                let write = store_attachment(
                    &mut tx,
                    &attachments,
                    None,
                    AttachmentSource::Bytes(bytes),
                    &hash,
                    mime,
                    42,
                    None,
                )
                .await
                .unwrap();
                (tx, write)
            }
        };

        let (tx, write) = reimport(pool.clone()).await;
        assert_eq!(parts().len(), 1);
        tx.rollback().await.unwrap();
        drop(write);
        assert_eq!(fs::read(&committed_restore).unwrap(), bytes);
        assert!(parts().is_empty() && !target.exists());

        let (tx, mut write) = reimport(pool.clone()).await;
        tx.commit().await.unwrap();
        write.committed(&attachments).unwrap();
        assert_eq!(fs::read(&target).unwrap(), bytes);
        assert_eq!(fs::read(&committed_restore).unwrap(), bytes);
        assert!(parts().is_empty());

        fs::remove_file(&target).unwrap();
        let (tx, mut write) = reimport(pool.clone()).await;
        tx.commit().await.unwrap();
        crate::vault_files::place_restored(&attachments, &id, &attachment_relpath(&hash, mime))
            .unwrap();
        write.committed(&attachments).unwrap();
        assert_eq!(fs::read(&target).unwrap(), bytes);
        assert!(parts().is_empty() && !committed_restore.exists());
    }

    #[test]
    fn reads_a_regular_file_with_name_and_mime_from_its_path() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Report.PDF");
        fs::write(&path, b"%PDF-1.4 body").unwrap();

        let source = read_source_file(&path).unwrap();

        assert_eq!(source.bytes, b"%PDF-1.4 body");
        assert_eq!(source.name, "Report.PDF");
        assert_eq!(source.mime_type, "application/pdf");
    }

    #[test]
    fn mkv_is_a_video_from_a_drop_and_from_a_picker() {
        let dropped = mime_type_from_extension(Path::new("clip.mkv"));
        assert_eq!(dropped, "video/x-matroska");
        assert_eq!(memory_type_for_mime(dropped), "video");
        let picked = crate::media::mime::resolve_mime_type(Some("clip.mkv"), "");
        assert_eq!(memory_type_for_mime(&picked), "video");
    }

    #[test]
    fn extensions_round_trip_through_their_mime_types() {
        for (extension, mime_type) in [
            ("heic", "image/heic"),
            ("heif", "image/heif"),
            ("avif", "image/avif"),
            ("tiff", "image/tiff"),
            ("webp", "image/webp"),
            ("bmp", "image/bmp"),
            ("mkv", "video/x-matroska"),
        ] {
            for suffix in [extension.to_string(), extension.to_uppercase()] {
                let path = PathBuf::from(format!("photo.{suffix}"));
                assert_eq!(mime_type_from_extension(&path), mime_type, "{suffix}");
            }
            assert_eq!(extension_for_mime(mime_type), extension, "{mime_type}");
        }
        assert_eq!(
            mime_type_from_extension(Path::new("photo.tif")),
            "image/tiff"
        );
    }

    const MORNINGS: &[u8] = include_bytes!("../../../src/lib/dev/fixtures/mornings.heic");
    const ORIENTATION_6: &[u8] = include_bytes!("../../fixtures/heic/iphone-orientation-6.heic");
    const HDR10_PQ: &[u8] = include_bytes!("../../fixtures/heic/hdr10-pq.heic");
    const DISPLAY_P3_10_BIT: &[u8] = include_bytes!("../../fixtures/heic/p3-10bit.heic");

    struct Imported {
        _dir: tempfile::TempDir,
        pool: sqlx::SqlitePool,
        attachments_dir: PathBuf,
        attachment_id: String,
        hash: String,
        width: Option<u32>,
        height: Option<u32>,
    }

    async fn import(bytes: &[u8], name: &str, mime_type: &str) -> Imported {
        let dir = tempfile::tempdir().unwrap();
        let pool = migrated_pool(&dir.path().join("test.db")).await;
        let attachments_dir = dir.path().join("attachments");
        let hash = compute_hash(bytes);
        let (attachment_id, width, height) = create_new_attachment(
            &pool,
            &attachments_dir,
            bytes,
            &hash,
            mime_type,
            bytes.len() as u64,
            Some(name),
        )
        .await
        .unwrap();
        Imported {
            _dir: dir,
            pool,
            attachments_dir,
            attachment_id,
            hash,
            width,
            height,
        }
    }

    impl Imported {
        fn display_copy(&self) -> image::RgbImage {
            let path = self
                .attachments_dir
                .join(crate::storage_paths::display_relpath(&self.hash));
            let bytes = fs::read(&path).expect("display copy exists");
            assert_eq!(&bytes[..3], [0xFF, 0xD8, 0xFF]);
            image::load_from_memory_with_format(&bytes, image::ImageFormat::Jpeg)
                .unwrap()
                .to_rgb8()
        }

        async fn thumbnail(&self) -> (String, i64, i64) {
            let row = sqlx::query(
                "SELECT mime_type, width, height FROM attachment_thumbs WHERE attachment_id = $1",
            )
            .bind(&self.attachment_id)
            .fetch_one(&self.pool)
            .await
            .unwrap();
            (row.get("mime_type"), row.get("width"), row.get("height"))
        }

        fn original_is_untouched(&self, expected: &[u8], mime_type: &str) {
            let path = self
                .attachments_dir
                .join(attachment_relpath(&self.hash, mime_type));
            assert_eq!(fs::read(path).unwrap(), expected);
        }
    }

    fn near(actual: &image::Rgb<u8>, expected: [u8; 3], tolerance: u8) -> bool {
        actual
            .0
            .iter()
            .zip(expected)
            .all(|(a, e)| a.abs_diff(e) <= tolerance)
    }

    fn quadrant_centres(image: &image::RgbImage) -> [image::Rgb<u8>; 4] {
        let (w, h) = image.dimensions();
        [
            *image.get_pixel(w / 4, h / 4),
            *image.get_pixel(3 * w / 4, h / 4),
            *image.get_pixel(w / 4, 3 * h / 4),
            *image.get_pixel(3 * w / 4, 3 * h / 4),
        ]
    }

    #[tokio::test]
    async fn the_seeded_mornings_heic_gets_a_full_size_display_copy_and_thumbnail() {
        let imported = import(MORNINGS, "mornings.heic", "image/heic").await;

        assert_eq!((imported.width, imported.height), (Some(4096), Some(3072)));
        let copy = imported.display_copy();
        assert_eq!(copy.dimensions(), (4096, 3072));
        let brightness: u64 = copy
            .pixels()
            .step_by(997)
            .map(|p| p.0[1] as u64)
            .sum::<u64>()
            / copy.pixels().step_by(997).count() as u64;
        assert!((30..225).contains(&brightness), "mean green {brightness}");
        let (mime_type, width, height) = imported.thumbnail().await;
        assert_eq!(mime_type, "image/webp");
        assert_eq!((width, height), (400, 300));
        imported.original_is_untouched(MORNINGS, "image/heic");
    }

    #[tokio::test]
    async fn an_iphone_heic_with_orientation_6_is_displayed_upright() {
        let imported = import(ORIENTATION_6, "IMG_0001.HEIC", "image/heic").await;

        assert_eq!((imported.width, imported.height), (Some(300), Some(400)));
        let copy = imported.display_copy();
        assert_eq!(copy.dimensions(), (300, 400));
        let [top_left, top_right, bottom_left, bottom_right] = quadrant_centres(&copy);
        assert!(near(&top_left, [40, 60, 230], 40), "{top_left:?}");
        assert!(near(&top_right, [220, 30, 30], 40), "{top_right:?}");
        assert!(near(&bottom_left, [240, 220, 30], 40), "{bottom_left:?}");
        assert!(near(&bottom_right, [30, 200, 40], 40), "{bottom_right:?}");
        let (_, width, height) = imported.thumbnail().await;
        assert_eq!((width, height), (300, 400));
        imported.original_is_untouched(ORIENTATION_6, "image/heic");
    }

    #[tokio::test]
    async fn a_10_bit_hdr_heic_is_tone_mapped_into_srgb_at_its_size() {
        let imported = import(HDR10_PQ, "HDR.heic", "image/heic").await;

        assert_eq!((imported.width, imported.height), (Some(400), Some(300)));
        let copy = imported.display_copy();
        assert_eq!(copy.dimensions(), (400, 300));
        let [red, green, blue, white] = quadrant_centres(&copy);
        assert!(red.0[0] > 170 && red.0[1] < 90 && red.0[2] < 90, "{red:?}");
        assert!(
            green.0[1] > 150 && green.0[0] < 90 && green.0[2] < 100,
            "{green:?}"
        );
        assert!(
            blue.0[2] > 170 && blue.0[0] < 90 && blue.0[1] < 100,
            "{blue:?}"
        );
        assert!(white.0.iter().all(|c| *c > 200), "{white:?}");
        let spot = copy.get_pixel(200, 150);
        assert!(spot.0.iter().all(|c| *c > 230), "{spot:?}");
        imported.original_is_untouched(HDR10_PQ, "image/heic");
    }

    #[tokio::test]
    async fn a_10_bit_display_p3_heic_is_converted_to_srgb() {
        let imported = import(DISPLAY_P3_10_BIT, "P3.heic", "image/heic").await;

        let copy = imported.display_copy();
        assert_eq!(copy.dimensions(), (400, 300));
        let [red, green, blue, yellow] = quadrant_centres(&copy);
        assert!(red.0[0] > 220 && red.0[1] < 25, "{red:?}");
        assert!(
            green.0[1] > 190 && green.0[0] < 25 && green.0[2] < 25,
            "{green:?}"
        );
        assert!(blue.0[2] > 235 && blue.0[0] < 40, "{blue:?}");
        assert!(yellow.0[0] > 240 && yellow.0[2] < 25, "{yellow:?}");
    }

    #[tokio::test]
    async fn heif_extension_and_mime_get_the_same_treatment() {
        let imported = import(ORIENTATION_6, "IMG_0002.heif", "image/heif").await;
        assert_eq!((imported.width, imported.height), (Some(300), Some(400)));
        imported.display_copy();
        imported.original_is_untouched(ORIENTATION_6, "image/heif");
    }

    #[tokio::test]
    async fn a_tiff_gets_a_display_copy_where_web_views_cannot_show_it() {
        let mut tiff = Vec::new();
        image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
            64,
            32,
            image::Rgb([10, 200, 90]),
        ))
        .write_to(&mut Cursor::new(&mut tiff), image::ImageFormat::Tiff)
        .unwrap();
        let imported = import(&tiff, "scan.tiff", "image/tiff").await;

        assert_eq!((imported.width, imported.height), (Some(64), Some(32)));
        if display::needs_display_copy("image/tiff") {
            assert_eq!(imported.display_copy().dimensions(), (64, 32));
        }
        imported.original_is_untouched(&tiff, "image/tiff");
    }

    #[tokio::test]
    async fn stored_heic_path_preserves_its_mime_extension_and_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let pool = migrated_pool(&dir.path().join("test.db")).await;
        let attachments_dir = dir.path().join("attachments");
        let path = dir.path().join("photo.HEIC");
        let bytes = b"\x00\x00\x00\x18ftypheic\x00\x00\x00\x00mif1heic";
        fs::write(&path, bytes).unwrap();

        let source = read_source_file(&path).unwrap();
        let hash = compute_hash(&source.bytes);
        let (attachment_id, width, height) = create_new_attachment(
            &pool,
            &attachments_dir,
            &source.bytes,
            &hash,
            &source.mime_type,
            source.bytes.len() as u64,
            Some(&source.name),
        )
        .await
        .unwrap();

        let row = sqlx::query(
            "SELECT storage_relpath, mime_type, original_name FROM attachments WHERE id = $1",
        )
        .bind(&attachment_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        let relpath: String = row.get("storage_relpath");
        assert_eq!(row.get::<String, _>("mime_type"), "image/heic");
        assert_eq!(row.get::<String, _>("original_name"), "photo.HEIC");
        assert_eq!(Path::new(&relpath).extension().unwrap(), "heic");
        assert_eq!(fs::read(attachments_dir.join(relpath)).unwrap(), bytes);
        assert_eq!((width, height), (None, None));
        assert!(!attachments_dir
            .join(crate::storage_paths::display_relpath(&hash))
            .exists());
        let thumbs: (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM attachment_thumbs WHERE attachment_id = $1")
                .bind(&attachment_id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(thumbs.0, 0);
    }

    #[test]
    fn a_dropped_m4a_or_aac_recording_is_audio() {
        for (name, mime) in [("memo.M4A", "audio/mp4"), ("memo.aac", "audio/aac"), ("memo.opus", "audio/ogg")] {
            assert_eq!(mime_type_from_extension(Path::new(name)), mime);
            assert_eq!(memory_type_for_mime(mime), memory_type_for_mime("audio/ogg"));
        }
    }

    #[test]
    fn unknown_extensions_fall_back_to_octet_stream() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data.weird");
        fs::write(&path, b"x").unwrap();

        assert_eq!(
            read_source_file(&path).unwrap().mime_type,
            "application/octet-stream"
        );
    }

    #[test]
    fn rejects_directories() {
        let dir = tempfile::tempdir().unwrap();

        let error = read_source_file(dir.path()).err().unwrap();

        assert!(error.contains("Not a regular file"), "{error}");
    }

    #[test]
    fn rejects_missing_files_and_relative_paths() {
        let dir = tempfile::tempdir().unwrap();

        assert!(read_source_file(&dir.path().join("missing.pdf")).is_err());
        let error = read_source_file(Path::new("relative/file.pdf"))
            .err()
            .unwrap();
        assert!(error.contains("absolute"), "{error}");
    }

    #[cfg(unix)]
    #[test]
    fn rejects_special_files() {
        let error = read_source_file(Path::new("/dev/null")).err().unwrap();

        assert!(error.contains("Not a regular file"), "{error}");
    }

    #[cfg(unix)]
    #[test]
    fn follows_symlinks_to_regular_files_and_rejects_symlinked_directories() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("real.txt");
        fs::write(&target, b"hello").unwrap();
        let file_link = dir.path().join("file-link.txt");
        std::os::unix::fs::symlink(&target, &file_link).unwrap();
        let dir_link = dir.path().join("dir-link");
        std::os::unix::fs::symlink(dir.path(), &dir_link).unwrap();

        assert_eq!(read_source_file(&file_link).unwrap().bytes, b"hello");
        assert!(read_source_file(&dir_link).is_err());
    }

    #[tokio::test]
    async fn stored_path_ingest_yields_an_attachment_with_the_source_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let pool = migrated_pool(&dir.path().join("test.db")).await;
        let attachments_dir = dir.path().join("attachments");
        let path = dir.path().join("m1-open-test.pdf");
        fs::write(&path, b"%PDF-1.4 body").unwrap();

        let source = read_source_file(&path).unwrap();
        let hash = compute_hash(&source.bytes);
        let (attachment_id, _, _) = create_new_attachment(
            &pool,
            &attachments_dir,
            &source.bytes,
            &hash,
            &source.mime_type,
            source.bytes.len() as u64,
            Some(&source.name),
        )
        .await
        .unwrap();

        let row = sqlx::query("SELECT storage_relpath, mime_type FROM attachments WHERE id = $1")
            .bind(&attachment_id)
            .fetch_one(&pool)
            .await
            .unwrap();
        let relpath: String = row.get("storage_relpath");
        let mime_type: String = row.get("mime_type");
        assert_eq!(mime_type, "application/pdf");
        assert_eq!(
            fs::read(attachments_dir.join(relpath)).unwrap(),
            b"%PDF-1.4 body"
        );
    }

    async fn import_memory(
        pool: &sqlx::SqlitePool,
        attachments_dir: &PathBuf,
        bytes: Vec<u8>,
        name: &str,
        mime_type: &str,
    ) -> (String, String, Vec<u8>) {
        let (stored, capture_date) = prepare_import(pool, bytes, mime_type, None).await.unwrap();
        let hash = compute_hash(&stored);
        let input = IngestInput {
            bytes_base64: String::new(),
            original_name: Some(name.to_string()),
            mime_type: mime_type.to_string(),
            create_memory: true,
            location_choice: None,
            space_id: None,
        };
        let imported = store_import(
            pool,
            &input,
            &stored,
            attachments_dir,
            &hash,
            stored.len() as u64,
            capture_date,
        )
        .await
        .unwrap();
        (imported.memory_id.unwrap(), imported.attachment_id, stored)
    }

    async fn dating_of(pool: &sqlx::SqlitePool, memory_id: &str) -> (i64, String) {
        let row = sqlx::query("SELECT date_at, date_source FROM memories WHERE id = $1")
            .bind(memory_id)
            .fetch_one(pool)
            .await
            .unwrap();
        (row.get("date_at"), row.get("date_source"))
    }

    fn fixture_bytes(name: &str) -> Vec<u8> {
        fs::read(format!(
            "{}/fixtures/location/{name}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap()
    }

    fn shot_in_this_zone() -> i64 {
        use chrono::TimeZone;
        chrono::Local
            .with_ymd_and_hms(2021, 7, 14, 9, 30, 15)
            .earliest()
            .unwrap()
            .timestamp_millis()
    }

    #[tokio::test]
    async fn a_space_import_commits_its_membership_with_the_memory() {
        let dir = tempfile::tempdir().unwrap();
        let pool = migrated_pool(&dir.path().join("test.db")).await;
        let attachments = dir.path().join("attachments");
        let bytes = b"ordinary import";
        let hash = compute_hash(bytes);
        sqlx::query("INSERT INTO spaces(id, slug) VALUES ('space', 'space')")
            .execute(&pool)
            .await
            .unwrap();
        let mut input = IngestInput {
            bytes_base64: String::new(),
            original_name: Some("drop.txt".into()),
            mime_type: "text/plain".into(),
            create_memory: true,
            location_choice: None,
            space_id: Some("space".into()),
        };
        let id = store_import(
            &pool,
            &input,
            bytes,
            &attachments,
            &hash,
            bytes.len() as u64,
            None,
        )
        .await
        .unwrap()
        .memory_id
        .unwrap();
        assert_eq!(
            crate::automatic_spaces::engine::members(&pool, "space")
                .await
                .unwrap(),
            std::collections::BTreeSet::from([id])
        );
        input.space_id = Some("missing".into());
        assert!(store_import(
            &pool,
            &input,
            bytes,
            &attachments,
            &hash,
            bytes.len() as u64,
            None,
        )
        .await
        .is_err());
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM memories")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(count, 1);
    }

    #[tokio::test]
    async fn a_deleted_space_import_leaves_no_new_attachment_and_keeps_a_shared_file() {
        let dir = tempfile::tempdir().unwrap();
        let pool = migrated_pool(&dir.path().join("test.db")).await;
        let attachments = dir.path().join("attachments");
        let bytes = ORIENTATION_6;
        let hash = compute_hash(bytes);
        let paths = [
            attachment_relpath(&hash, "image/heic"),
            thumbnail_relpath(&hash),
            crate::storage_paths::display_relpath(&hash),
        ];
        let input = IngestInput {
            bytes_base64: String::new(),
            original_name: Some("drop.heic".into()),
            mime_type: "image/heic".into(),
            create_memory: true,
            location_choice: None,
            space_id: Some("deleted".into()),
        };
        sqlx::query("INSERT INTO spaces(id, slug) VALUES ('deleted', 'deleted')")
            .execute(&pool)
            .await
            .unwrap();
        let mut deletion = pool.begin_with("BEGIN IMMEDIATE").await.unwrap();
        sqlx::query("DELETE FROM spaces WHERE id = 'deleted'")
            .execute(&mut *deletion)
            .await
            .unwrap();
        let importing = store_import(
            &pool,
            &input,
            bytes,
            &attachments,
            &hash,
            bytes.len() as u64,
            None,
        );
        tokio::pin!(importing);
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(50), &mut importing)
                .await
                .is_err()
        );
        deletion.commit().await.unwrap();
        let failed = importing.await;
        assert!(failed.err().unwrap().contains("Can't find that space"));
        let counts = || {
            sqlx::query_as::<_, (i64, i64, i64)>(
            "SELECT (SELECT COUNT(*) FROM memories), (SELECT COUNT(*) FROM attachments), (SELECT COUNT(*) FROM attachment_thumbs)",
        ).fetch_one(&pool)
        };
        assert_eq!(counts().await.unwrap(), (0, 0, 0));
        assert!(paths.iter().all(|path| !attachments.join(path).exists()));

        let ordinary = IngestInput {
            bytes_base64: String::new(),
            original_name: input.original_name.clone(),
            mime_type: input.mime_type.clone(),
            create_memory: true,
            location_choice: None,
            space_id: None,
        };
        store_import(
            &pool,
            &ordinary,
            bytes,
            &attachments,
            &hash,
            bytes.len() as u64,
            None,
        )
        .await
        .unwrap();
        assert!(store_import(
            &pool,
            &input,
            bytes,
            &attachments,
            &hash,
            bytes.len() as u64,
            None,
        )
        .await
        .is_err());
        assert_eq!(counts().await.unwrap(), (1, 1, 1));
        assert!(paths.iter().all(|path| attachments.join(path).is_file()));
        assert_eq!(fs::read(attachments.join(&paths[0])).unwrap(), bytes);
    }

    #[tokio::test]
    async fn a_failed_thumbnail_keeps_the_existing_original_and_removes_the_new_display_copy() {
        let dir = tempfile::tempdir().unwrap();
        let pool = migrated_pool(&dir.path().join("test.db")).await;
        let attachments = dir.path().join("attachments");
        let bytes = ORIENTATION_6;
        let hash = compute_hash(bytes);
        let mime_type = "image/heic";
        let original = attachments.join(attachment_relpath(&hash, mime_type));
        let thumbnail = attachments.join(thumbnail_relpath(&hash));
        let display_copy = attachments.join(crate::storage_paths::display_relpath(&hash));
        fs::create_dir_all(original.parent().unwrap()).unwrap();
        fs::write(&original, bytes).unwrap();
        fs::create_dir_all(&thumbnail).unwrap();
        let input = IngestInput {
            bytes_base64: String::new(),
            original_name: Some("drop.heic".into()),
            mime_type: mime_type.into(),
            create_memory: true,
            location_choice: None,
            space_id: None,
        };

        let error = store_import(
            &pool,
            &input,
            bytes,
            &attachments,
            &hash,
            bytes.len() as u64,
            None,
        )
        .await
        .err()
        .unwrap();

        assert!(error.starts_with("Failed to write thumbnail:"), "{error}");
        assert!(find_attachment(&pool, &hash).await.unwrap().is_none());
        assert_eq!(fs::read(&original).unwrap(), bytes);
        assert!(thumbnail.is_dir());
        assert!(!display_copy.exists());
    }

    #[tokio::test]
    async fn a_photo_is_dated_when_it_was_taken_even_when_all_metadata_is_stripped() {
        let dir = tempfile::tempdir().unwrap();
        let pool = migrated_pool(&dir.path().join("test.db")).await;
        privacy::save(
            &pool,
            privacy::PrivacySettings {
                strip_all_metadata: true,
                ..Default::default()
            },
        )
        .await
        .unwrap();

        let (memory_id, _, stored) = import_memory(
            &pool,
            &dir.path().join("attachments"),
            fixture_bytes("date-original.jpg"),
            "IMG_1.jpg",
            "image/jpeg",
        )
        .await;

        assert_eq!(capture_date::capture_date_ms(&stored, "image/jpeg"), None);
        assert_eq!(
            dating_of(&pool, &memory_id).await,
            (shot_in_this_zone(), "capture".to_string())
        );
    }

    #[tokio::test]
    async fn a_photo_without_a_date_is_dated_when_saved() {
        let dir = tempfile::tempdir().unwrap();
        let pool = migrated_pool(&dir.path().join("test.db")).await;
        let before = chrono::Utc::now().timestamp_millis();

        let (memory_id, _, _) = import_memory(
            &pool,
            &dir.path().join("attachments"),
            fixture_bytes("plain.jpg"),
            "IMG_2.jpg",
            "image/jpeg",
        )
        .await;

        let (date_at, source) = dating_of(&pool, &memory_id).await;
        assert_eq!(source, "saved");
        assert!(date_at >= before - 1000, "{date_at} < {before}");
    }

    #[tokio::test]
    async fn a_video_is_dated_by_its_creation_time() {
        let dir = tempfile::tempdir().unwrap();
        let pool = migrated_pool(&dir.path().join("test.db")).await;

        let (memory_id, _, _) = import_memory(
            &pool,
            &dir.path().join("attachments"),
            fixture_bytes("date-original.mov"),
            "clip.mov",
            "video/quicktime",
        )
        .await;

        assert_eq!(
            dating_of(&pool, &memory_id).await,
            (1_626_255_015_000, "capture".to_string())
        );
    }

    #[tokio::test]
    async fn a_second_memory_from_the_same_photo_reuses_the_attachment_and_keeps_its_own_date() {
        let dir = tempfile::tempdir().unwrap();
        let pool = migrated_pool(&dir.path().join("test.db")).await;
        let attachments_dir = dir.path().join("attachments");
        privacy::save(
            &pool,
            privacy::PrivacySettings {
                strip_all_metadata: true,
                ..Default::default()
            },
        )
        .await
        .unwrap();

        let (first, first_attachment, _) = import_memory(
            &pool,
            &attachments_dir,
            fixture_bytes("date-original.jpg"),
            "IMG_3.jpg",
            "image/jpeg",
        )
        .await;
        let (second, second_attachment, _) = import_memory(
            &pool,
            &attachments_dir,
            fixture_bytes("date-original.jpg"),
            "IMG_3 copy.jpg",
            "image/jpeg",
        )
        .await;

        assert_eq!(first_attachment, second_attachment);
        assert_ne!(first, second);
        let expected = (shot_in_this_zone(), "capture".to_string());
        assert_eq!(dating_of(&pool, &first).await, expected);
        assert_eq!(dating_of(&pool, &second).await, expected);
    }
}

pub(crate) async fn replace_memory_media(
    pool: &sqlx::SqlitePool,
    attachments: &Path,
    memory_id: &str,
    old_id: &str,
    expected_hash: &str,
    bytes: &[u8],
    mime: &str,
    release_from_safety_copies: bool,
) -> Result<bool, String> {
    let hash = compute_hash(bytes);
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|error| error.to_string())?;
    crate::vault_locks::ensure_memory_open(&mut *tx, memory_id).await?;
    let row = sqlx::query(
        "SELECT a.content_hash, a.original_name, ma.position
         FROM memories m JOIN memory_attachments ma ON ma.memory_id = m.id
         JOIN attachments a ON a.id = ma.attachment_id
         WHERE m.id = ? AND a.id = ? AND m.deleted_at IS NULL AND m.type IN ('image', 'video')",
    )
    .bind(memory_id)
    .bind(old_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|error| error.to_string())?
    .ok_or("This memory's file changed. Reopen Details and try again.")?;
    crate::vault_locks::ensure_attachment_open(&mut *tx, old_id).await?;
    let old_hash: String = row.get("content_hash");
    if old_hash != expected_hash {
        return Err("This memory's file changed. Reopen Details and try again.".into());
    }
    if old_hash == hash {
        return Ok(false);
    }
    let conflicted: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM sync_conflicts
          WHERE resource_kind = 'memory' AND resource_id = ? AND status = 'open')",
    )
    .bind(memory_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(|error| error.to_string())?;
    if conflicted {
        return Err("Resolve this memory's sync conflict before removing metadata.".into());
    }
    let existing = find_attachment(&mut *tx, &hash).await?;
    let original_name: Option<&str> = row.get("original_name");
    let (id, prepared, restored) = if let Some(existing) = existing {
        let restored = stage_reimported_plain_file(
            &mut tx,
            attachments,
            &existing.id,
            AttachmentSource::Bytes(bytes),
        )
        .await?;
        (existing.id, None, restored)
    } else {
        let prepared = prepare_attachment(bytes, mime).await;
        if display::needs_display_copy(mime) && prepared.display.is_none() {
            return Err("The cleaned image's display copy could not be prepared.".into());
        }
        if is_thumbnail_supported(mime) && prepared.thumbnail.is_none() {
            return Err("The cleaned image's thumbnail could not be prepared.".into());
        }
        let stored = insert_attachment(
            &mut tx,
            &prepared,
            &hash,
            mime,
            bytes.len() as u64,
            original_name,
        )
        .await?;
        (stored.id, Some(prepared), None)
    };

    sqlx::query(
        "UPDATE memory_attachments SET attachment_id = ? WHERE memory_id = ? AND attachment_id = ?",
    )
    .bind(&id)
    .bind(memory_id)
    .bind(old_id)
    .execute(&mut *tx)
    .await
    .map_err(|error| error.to_string())?;
    // Reuse a decoded video poster at the cleaned file's content-addressed path.
    if mime.starts_with("video/") {
        let poster: Option<String> = sqlx::query_scalar(
            "SELECT storage_relpath FROM attachment_thumbs WHERE attachment_id = ?",
        )
        .bind(old_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|error| error.to_string())?;
        if let Some(poster) = poster {
            let new_path = super::thumbnails::thumbnail_relpath(&hash);
            if let Ok(bytes) = fs::read(attachments.join(poster)) {
                let inserted = sqlx::query("INSERT OR IGNORE INTO attachment_thumbs
                    (attachment_id, mime_type, byte_size, width, height, storage_relpath, content_sha256)
                    SELECT ?, mime_type, byte_size, width, height, ?, content_sha256
                    FROM attachment_thumbs WHERE attachment_id = ?")
                    .bind(&id).bind(&new_path).bind(old_id)
                    .execute(&mut *tx).await.map_err(|error| error.to_string())?;
                if inserted.rows_affected() > 0 {
                    crate::vault_files::create_for_writing(&attachments.join(&new_path))
                        .and_then(|mut file| file.write_all(&bytes))
                        .map_err(|error| error.to_string())?;
                }
            }
        }
    }

    let held: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM held_attachments WHERE attachment_id = ?)")
            .bind(old_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(|error| error.to_string())?;
    let candidates = if held {
        vec![]
    } else {
        vec![old_id.to_owned()]
    };
    let orphans = crate::trash::unreferenced_attachments(&mut tx, &candidates).await?;
    let paths = crate::trash::storage_paths(&mut tx, &orphans).await?;
    crate::trash::delete_attachment_rows(&mut tx, &orphans).await?;
    let mut created = match &prepared {
        Some(prepared) => Some(write_attachment_files(
            attachments,
            prepared,
            &hash,
            mime,
            AttachmentSource::Bytes(bytes),
        )?),
        None => None,
    };
    if release_from_safety_copies {
        crate::sync::snapshots::holds::let_go_of(&mut *tx, &old_hash).await?;
    }
    tx.commit().await.map_err(|error| error.to_string())?;
    if let Some(created) = &mut created {
        created.committed();
    }
    finish_attachment_restore(attachments, &id, restored)?;

    if !orphans.is_empty() {
        if let Err(error) = remove_replaced_media_files(pool, attachments, &old_hash, paths).await {
            log::warn!("Could not clean up the replaced attachment: {error}");
        }
    }
    Ok(true)
}

async fn remove_replaced_media_files(
    pool: &sqlx::SqlitePool,
    attachments: &Path,
    old_hash: &str,
    mut paths: Vec<String>,
) -> Result<(), String> {
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|error| error.to_string())?;
    paths.extend(crate::media::derived::cache_relpaths(old_hash));
    for path in paths {
        let in_use: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM attachments WHERE storage_relpath = ? OR content_hash = ?
             UNION ALL SELECT 1 FROM attachment_thumbs WHERE storage_relpath = ?)",
        )
        .bind(&path)
        .bind(old_hash)
        .bind(&path)
        .fetch_one(&mut *tx)
        .await
        .map_err(|error| error.to_string())?;
        let held = crate::sync::snapshots::holds::path_is_held(&mut *tx, &path)
            .await
            .map_err(|error| error.to_string())?;
        if !in_use && !held {
            crate::vault_files::remove_file_and_empty_parents(attachments, &path)
                .map_err(|error| error.to_string())?;
        }
    }
    tx.commit().await.map_err(|error| error.to_string())
}
