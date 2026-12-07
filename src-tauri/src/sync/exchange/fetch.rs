use std::path::PathBuf;

use tokio::io::{AsyncRead, AsyncWrite};

use super::disk::require_room;
use super::files::StagedFile;
use super::partial::{partial_path, prepare_resume, remove_quietly, ResumePoint};
use super::puller::Pull;
use super::transfer::{receive_blob, Sink};
use crate::sync::protocol::{BlobKey, Frame, ProtocolError};

pub(super) struct Wanted {
    pub key: BlobKey,
    pub label: String,
    pub max_len: u64,
    pub exact_len: Option<u64>,
    pub expected_sha: Option<String>,
    pub must_match_announced_sha: bool,
}

pub(super) struct Attempt {
    wanted: Wanted,
    path: PathBuf,
    resume: ResumePoint,
}

pub(super) enum Fetched {
    Complete(StagedFile),
    Skipped,
}

impl Attempt {
    pub fn key(&self) -> &BlobKey {
        &self.wanted.key
    }

    pub fn is_fresh(&self) -> bool {
        self.resume.is_fresh()
    }
}

impl<R, W> Pull<'_, R, W>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    pub(super) async fn prepare_attempt(
        &mut self,
        wanted: Wanted,
        planned_bytes: &mut u64,
    ) -> Result<Option<Attempt>, ProtocolError> {
        let path = partial_path(&self.ctx.attachments, &wanted.key)?;
        let resume = match wanted.exact_len {
            Some(len) => prepare_resume(&path, len).await?,
            None => {
                remove_quietly(&path);
                ResumePoint::fresh()
            }
        };
        let still_to_arrive = wanted.exact_len.unwrap_or(wanted.max_len) - resume.bytes_held();
        let folder = path.parent().unwrap_or(&self.ctx.attachments);
        let room = require_room(
            self.ctx.disk.as_ref(),
            folder,
            planned_bytes.saturating_add(still_to_arrive),
            self.ctx.disk_reserve_bytes,
        );
        match room {
            Ok(()) => {}
            Err(ProtocolError::DiskFull(reason)) => {
                self.report.disk_full = true;
                self.report.reject(wanted.label, reason);
                return Ok(None);
            }
            Err(error) => return Err(error),
        }
        *planned_bytes += still_to_arrive;
        Ok(Some(Attempt {
            wanted,
            path,
            resume,
        }))
    }

    pub(super) async fn request_resumed(&mut self, attempt: &Attempt) -> Result<(), ProtocolError> {
        self.io
            .send(&Frame::NeedBlobFrom {
                key: attempt.wanted.key.clone(),
                from_chunk: attempt.resume.from_chunk,
                prefix_sha256: attempt.resume.prefix_sha256(),
            })
            .await
    }

    pub(super) async fn request_fresh(
        &mut self,
        attempts: &[&Attempt],
    ) -> Result<(), ProtocolError> {
        let items = attempts
            .iter()
            .map(|attempt| attempt.wanted.key.clone())
            .collect();
        self.io.send(&Frame::NeedBlobs { items }).await
    }

    pub(super) async fn receive_attempt(
        &mut self,
        attempt: Attempt,
    ) -> Result<Fetched, ProtocolError> {
        let Attempt {
            wanted,
            path,
            resume,
        } = attempt;
        let was_fresh = resume.is_fresh();
        let mut staged = if was_fresh {
            StagedFile::create(path.clone()).await?
        } else {
            StagedFile::resume(path.clone(), resume.bytes_held()).await?
        };
        let outcome = receive_blob(
            self.io,
            &wanted.key,
            wanted.max_len,
            Sink::File(&mut staged),
            resume,
            self.ctx.faults.as_ref(),
            &mut self.chunks_seen,
        )
        .await;
        let received = match outcome {
            Ok(received) => received,
            Err(error) => {
                if matches!(error, ProtocolError::DiskFull(_)) {
                    drop(staged);
                    remove_quietly(&path);
                } else {
                    staged.settle_quietly().await;
                }
                return Err(error);
            }
        };
        let Some(received) = received else {
            if was_fresh {
                remove_quietly(&path);
            }
            self.report
                .reject(wanted.label, "the other device does not have this file");
            return Ok(Fetched::Skipped);
        };
        self.report.resumed_bytes += received.resumed_bytes;
        let matches = wanted
            .exact_len
            .map_or(received.len > 0, |len| received.len == len)
            && wanted
                .expected_sha
                .as_ref()
                .is_none_or(|sha| sha == &received.sha256)
            && (!wanted.must_match_announced_sha || received.declared_sha256 == received.sha256);
        if !matches {
            drop(staged);
            remove_quietly(&path);
            self.report
                .reject(wanted.label, "the file received does not match its record");
            return Ok(Fetched::Skipped);
        }
        if let Err(error) = staged.make_durable().await {
            if matches!(error, ProtocolError::DiskFull(_)) {
                drop(staged);
                remove_quietly(&path);
            }
            return Err(error);
        }
        Ok(Fetched::Complete(staged))
    }
}
