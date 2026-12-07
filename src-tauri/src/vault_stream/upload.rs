use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::SyncSender;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use zeroize::Zeroizing;

use super::image::{describe_image, wants_thumbnail, ImageThumbnail};
use super::pipe::{channel, Message, PipeReader};
use super::seal::{seal_reader_to_file, seal_source_to_file, SealedFile};
use super::source::OriginalSource;
use crate::vault::{ObjectId, ObjectRole, UnlockedSpace, VaultError, MAX_OBJECT_PLAINTEXT};
use crate::vault_files;

pub const MAX_PENDING_UPLOADS: usize = 16;
const UPLOAD_SLOTS: usize = 4;

pub struct UploadRequest {
    pub name: Option<String>,
    pub mime_type: String,
    pub declared_len: u64,
}

pub struct SealedPart {
    pub object_id: ObjectId,
    pub plaintext_len: u64,
    pub sealed: SealedFile,
}

pub struct SealedThumbnail {
    pub part: SealedPart,
    pub width: u32,
    pub height: u32,
}

pub struct FinishedUpload {
    pub name: Option<String>,
    pub mime_type: String,
    pub content_hash: String,
    pub byte_size: u64,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub original: SealedPart,
    pub thumbnail: Option<SealedThumbnail>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadSummary {
    pub content_hash: String,
    pub byte_size: u64,
    pub has_thumbnail: bool,
}

struct Receiving {
    request: UploadRequest,
    space: Arc<UnlockedSpace>,
    attachments: PathBuf,
    object_id: ObjectId,
    received: u64,
    sender: Option<SyncSender<Message>>,
    worker: Option<JoinHandle<Result<SealedFile, VaultError>>>,
    thumbnail_source: Option<Zeroizing<Vec<u8>>>,
}

struct Finished {
    upload: FinishedUpload,
    attachments: PathBuf,
}

enum Entry {
    Receiving(Receiving),
    Finished(Finished),
}

#[derive(Default)]
pub struct UploadBook {
    entries: Mutex<HashMap<String, Entry>>,
}

impl UploadBook {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Entry>> {
        self.entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn begin(
        &self,
        space: Arc<UnlockedSpace>,
        attachments: &Path,
        request: UploadRequest,
    ) -> Result<String, VaultError> {
        if request.declared_len == 0 {
            return Err(VaultError::InvalidObject("the file is empty"));
        }
        if request.declared_len > MAX_OBJECT_PLAINTEXT {
            return Err(VaultError::TooLarge {
                bytes: request.declared_len,
                limit: MAX_OBJECT_PLAINTEXT,
            });
        }
        let mut entries = self.lock();
        if entries.len() >= MAX_PENDING_UPLOADS {
            return Err(VaultError::InvalidObject("too many uploads are pending"));
        }
        let object_id = ObjectId::random();
        let target = vault_files::upload_path(attachments, &object_id.to_hex())
            .map_err(|e| VaultError::Io(std::io::Error::other(e)))?;
        let (sender, reader) = channel(UPLOAD_SLOTS);
        let worker = spawn_sealer(&space, object_id, request.declared_len, reader, target);
        let thumbnail_source = wants_thumbnail(&request.mime_type, request.declared_len)
            .then(|| Zeroizing::new(Vec::with_capacity(request.declared_len as usize)));
        let upload_id = ObjectId::random().to_hex();
        entries.insert(
            upload_id.clone(),
            Entry::Receiving(Receiving {
                request,
                space,
                attachments: attachments.to_path_buf(),
                object_id,
                received: 0,
                sender: Some(sender),
                worker: Some(worker),
                thumbnail_source,
            }),
        );
        Ok(upload_id)
    }

    pub fn push(&self, upload_id: &str, chunk: Zeroizing<Vec<u8>>) -> Result<(), VaultError> {
        let sender = {
            let mut entries = self.lock();
            let Some(Entry::Receiving(receiving)) = entries.get_mut(upload_id) else {
                return Err(VaultError::InvalidObject("no such upload is receiving"));
            };
            let after = receiving.received + chunk.len() as u64;
            if after > receiving.request.declared_len {
                return Err(VaultError::InvalidObject(
                    "the upload is longer than it declared",
                ));
            }
            receiving.received = after;
            if let Some(source) = receiving.thumbnail_source.as_mut() {
                source.extend_from_slice(&chunk);
            }
            receiving
                .sender
                .clone()
                .ok_or(VaultError::InvalidObject("the upload was closed"))?
        };
        sender
            .send(Ok(chunk))
            .map_err(|_| VaultError::InvalidObject("the upload stopped"))
    }

    pub fn finish(&self, upload_id: &str) -> Result<UploadSummary, VaultError> {
        let receiving = match self.lock().remove(upload_id) {
            Some(Entry::Receiving(receiving)) => receiving,
            Some(other) => {
                self.lock().insert(upload_id.to_string(), other);
                return Err(VaultError::InvalidObject("the upload is already finished"));
            }
            None => return Err(VaultError::InvalidObject("no such upload")),
        };
        let attachments = receiving.attachments.clone();
        let finished = complete(receiving)?;
        let summary = UploadSummary {
            content_hash: finished.content_hash.clone(),
            byte_size: finished.byte_size,
            has_thumbnail: finished.thumbnail.is_some(),
        };
        self.lock().insert(
            upload_id.to_string(),
            Entry::Finished(Finished {
                upload: finished,
                attachments,
            }),
        );
        Ok(summary)
    }

