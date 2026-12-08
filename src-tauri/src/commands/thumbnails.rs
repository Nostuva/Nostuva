use crate::db;
use crate::thumbnail_hash;
use base64::{engine::general_purpose, Engine as _};
use image::ImageReader;
use serde::Serialize;
use sqlx::{Row, SqlitePool};
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use tauri::http::Response;
use tauri::AppHandle;

const MAX_THUMBNAIL_BYTES: usize = 2 * 1024 * 1024;
const MAX_THUMBNAIL_DIMENSION: u32 = 1280;
const JPEG_SIGNATURE: [u8; 3] = [0xFF, 0xD8, 0xFF];

#[derive(Debug, Serialize)]
pub struct StoredThumbnail {
    pub width: u32,
    pub height: u32,
    pub byte_size: usize,
}

fn is_card_thumbnail_source(mime_type: &str) -> bool {
    mime_type == "application/pdf" || mime_type.starts_with("video/")
}

pub(crate) fn thumbnail_relpath(hash: &str) -> String {
    format!("thumbs/{}/{}/{}_card.jpg", &hash[0..2], &hash[2..4], hash)
}

pub(crate) fn jpeg_dimensions(bytes: &[u8]) -> Result<(u32, u32), String> {
    if bytes.len() > MAX_THUMBNAIL_BYTES {
        return Err(format!(
            "Thumbnail is larger than {MAX_THUMBNAIL_BYTES} bytes"
        ));
    }
    if !bytes.starts_with(&JPEG_SIGNATURE) {
        return Err("Thumbnail is not a JPEG".to_string());
    }
    let (width, height) = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| format!("Failed to read thumbnail: {e}"))?
        .into_dimensions()
        .map_err(|e| format!("Failed to read thumbnail size: {e}"))?;
    if width == 0 || height == 0 || width.max(height) > MAX_THUMBNAIL_DIMENSION {
        return Err(format!("Thumbnail size {width}x{height} is out of bounds"));
    }
    Ok((width, height))
}

pub async fn store_card_thumbnail(
    pool: &SqlitePool,
    attachments_dir: &Path,
    attachment_id: &str,
    bytes: &[u8],
) -> Result<StoredThumbnail, String> {
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|e| format!("Failed to begin thumbnail transaction: {e}"))?;
    crate::vault_locks::ensure_attachment_open(&mut *tx, attachment_id).await?;
    let row = sqlx::query("SELECT a.content_hash, a.mime_type FROM attachments a WHERE a.id = $1")
        .bind(attachment_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| format!("Failed to load attachment {attachment_id}: {e}"))?
        .ok_or_else(|| format!("Attachment {attachment_id} not found"))?;
    let hash: String = row.get("content_hash");
    let mime_type: String = row.get("mime_type");
    if !is_card_thumbnail_source(&mime_type) {
        return Err(format!("No card thumbnail for {mime_type}"));
    }
    let (width, height) = jpeg_dimensions(bytes)?;

    let relpath = thumbnail_relpath(&hash);
    let full_path = attachments_dir.join(&relpath);
    if let Some(parent) = full_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create thumb directory: {e}"))?;
    }
    let temporary = full_path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4().simple()));
    fs::write(&temporary, bytes).map_err(|e| format!("Failed to write thumbnail: {e}"))?;
    if let Err(error) = fs::rename(&temporary, &full_path) {
        let _ = fs::remove_file(&temporary);
        return Err(format!("Failed to place thumbnail: {error}"));
    }

    let previous: Option<String> = sqlx::query_scalar(
        "SELECT storage_relpath FROM attachment_thumbs WHERE attachment_id = $1",
    )
    .bind(attachment_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|e| format!("Failed to load thumbnail row: {e}"))?;

    sqlx::query(
        r#"INSERT INTO attachment_thumbs (attachment_id, mime_type, byte_size, width, height, storage_relpath, content_sha256)
        VALUES ($1, 'image/jpeg', $2, $3, $4, $5, $6)
        ON CONFLICT(attachment_id) DO UPDATE SET
            mime_type = excluded.mime_type,
            byte_size = excluded.byte_size,
            width = excluded.width,
            height = excluded.height,
            storage_relpath = excluded.storage_relpath,
            content_sha256 = excluded.content_sha256"#,
    )
    .bind(attachment_id)
    .bind(bytes.len() as i64)
    .bind(width)
    .bind(height)
    .bind(&relpath)
    .bind(thumbnail_hash::of_bytes(bytes))
    .execute(&mut *tx)
    .await
    .map_err(|e| format!("Failed to store thumbnail: {e}"))?;

    tx.commit()
        .await
        .map_err(|e| format!("Failed to commit thumbnail: {e}"))?;

    if let Some(previous) = previous.filter(|previous| *previous != relpath) {
        if matches!(crate::sync::snapshots::holds::path_is_held(pool, &previous).await, Ok(false)) {
            let _ = fs::remove_file(attachments_dir.join(previous));
        }
    }

    Ok(StoredThumbnail {
        width,
        height,
        byte_size: bytes.len(),
    })
}

