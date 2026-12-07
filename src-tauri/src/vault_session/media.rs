use std::fs::File;
use std::path::Path;
use std::sync::Arc;

use zeroize::Zeroizing;

use super::error::{SessionError, SessionResult};
use super::projection::MediaEntry;
use super::session::Session;
use crate::byte_range::{parse_range, RangeOutcome};
use crate::vault::{open_object_range, ObjectRole};
use crate::vault_files;

pub const MAX_RANGE_BYTES: u64 = 2 * 1024 * 1024;
pub const MAX_WHOLE_BYTES: u64 = 32 * 1024 * 1024;

pub struct MediaContext<'a> {
    pub attachments_dir: &'a Path,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    Whole,
    Partial { start: u64, end: u64 },
    Unsatisfiable,
}

pub struct MediaSlice {
    pub mime_type: String,
    pub total: u64,
    pub delivery: Delivery,
    pub bytes: Zeroizing<Vec<u8>>,
}

impl Session {
    pub fn media_entry(&self, media_id: &str) -> SessionResult<&MediaEntry> {
        self.media
            .get(media_id)
            .ok_or(SessionError::NotFound("media"))
    }

    pub async fn read_media(
        self: &Arc<Self>,
        context: &MediaContext<'_>,
        media_id: &str,
        range_header: Option<&str>,
    ) -> SessionResult<MediaSlice> {
        let entry = self.media_entry(media_id)?.clone();
        self.read_sealed_media(context, entry, range_header).await
    }

    async fn read_sealed_media(
        self: &Arc<Self>,
        context: &MediaContext<'_>,
        entry: MediaEntry,
        range_header: Option<&str>,
    ) -> SessionResult<MediaSlice> {
        let MediaEntry {
            object_id, role, ..
        } = entry;
        let total = entry.plaintext_len;
        let delivery = plan(range_header, total);
        let Some((start, len)) = window(delivery, total) else {
            return Ok(empty(entry.mime_type, total, delivery));
        };
        let bytes = self
            .decrypt(context, object_id, role, total, start, len)
            .await?;
        Ok(MediaSlice {
            mime_type: entry.mime_type,
            total,
            delivery: settle(delivery, start, bytes.len() as u64),
            bytes,
        })
    }
}

pub struct OriginalCopy {
    pub name: String,
    pub bytes: Zeroizing<Vec<u8>>,
}

impl Session {
    pub async fn original_copy(
        self: &Arc<Self>,
        context: &MediaContext<'_>,
        media_id: &str,
        limit: u64,
    ) -> SessionResult<OriginalCopy> {
        let entry = self.media_entry(media_id)?.clone();
        if entry.role != ObjectRole::Original {
            return Err(SessionError::NotFound("media"));
        }
        if entry.plaintext_len > limit {
            return Err(SessionError::Invalid(
                "This file is too large to save from here".into(),
            ));
        }
        let name = self.original_name(media_id);
        let bytes = self
            .decrypt(
                context,
                entry.object_id,
                entry.role,
                entry.plaintext_len,
                0,
                entry.plaintext_len,
            )
            .await?;
        Ok(OriginalCopy { name, bytes })
    }

    pub fn export_extension(&self, media_id: &str, limit: u64) -> SessionResult<String> {
        let entry = self.media_entry(media_id)?;
        if entry.role != ObjectRole::Original {
            return Err(SessionError::NotFound("media"));
        }
        if entry.plaintext_len > limit {
            return Err(SessionError::Invalid(
                "This file is too large to save from here".into(),
            ));
        }
        let name = self.original_name(media_id);
        Ok(Path::new(&name)
            .extension()
            .map(|extension| format!(".{}", extension.to_string_lossy()))
            .unwrap_or_default())
    }