    pub fn claim(&self, upload_id: &str) -> Result<FinishedUpload, VaultError> {
        let finished = match self.lock().remove(upload_id) {
            Some(Entry::Finished(finished)) => finished,
            Some(other) => {
                self.lock().insert(upload_id.to_string(), other);
                return Err(VaultError::InvalidObject("the upload is not finished"));
            }
            None => return Err(VaultError::InvalidObject("no such upload")),
        };
        let parts = std::iter::once(&finished.upload.original)
            .chain(finished.upload.thumbnail.as_ref().map(|t| &t.part));
        for part in parts {
            vault_files::claim_upload(&finished.attachments, &part.object_id.to_hex())
                .map_err(|e| VaultError::Io(std::io::Error::other(e)))?;
        }
        Ok(finished.upload)
    }

    pub fn cancel(&self, upload_id: &str) {
        if let Some(entry) = self.lock().remove(upload_id) {
            discard(entry);
        }
    }

    pub fn abandon_all(&self) {
        let drained: Vec<Entry> = self.lock().drain().map(|(_, entry)| entry).collect();
        for entry in drained {
            discard(entry);
        }
    }

    #[cfg(test)]
    pub fn pending(&self) -> usize {
        self.lock().len()
    }
}

impl Drop for UploadBook {
    fn drop(&mut self) {
        self.abandon_all();
    }
}

fn spawn_sealer(
    space: &Arc<UnlockedSpace>,
    object_id: ObjectId,
    declared_len: u64,
    mut reader: PipeReader,
    target: PathBuf,
) -> JoinHandle<Result<SealedFile, VaultError>> {
    let space = Arc::clone(space);
    std::thread::spawn(move || {
        seal_reader_to_file(
            &space,
            object_id,
            ObjectRole::Original,
            declared_len,
            &mut reader,
            &target,
            None,
        )
    })
}

fn complete(mut receiving: Receiving) -> Result<FinishedUpload, VaultError> {
    let declared = receiving.request.declared_len;
    let all_arrived = receiving.received == declared;
    receiving.sender = None;
    let worker = receiving.worker.take();
    let sealed = worker
        .map(|worker| worker.join())
        .transpose()
        .map_err(|_| VaultError::InvalidObject("the sealing worker stopped"))?;
    let outcome = match (all_arrived, sealed) {
        (true, Some(Ok(sealed))) => Ok(sealed),
        (true, Some(Err(error))) => Err(error),
        _ => Err(VaultError::InvalidObject(
            "the upload ended before all of its bytes arrived",
        )),
    };
    let sealed = match outcome {
        Ok(sealed) => sealed,
        Err(error) => {
            remove_upload_file(&receiving.attachments, receiving.object_id);
            return Err(error);
        }
    };
    finish_with_thumbnail(receiving, sealed)
}

fn finish_with_thumbnail(
    mut receiving: Receiving,
    sealed: SealedFile,
) -> Result<FinishedUpload, VaultError> {
    let description = receiving
        .thumbnail_source
        .take()
        .map(|source| describe_image(&receiving.request.mime_type, &source))
        .unwrap_or_default();
    let thumbnail = match description.thumbnail {
        Some(thumbnail) => {
            match seal_thumbnail(&receiving.space, &receiving.attachments, thumbnail) {
                Ok(sealed_thumbnail) => Some(sealed_thumbnail),
                Err(error) => {
                    remove_upload_file(&receiving.attachments, receiving.object_id);
                    return Err(error);
                }
            }
        }
        None => None,
    };
    Ok(FinishedUpload {
        name: receiving.request.name.take(),
        mime_type: std::mem::take(&mut receiving.request.mime_type),
        content_hash: sealed.content_hash.clone(),
        byte_size: receiving.request.declared_len,
        width: description.width,
        height: description.height,
        original: SealedPart {
            object_id: receiving.object_id,
            plaintext_len: receiving.request.declared_len,
            sealed,
        },
        thumbnail,
    })
}

fn seal_thumbnail(
    space: &Arc<UnlockedSpace>,
    attachments: &Path,
    thumbnail: ImageThumbnail,
) -> Result<SealedThumbnail, VaultError> {
    let object_id = ObjectId::random();
    let target = vault_files::upload_path(attachments, &object_id.to_hex())
        .map_err(|e| VaultError::Io(std::io::Error::other(e)))?;
    let plaintext_len = thumbnail.bytes.len() as u64;
    let (width, height) = (thumbnail.width, thumbnail.height);
    let source = OriginalSource::Memory(Arc::new(thumbnail.bytes));
    let sealed = seal_source_to_file(
        space,
        object_id,
        ObjectRole::Thumbnail,
        &source,
        &target,
        None,
    )?;
    Ok(SealedThumbnail {
        part: SealedPart {
            object_id,
            plaintext_len,
            sealed,
        },
        width,
        height,
    })
}

fn remove_upload_file(attachments: &Path, object_id: ObjectId) {
    if let Ok(path) = vault_files::upload_path(attachments, &object_id.to_hex()) {
        let _ = std::fs::remove_file(path);
    }
}

fn discard(entry: Entry) {
    match entry {
        Entry::Receiving(mut receiving) => {
            receiving.sender = None;
            if let Some(worker) = receiving.worker.take() {
                let _ = worker.join();
            }
            remove_upload_file(&receiving.attachments, receiving.object_id);
        }
        Entry::Finished(finished) => {
            remove_upload_file(&finished.attachments, finished.upload.original.object_id);
            if let Some(thumbnail) = &finished.upload.thumbnail {
                remove_upload_file(&finished.attachments, thumbnail.part.object_id);
            }
        }
    }
}