pub async fn remove_card_thumbnail(
    pool: &SqlitePool,
    attachments_dir: &Path,
    attachment_id: &str,
) -> Result<(), String> {
    let relpath: Option<String> = sqlx::query_scalar(
        "DELETE FROM attachment_thumbs WHERE attachment_id = $1 RETURNING storage_relpath",
    )
    .bind(attachment_id)
    .fetch_optional(pool)
    .await
    .map_err(|e| format!("Failed to remove thumbnail row: {e}"))?;
    if let Some(relpath) = relpath {
        if matches!(crate::sync::snapshots::holds::path_is_held(pool, &relpath).await, Ok(false)) {
            let _ = fs::remove_file(attachments_dir.join(relpath));
        }
    }
    Ok(())
}

pub(crate) async fn thumbnail_location(
    pool: &SqlitePool,
    attachments_dir: &Path,
    attachment_id: &str,
) -> Result<Option<(PathBuf, String)>, String> {
    crate::vault_locks::ensure_attachment_open(pool, attachment_id).await?;
    let row = sqlx::query(
        "SELECT t.storage_relpath, t.mime_type FROM attachment_thumbs t
        WHERE t.attachment_id = $1",
    )
    .bind(attachment_id)
    .fetch_optional(pool)
    .await
    .map_err(|e| format!("Failed to query thumbnail: {e}"))?;
    Ok(row.map(|row| {
        let relpath: String = row.get("storage_relpath");
        (attachments_dir.join(relpath), row.get("mime_type"))
    }))
}

/// Answers `?thumb=<n>` on the protocol's blocking thread. A stored thumbnail never changes
/// under its URL (an image's is written once at import; a poster generated later is shown
/// under a fresh `?thumb=<n>`), so a hit is cached for good and a miss never is.
pub fn thumbnail_response(app: &AppHandle, attachment_id: &str) -> Response<Vec<u8>> {
    let located = tauri::async_runtime::block_on(async {
        let pool = db::get_pool(app)?;
        let attachments_dir = db::get_attachments_dir(app)?;
        let Some((path, mime_type)) =
            thumbnail_location(&pool, &attachments_dir, attachment_id).await?
        else {
            return Ok(None);
        };
        fs::read(path)
            .map(|bytes| Some((bytes, mime_type)))
            .map_err(|e| e.to_string())
    });

    match located {
        Ok(Some((bytes, mime_type))) => Response::builder()
            .status(200)
            .header("Content-Type", mime_type)
            .header("Cache-Control", "max-age=31536000, immutable")
            .header("Access-Control-Allow-Origin", "*")
            .body(bytes)
            .unwrap(),
        Ok(None) => missing_thumbnail(b"No thumbnail".to_vec()),
        Err(error) => {
            log::warn!("Failed to serve thumbnail: {error}");
            missing_thumbnail(error.into_bytes())
        }
    }
}

fn missing_thumbnail(body: Vec<u8>) -> Response<Vec<u8>> {
    Response::builder()
        .status(404)
        .header("Content-Type", "text/plain")
        .header("Cache-Control", "no-store")
        .body(body)
        .unwrap()
}

