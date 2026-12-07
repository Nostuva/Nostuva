use std::io::Write;
use std::path::{Path, PathBuf};

use sqlx::SqliteConnection;

use super::images::PreparedImage;

#[derive(Default)]
pub(super) struct StagedFiles {
    paths: Vec<PathBuf>,
}

impl StagedFiles {
    pub fn committed(&mut self) {
        self.paths.clear();
    }

    fn write(&mut self, path: &Path, bytes: &[u8], keep_on_rollback: bool) -> Result<(), String> {
        let parent = path.parent().ok_or("Page image has no storage directory")?;
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        let mut temporary =
            tempfile::NamedTempFile::new_in(parent).map_err(|error| error.to_string())?;
        temporary
            .write_all(bytes)
            .map_err(|error| error.to_string())?;
        temporary
            .as_file()
            .sync_all()
            .map_err(|error| error.to_string())?;
        match temporary.persist_noclobber(path) {
            Ok(_) => {
                if !keep_on_rollback {
                    self.paths.push(path.to_path_buf());
                }
            }
            Err(error) if error.error.kind() == std::io::ErrorKind::AlreadyExists => {
                let existing = std::fs::read(path).map_err(|error| error.to_string())?;
                if existing != bytes {
                    return Err("Stored page image failed content verification".to_string());
                }
            }
            Err(error) => return Err(error.error.to_string()),
        }
        #[cfg(unix)]
        std::fs::File::open(parent)
            .and_then(|directory| directory.sync_all())
            .map_err(|error| error.to_string())?;
        Ok(())
    }
}

impl Drop for StagedFiles {
    fn drop(&mut self) {
        for path in &self.paths {
            if let Err(error) = std::fs::remove_file(path) {
                log::warn!("Could not remove uncommitted link image: {error}");
            }
        }
    }
}

pub(super) struct StoredImage {
    pub content_hash: String,
    pub attachment_id: String,
    pub width: u32,
    pub height: u32,
}

pub(super) async fn insert(
    conn: &mut SqliteConnection,
    directory: &Path,
    files: &mut StagedFiles,
    image: &PreparedImage,
    name: &str,
) -> Result<StoredImage, String> {
    let hash = crate::commands::ingest::compute_hash(&image.bytes);
    let existing: Option<(String, String)> =
        sqlx::query_as("SELECT id, storage_relpath FROM attachments WHERE content_hash = $1")
            .bind(&hash)
            .fetch_optional(&mut *conn)
            .await
            .map_err(|error| error.to_string())?;
    let relpath = existing
        .as_ref()
        .map(|(_, path)| path.clone())
        .unwrap_or_else(|| crate::storage_paths::attachment_relpath(&hash, &image.mime_type));
    files.write(
        &crate::sync::exchange::resolve_attachment_path(directory, &relpath)
            .map_err(|error| error.to_string())?,
        &image.bytes,
        existing.is_some(),
    )?;
    if let Some(display) = &image.display {
        files.write(
            &crate::sync::exchange::resolve_attachment_path(
                directory,
                &crate::storage_paths::display_relpath(&hash),
            )
            .map_err(|error| error.to_string())?,
            &display.jpeg,
            existing.is_some(),
        )?;
    }
    let id = existing
        .as_ref()
        .map(|(id, _)| id.clone())
        .unwrap_or_else(|| uuid::Uuid::new_v4().simple().to_string());
    sqlx::query("INSERT INTO attachments (id, content_hash, mime_type, byte_size, width, height, original_name, storage_relpath) VALUES ($1,$2,$3,$4,$5,$6,$7,$8) ON CONFLICT(content_hash) DO NOTHING")
        .bind(&id).bind(&hash).bind(&image.mime_type).bind(image.bytes.len() as i64).bind(image.width).bind(image.height).bind(name).bind(relpath)
        .execute(&mut *conn).await.map_err(|error| error.to_string())?;
    let thumb = crate::storage_paths::thumbnail_relpath(&hash);
    let has_thumb: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM attachment_thumbs WHERE attachment_id = $1)",
    )
    .bind(&id)
    .fetch_one(&mut *conn)
    .await
    .map_err(|error| error.to_string())?;
    if !has_thumb {
        files.write(
            &crate::sync::exchange::resolve_attachment_path(directory, &thumb)
                .map_err(|error| error.to_string())?,
            &image.thumbnail,
            existing.is_some(),
        )?;
        sqlx::query("INSERT INTO attachment_thumbs(attachment_id,mime_type,byte_size,width,height,storage_relpath,content_sha256) VALUES($1,'image/webp',$2,$3,$4,$5,$6)")
            .bind(&id).bind(image.thumbnail.len() as i64).bind(image.thumb_width).bind(image.thumb_height).bind(thumb).bind(crate::thumbnail_hash::of_bytes(&image.thumbnail))
            .execute(&mut *conn).await.map_err(|error| error.to_string())?;
    }
    Ok(StoredImage {
        content_hash: hash,
        attachment_id: id,
        width: image.width,
        height: image.height,
    })
}
