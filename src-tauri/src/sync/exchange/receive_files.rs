use std::collections::HashSet;
use std::path::PathBuf;

use tokio::io::{AsyncRead, AsyncWrite};

use super::fetch::{Attempt, Fetched, Wanted};
use super::files::{file_exists_with_len, publish, resolve_inside};
use super::puller::Pull;
use super::receive_plain::{distinct_hashes, Prepared};
use crate::aggregate::FileRecord;
use crate::storage_paths::{attachment_relpath, thumbnail_relpath};
use crate::sync::protocol::{BlobKey, Frame, ProtocolError};

pub const MAX_TRANSFER_FILE_BYTES: u64 = 1024 * 1024 * 1024;
const MAX_FILES_PER_REQUEST: usize = 32;
const MAX_TRANSFER_THUMBNAIL_BYTES: u64 = 16 * 1024 * 1024;

async fn file_is_present(path: &std::path::Path) -> bool {
    tokio::fs::symlink_metadata(path)
        .await
        .is_ok_and(|metadata| metadata.is_file() && metadata.len() > 0)
}

async fn build_display_copy(original: PathBuf, mime_type: String) {
    if !crate::media::display::needs_display_copy(&mime_type) {
        return;
    }
    let built = tokio::task::spawn_blocking(move || {
        crate::media::display::ensure_copy(&original, &mime_type)
    })
    .await;
    match built {
        Ok(Ok(_)) => {}
        Ok(Err(error)) => log::warn!("[sync] no display copy for a received file: {error}"),
        Err(error) => log::warn!("[sync] display copy task failed: {error}"),
    }
}

struct FileNeed {
    key: BlobKey,
    hash: String,
    mime_type: String,
    destination: PathBuf,
    max_len: u64,
    exact_len: Option<u64>,
    expected_sha: Option<String>,
    must_match_announced_sha: bool,
}