    fn original_name(&self, media_id: &str) -> String {
        self.projection
            .including_trashed()
            .find_map(|memory| {
                let (hash, _) = memory.media_ids.iter().find(|(_, id)| *id == media_id)?;
                memory
                    .aggregate
                    .files
                    .iter()
                    .find(|file| &file.content_hash == hash)?
                    .original_name
                    .clone()
            })
            .and_then(|name| {
                Path::new(&name)
                    .file_name()
                    .map(|file| file.to_string_lossy().into_owned())
            })
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| "export".into())
    }

    async fn decrypt(
        self: &Arc<Self>,
        context: &MediaContext<'_>,
        object_id: crate::vault::ObjectId,
        role: ObjectRole,
        total: u64,
        start: u64,
        len: u64,
    ) -> SessionResult<Zeroizing<Vec<u8>>> {
        let path = vault_files::object_path(context.attachments_dir, &object_id.to_hex())
            .map_err(SessionError::Files)?;
        let session = Arc::clone(self);
        tokio::task::spawn_blocking(move || -> SessionResult<Zeroizing<Vec<u8>>> {
            let unlocked = &session.key;
            let mut file = File::open(&path)?;
            let mut out = Zeroizing::new(Vec::new());
            let range =
                open_object_range(unlocked, object_id, role, &mut file, start, len, &mut *out)?;
            if range.plaintext_len != total {
                return Err(SessionError::Files(
                    "the stored object does not match its manifest".to_string(),
                ));
            }
            Ok(out)
        })
        .await
        .map_err(|e| SessionError::Files(e.to_string()))?
    }
}

impl super::session::Sessions {
    pub async fn export_after_pick(
        &self,
        space_id: &str,
        epoch: super::session::SessionEpoch,
        context: &MediaContext<'_>,
        media_id: &str,
        limit: u64,
    ) -> SessionResult<Zeroizing<Vec<u8>>> {
        let session = self.get(space_id, Some(epoch))?;
        let copy = session.original_copy(context, media_id, limit).await?;
        self.get(space_id, Some(epoch))?;
        Ok(copy.bytes)
    }
}

pub fn slice_in_memory(mime_type: String, whole: &[u8], range_header: Option<&str>) -> MediaSlice {
    let total = whole.len() as u64;
    let delivery = plan(range_header, total);
    let Some((start, len)) = window(delivery, total) else {
        return empty(mime_type, total, delivery);
    };
    let end = (start + len).min(total) as usize;
    let bytes = Zeroizing::new(whole[start as usize..end].to_vec());
    MediaSlice {
        mime_type,
        total,
        delivery: settle(delivery, start, bytes.len() as u64),
        bytes,
    }
}

fn plan(range_header: Option<&str>, total: u64) -> Delivery {
    match parse_range(range_header, total as usize) {
        RangeOutcome::Whole if total > MAX_WHOLE_BYTES => Delivery::Partial {
            start: 0,
            end: MAX_RANGE_BYTES - 1,
        },
        RangeOutcome::Whole => Delivery::Whole,
        RangeOutcome::Partial { start, end } => Delivery::Partial {
            start: start as u64,
            end: end as u64,
        },
        RangeOutcome::Unsatisfiable => Delivery::Unsatisfiable,
    }
}

fn window(delivery: Delivery, total: u64) -> Option<(u64, u64)> {
    match delivery {
        Delivery::Whole if total == 0 => None,
        Delivery::Whole => Some((0, total)),
        Delivery::Partial { start, end } => Some((start, (end - start + 1).min(MAX_RANGE_BYTES))),
        Delivery::Unsatisfiable => None,
    }
}

fn settle(delivery: Delivery, start: u64, written: u64) -> Delivery {
    match delivery {
        Delivery::Partial { .. } if written > 0 => Delivery::Partial {
            start,
            end: start + written - 1,
        },
        other => other,
    }
}

fn empty(mime_type: String, total: u64, delivery: Delivery) -> MediaSlice {
    MediaSlice {
        mime_type,
        total,
        delivery,
        bytes: Zeroizing::new(Vec::new()),
    }
}
