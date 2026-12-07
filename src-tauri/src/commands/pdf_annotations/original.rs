use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Serialize;
use sqlx::SqlitePool;

use super::{require_original, PdfAnnotationTarget};
use crate::aggregate::read_memory_aggregate;
use crate::vault_session::{MediaContext, SessionEpoch, Sessions};

pub const MAX_PDF_CHUNK_BYTES: u32 = 2 * 1024 * 1024;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfOriginalChunk {
    pub total: u64,
    pub bytes_base64: String,
}

pub(crate) async fn read_original_chunk(
    pool: &SqlitePool,
    dir: &Path,
    sessions: &Sessions,
    target: &PdfAnnotationTarget,
    offset: u64,
    len: u32,
) -> Result<PdfOriginalChunk, String> {
    if len == 0 || len > MAX_PDF_CHUNK_BYTES {
        return Err("Invalid PDF chunk length".into());
    }
    let end = offset
        .checked_add(u64::from(len) - 1)
        .ok_or("Invalid PDF chunk offset")?;
    if let Some(space) = &target.space_id {
        let session = sessions
            .get(space, target.epoch.map(SessionEpoch))
            .map_err(|e| e.to_string())?;
        let memory = session
            .projection
            .get(&target.memory_id)
            .ok_or("PDF memory not found")?;
        require_original(&memory.aggregate, &target.original_content_hash)?;
        let id = memory
            .media_ids
            .get(&target.original_content_hash)
            .ok_or("PDF original media not found")?;
        let media = session
            .read_media(
                &MediaContext {
                    attachments_dir: dir,
                },
                id,
                Some(&format!("bytes={offset}-{end}")),
            )
            .await
            .map_err(|e| e.to_string())?;
        session.ensure_open().map_err(|e| e.to_string())?;
        if offset >= media.total
            || media.bytes.len() as u64 != u64::from(len).min(media.total - offset)
        {
            return Err("Incomplete PDF chunk".into());
        }
        return Ok(PdfOriginalChunk {
            total: media.total,
            bytes_base64: STANDARD.encode(&media.bytes),
        });
    }
    crate::vault_locks::ensure_memory_open(pool, &target.memory_id).await?;
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    let aggregate = read_memory_aggregate(&mut tx, &target.memory_id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or("PDF memory not found")?;
    require_original(&aggregate, &target.original_content_hash)?;
    let (id, relpath): (String, String) =
        sqlx::query_as("SELECT id, storage_relpath FROM attachments WHERE content_hash = $1")
            .bind(&target.original_content_hash)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
    crate::vault_locks::ensure_attachment_open(&mut *tx, &id).await?;
    tx.commit().await.map_err(|e| e.to_string())?;
    let path = dir.join(relpath);
    let chunk = tokio::task::spawn_blocking(move || -> Result<PdfOriginalChunk, String> {
        let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
        let total = file.metadata().map_err(|e| e.to_string())?.len();
        if offset >= total {
            return Err("Invalid PDF chunk offset".into());
        }
        file.seek(SeekFrom::Start(offset))
            .map_err(|e| e.to_string())?;
        let mut bytes = vec![0; u64::from(len).min(total - offset) as usize];
        file.read_exact(&mut bytes).map_err(|e| e.to_string())?;
        Ok(PdfOriginalChunk {
            total,
            bytes_base64: STANDARD.encode(bytes),
        })
    })
    .await
    .map_err(|e| e.to_string())??;
    crate::vault_locks::ensure_memory_open(pool, &target.memory_id).await?;
    crate::vault_locks::ensure_attachment_open(pool, &id).await?;
    Ok(chunk)
}

const VERIFY_BUFFER_BYTES: usize = 1024 * 1024;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfOriginalCheck {
    pub byte_size: u64,
}

#[derive(Clone, PartialEq, Eq)]
struct FileStamp {
    len: u64,
    modified: Option<std::time::SystemTime>,
    hash: String,
}

/// Originals whose bytes matched their content hash in this run. Stored files
/// are immutable, so the size and modification time identify a checked file.
static VERIFIED: std::sync::LazyLock<
    std::sync::Mutex<std::collections::HashMap<std::path::PathBuf, FileStamp>>,
> = std::sync::LazyLock::new(Default::default);

/// Hashes the stored original of a PDF memory without handing its bytes to
/// the WebView, and returns its length.
pub(crate) async fn verify_original(
    pool: &SqlitePool,
    dir: &Path,
    sessions: &Sessions,
    target: &PdfAnnotationTarget,
) -> Result<PdfOriginalCheck, String> {
    let expected = target.original_content_hash.clone();
    if let Some(space) = &target.space_id {
        let session = sessions
            .get(space, target.epoch.map(SessionEpoch))
            .map_err(|e| e.to_string())?;
        let memory = session
            .projection
            .get(&target.memory_id)
            .ok_or("PDF memory not found")?;
        require_original(&memory.aggregate, &expected)?;
        let id = memory
            .media_ids
            .get(&expected)
            .ok_or("PDF original media not found")?
            .clone();
        let context = MediaContext {
            attachments_dir: dir,
        };
        let mut hasher = <sha2::Sha256 as sha2::Digest>::new();
        let mut offset = 0u64;
        let mut total = None;
        while total.is_none_or(|total| offset < total) {
            let end = offset + u64::from(MAX_PDF_CHUNK_BYTES) - 1;
            let media = session
                .read_media(&context, &id, Some(&format!("bytes={offset}-{end}")))
                .await
                .map_err(|e| e.to_string())?;
            if total.is_some_and(|total| total != media.total) {
                return Err("The original PDF changed while it was being read".into());
            }
            total = Some(media.total);
            if media.bytes.is_empty() && offset < media.total {
                return Err("Incomplete PDF chunk".into());
            }
            sha2::Digest::update(&mut hasher, &media.bytes[..]);
            offset += media.bytes.len() as u64;
            if media.total == 0 {
                break;
            }
        }
        session.ensure_open().map_err(|e| e.to_string())?;
        if hex::encode(sha2::Digest::finalize(hasher)) != expected {
            return Err("The original PDF did not match its imported hash.".into());
        }
        return Ok(PdfOriginalCheck {
            byte_size: total.unwrap_or(0),
        });
    }
    crate::vault_locks::ensure_memory_open(pool, &target.memory_id).await?;
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    let aggregate = read_memory_aggregate(&mut tx, &target.memory_id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or("PDF memory not found")?;
    require_original(&aggregate, &expected)?;
    let (id, relpath): (String, String) =
        sqlx::query_as("SELECT id, storage_relpath FROM attachments WHERE content_hash = $1")
            .bind(&expected)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
    crate::vault_locks::ensure_attachment_open(&mut *tx, &id).await?;
    tx.commit().await.map_err(|e| e.to_string())?;
    let path = dir.join(relpath);
    let byte_size = tokio::task::spawn_blocking(move || verify_file(&path, &expected))
        .await
        .map_err(|e| e.to_string())??;
    Ok(PdfOriginalCheck { byte_size })
}

fn verify_file(path: &Path, expected: &str) -> Result<u64, String> {
    let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let metadata = file.metadata().map_err(|e| e.to_string())?;
    let stamp = FileStamp {
        len: metadata.len(),
        modified: metadata.modified().ok(),
        hash: expected.to_string(),
    };
    if VERIFIED
        .lock()
        .map_err(|e| e.to_string())?
        .get(path)
        .is_some_and(|known| *known == stamp)
    {
        return Ok(stamp.len);
    }
    let mut hasher = <sha2::Sha256 as sha2::Digest>::new();
    let mut buffer = vec![0u8; VERIFY_BUFFER_BYTES];
    let mut read = 0u64;
    loop {
        let count = file.read(&mut buffer).map_err(|e| e.to_string())?;
        if count == 0 {
            break;
        }
        sha2::Digest::update(&mut hasher, &buffer[..count]);
        read += count as u64;
    }
    if read != stamp.len || hex::encode(sha2::Digest::finalize(hasher)) != expected {
        return Err("The original PDF did not match its imported hash.".into());
    }
    VERIFIED
        .lock()
        .map_err(|e| e.to_string())?
        .insert(path.to_path_buf(), stamp.clone());
    Ok(stamp.len)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stored_original_is_hashed_once_and_refused_when_it_changes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("original.pdf");
        let bytes = b"%PDF-1.7\nhello\n%%EOF\n".repeat(100_000);
        std::fs::write(&path, &bytes).unwrap();
        let hash = crate::pdf_annotations::hash(&bytes);
        assert_eq!(verify_file(&path, &hash).unwrap(), bytes.len() as u64);
        assert!(VERIFIED.lock().unwrap().contains_key(&path));
        assert_eq!(verify_file(&path, &hash).unwrap(), bytes.len() as u64);

        let mut changed = bytes.clone();
        changed[10] ^= 1;
        changed.push(b'\n');
        std::fs::write(&path, &changed).unwrap();
        assert!(verify_file(&path, &hash)
            .unwrap_err()
            .contains("imported hash"));
        assert!(verify_file(&path, &"0".repeat(64)).is_err());
    }
}