impl<R, W> Pull<'_, R, W>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    pub(super) async fn fetch_files_for(
        &mut self,
        prepared: Vec<Prepared>,
    ) -> Result<Vec<Prepared>, ProtocolError> {
        let records = distinct_hashes(prepared.iter().flat_map(|item| item.files()));
        let mut needs = Vec::new();
        let mut unusable = HashSet::new();
        for record in records {
            match self.file_needs(record).await? {
                Ok(found) => needs.extend(found),
                Err(reason) => {
                    self.report
                        .reject(format!("file {}", record.content_hash), reason);
                    unusable.insert(record.content_hash.clone());
                }
            }
        }
        for batch in needs.chunks(MAX_FILES_PER_REQUEST) {
            unusable.extend(self.fetch_file_batch(batch).await?);
        }
        let mut usable = Vec::new();
        for item in prepared {
            let blocked = item
                .files()
                .iter()
                .any(|file| unusable.contains(&file.content_hash));
            if blocked {
                self.report.reject(
                    format!("version {}", item.version_id()),
                    "an attachment file could not be fetched, so the memory was not applied",
                );
            } else {
                usable.push(item);
            }
        }
        Ok(usable)
    }

    async fn file_needs(
        &self,
        record: &FileRecord,
    ) -> Result<Result<Vec<FileNeed>, String>, ProtocolError> {
        if record.byte_size < 0 || record.byte_size as u64 > MAX_TRANSFER_FILE_BYTES {
            return Ok(Err("the file size is outside the allowed range".to_string()));
        }
        if crate::vault_locks::hash_lock(&self.ctx.pool, &record.content_hash)
            .await?
            .is_locked()
        {
            return Ok(Ok(Vec::new()));
        }
        let mut needs = Vec::new();
        let original = self.original_destination(record).await?;
        let original = match original {
            Ok(path) => path,
            Err(reason) => return Ok(Err(reason)),
        };
        if !file_exists_with_len(&original, record.byte_size as u64).await {
            needs.push(FileNeed {
                key: BlobKey::File(record.content_hash.clone()),
                hash: record.content_hash.clone(),
                mime_type: record.mime_type.clone(),
                destination: original,
                max_len: record.byte_size as u64,
                exact_len: Some(record.byte_size as u64),
                expected_sha: Some(record.content_hash.clone()),
                must_match_announced_sha: false,
            });
        }
        if record.thumbnail.is_some() {
            let destination = match self.thumbnail_destination(record).await? {
                Ok(path) => path,
                Err(reason) => return Ok(Err(reason)),
            };
            if !file_is_present(&destination).await {
                needs.push(FileNeed {
                    key: BlobKey::Thumbnail(record.content_hash.clone()),
                    hash: record.content_hash.clone(),
                    mime_type: record.mime_type.clone(),
                    destination,
                    max_len: MAX_TRANSFER_THUMBNAIL_BYTES,
                    exact_len: None,
                    expected_sha: None,
                    must_match_announced_sha: true,
                });
            }
        }
        Ok(Ok(needs))
    }

    async fn original_destination(
        &self,
        record: &FileRecord,
    ) -> Result<Result<PathBuf, String>, ProtocolError> {
        let known: Option<String> =
            sqlx::query_scalar("SELECT storage_relpath FROM attachments WHERE content_hash = $1")
                .bind(&record.content_hash)
                .fetch_optional(&self.ctx.pool)
                .await?;
        let relpath =
            known.unwrap_or_else(|| attachment_relpath(&record.content_hash, &record.mime_type));
        Ok(resolve_inside(&self.ctx.attachments, &relpath).map_err(|e| e.to_string()))
    }

    async fn thumbnail_destination(
        &self,
        record: &FileRecord,
    ) -> Result<Result<PathBuf, String>, ProtocolError> {
        let known: Option<String> = sqlx::query_scalar(
            "SELECT t.storage_relpath FROM attachment_thumbs t
             JOIN attachments a ON a.id = t.attachment_id WHERE a.content_hash = $1",
        )
        .bind(&record.content_hash)
        .fetch_optional(&self.ctx.pool)
        .await?;
        let relpath = known.unwrap_or_else(|| thumbnail_relpath(&record.content_hash));
        Ok(resolve_inside(&self.ctx.attachments, &relpath).map_err(|e| e.to_string()))
    }

    async fn fetch_file_batch(&mut self, batch: &[FileNeed]) -> Result<Vec<String>, ProtocolError> {
        self.report.requested_files += batch.len() as u32;
        let mut planned_bytes = 0u64;
        let mut fresh = Vec::new();
        let mut resumed = Vec::new();
        let mut failed = Vec::new();
        for need in batch {
            match self
                .prepare_attempt(need.wanted(), &mut planned_bytes)
                .await?
            {
                Some(attempt) if attempt.is_fresh() => fresh.push((need, attempt)),
                Some(attempt) => resumed.push((need, attempt)),
                None => failed.push(need.hash.clone()),
            }
        }
        if !fresh.is_empty() {
            let attempts: Vec<&Attempt> = fresh.iter().map(|(_, attempt)| attempt).collect();
            self.request_fresh(&attempts).await?;
        }
        for (need, attempt) in fresh {
            if !self.finish_file(need, attempt).await? {
                failed.push(need.hash.clone());
            }
        }
        for (need, attempt) in resumed {
            self.request_resumed(&attempt).await?;
            if !self.finish_file(need, attempt).await? {
                failed.push(need.hash.clone());
            }
        }
        Ok(failed)
    }

    async fn finish_file(
        &mut self,
        need: &FileNeed,
        attempt: Attempt,
    ) -> Result<bool, ProtocolError> {
        let Fetched::Complete(staged) = self.receive_attempt(attempt).await? else {
            return Ok(false);
        };
        publish(&self.ctx.attachments, staged.path(), &need.destination).await?;
        self.report.files_stored += 1;
        if matches!(need.key, BlobKey::File(_)) {
            build_display_copy(need.destination.clone(), need.mime_type.clone()).await;
        }
        Ok(true)
    }
}

impl FileNeed {
    fn wanted(&self) -> Wanted {
        Wanted {
            key: self.key.clone(),
            label: format!("file {}", self.hash),
            max_len: self.max_len,
            exact_len: self.exact_len,
            expected_sha: self.expected_sha.clone(),
            must_match_announced_sha: self.must_match_announced_sha,
        }
    }
}