#[tauri::command]
pub async fn save_attachment_thumbnail(
    app: AppHandle,
    attachment_id: String,
    bytes_base64: String,
) -> Result<StoredThumbnail, String> {
    let bytes = general_purpose::STANDARD
        .decode(bytes_base64.as_bytes())
        .map_err(|e| format!("Failed to decode thumbnail bytes: {e}"))?;
    let pool = db::get_pool(&app)?;
    let attachments_dir = db::get_attachments_dir(&app)?;
    let stored = store_card_thumbnail(&pool, &attachments_dir, &attachment_id, &bytes).await?;
    log::info!(
        "card thumbnail attachment={attachment_id} {}x{} {}B",
        stored.width,
        stored.height,
        stored.byte_size
    );
    Ok(stored)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::migrated_pool;

    fn jpeg(width: u32, height: u32) -> Vec<u8> {
        let image = image::RgbImage::from_pixel(width, height, image::Rgb([200, 120, 40]));
        let mut bytes = Vec::new();
        image
            .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Jpeg)
            .unwrap();
        bytes
    }

    async fn pool_with_attachment(dir: &Path, mime_type: &str) -> SqlitePool {
        let pool = migrated_pool(&dir.join("test.db")).await;
        sqlx::query(
            "INSERT INTO attachments (id, content_hash, mime_type, byte_size, storage_relpath)
            VALUES ('a1', $1, $2, 10, 'aa/bb/file.bin')",
        )
        .bind("ab".repeat(32))
        .bind(mime_type)
        .execute(&pool)
        .await
        .unwrap();
        pool
    }

    #[test]
    fn stores_a_video_poster_next_to_the_other_thumbnails() {
        tauri::async_runtime::block_on(async {
            let dir = tempfile::tempdir().unwrap();
            let pool = pool_with_attachment(dir.path(), "video/mp4").await;
            let bytes = jpeg(640, 360);

            let stored = store_card_thumbnail(&pool, dir.path(), "a1", &bytes)
                .await
                .unwrap();

            assert_eq!((stored.width, stored.height), (640, 360));
            let row = sqlx::query(
            "SELECT storage_relpath, mime_type, byte_size, width, height FROM attachment_thumbs WHERE attachment_id = 'a1'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
            let relpath: String = row.get("storage_relpath");
            assert!(relpath.starts_with("thumbs/ab/ab/"), "{relpath}");
            assert_eq!(row.get::<String, _>("mime_type"), "image/jpeg");
            assert_eq!(row.get::<i64, _>("byte_size"), bytes.len() as i64);
            assert_eq!(row.get::<i64, _>("width"), 640);
            assert_eq!(row.get::<i64, _>("height"), 360);
            assert_eq!(fs::read(dir.path().join(relpath)).unwrap(), bytes);
        })
    }

    #[test]
    fn storing_again_replaces_the_row_and_keeps_one_file() {
        tauri::async_runtime::block_on(async {
            let dir = tempfile::tempdir().unwrap();
            let pool = pool_with_attachment(dir.path(), "application/pdf").await;

            store_card_thumbnail(&pool, dir.path(), "a1", &jpeg(300, 400))
                .await
                .unwrap();
            let second = jpeg(600, 800);
            store_card_thumbnail(&pool, dir.path(), "a1", &second)
                .await
                .unwrap();

            let rows: Vec<(String, i64)> =
                sqlx::query_as("SELECT storage_relpath, width FROM attachment_thumbs")
                    .fetch_all(&pool)
                    .await
                    .unwrap();
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].1, 600);
            assert_eq!(fs::read(dir.path().join(&rows[0].0)).unwrap(), second);
        })
    }

    #[test]
    fn only_videos_and_pdfs_take_card_thumbnails() {
        tauri::async_runtime::block_on(async {
            let dir = tempfile::tempdir().unwrap();
            let pool = pool_with_attachment(dir.path(), "image/png").await;

            let error = store_card_thumbnail(&pool, dir.path(), "a1", &jpeg(10, 10))
                .await
                .unwrap_err();

            assert!(error.contains("No card thumbnail"), "{error}");
        })
    }

    #[test]
    fn rejects_unknown_attachments_and_bad_images() {
        tauri::async_runtime::block_on(async {
            let dir = tempfile::tempdir().unwrap();
            let pool = pool_with_attachment(dir.path(), "video/mp4").await;

            let missing = store_card_thumbnail(&pool, dir.path(), "nope", &jpeg(10, 10))
                .await
                .unwrap_err();
            assert!(missing.contains("not found"), "{missing}");

            let not_jpeg = store_card_thumbnail(&pool, dir.path(), "a1", b"RIFFxxxxWEBP")
                .await
                .unwrap_err();
            assert!(not_jpeg.contains("not a JPEG"), "{not_jpeg}");

            let too_big = store_card_thumbnail(&pool, dir.path(), "a1", &jpeg(1281, 10))
                .await
                .unwrap_err();
            assert!(too_big.contains("out of bounds"), "{too_big}");

            let truncated =
                store_card_thumbnail(&pool, dir.path(), "a1", &[0xFF, 0xD8, 0xFF, 0x00])
                    .await
                    .unwrap_err();
            assert!(
                truncated.contains("Failed to read thumbnail"),
                "{truncated}"
            );

            let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM attachment_thumbs")
                .fetch_one(&pool)
                .await
                .unwrap();
            assert_eq!(count, 0);
        })
    }

    #[test]
    fn removing_a_thumbnail_drops_the_row_and_the_file() {
        tauri::async_runtime::block_on(async {
            let dir = tempfile::tempdir().unwrap();
            let pool = pool_with_attachment(dir.path(), "video/mp4").await;
            store_card_thumbnail(&pool, dir.path(), "a1", &jpeg(64, 64))
                .await
                .unwrap();
            let relpath: String =
                sqlx::query_scalar("SELECT storage_relpath FROM attachment_thumbs")
                    .fetch_one(&pool)
                    .await
                    .unwrap();

            remove_card_thumbnail(&pool, dir.path(), "a1")
                .await
                .unwrap();
            remove_card_thumbnail(&pool, dir.path(), "a1")
                .await
                .unwrap();

            let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM attachment_thumbs")
                .fetch_one(&pool)
                .await
                .unwrap();
            assert_eq!(count, 0);
            assert!(!dir.path().join(relpath).exists());
        })
    }
}
