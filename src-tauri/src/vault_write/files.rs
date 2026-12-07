use std::path::Path;
use std::sync::Arc;

use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use super::now_ms;
use crate::aggregate::{FileRecord, FileThumbnailRecord};
use crate::commands::spaces::protect::StagedObject;
use crate::vault::{ObjectId, ObjectRef, ObjectRole, UnlockedSpace};
use crate::vault_files;
use crate::vault_session::{SessionError, SessionResult};
use crate::vault_stream::{seal_source_to_file, FinishedUpload, HashingReader, OriginalSource};

const SEALED_THUMBNAIL_LIMIT: u64 = 8 * 1024 * 1024;

pub struct StagedPart {
    pub reference: ObjectRef,
    pub object: StagedObject,
}

pub struct PresealedFile {
    pub original: StagedPart,
    pub thumbnail: Option<StagedPart>,
}

pub enum Original {
    Source(OriginalSource),
    Presealed(Box<PresealedFile>),
}

impl Original {
    #[cfg(test)]
    pub fn bytes(bytes: Vec<u8>) -> Self {
        Self::Source(OriginalSource::memory(bytes))
    }

    pub fn len(&self) -> u64 {
        match self {
            Self::Source(source) => source.len(),
            Self::Presealed(sealed) => sealed.original.reference.plaintext_len,
        }
    }
}

pub struct PortableFile {
    pub record: FileRecord,
    pub original: Original,
    pub thumbnail: Option<Zeroizing<Vec<u8>>>,
}

impl PortableFile {
    pub(crate) fn from_memory(
        record: FileRecord,
        original: Arc<Zeroizing<Vec<u8>>>,
        thumbnail: Option<Zeroizing<Vec<u8>>>,
    ) -> Self {
        Self {
            record,
            original: Original::Source(OriginalSource::Memory(original)),
            thumbnail,
        }
    }
}

pub fn normalized_mime(name: Option<&str>, mime_type: &str) -> String {
    crate::media::mime::resolve_mime_type(name, mime_type)
}

pub fn verify_hash(file: &PortableFile) -> SessionResult<()> {
    let describes = |what: &str| {
        SessionError::Invalid(format!(
            "file {} does not match its recorded {what}",
            file.record
                .original_name
                .as_deref()
                .unwrap_or("without a name")
        ))
    };
    if file.original.len() as i64 != file.record.byte_size {
        return Err(describes("size"));
    }
    if let Original::Source(OriginalSource::Memory(bytes)) = &file.original {
        if hex::encode(Sha256::digest(&bytes[..])) != file.record.content_hash {
            return Err(describes("hash"));
        }
    }
    Ok(())
}

pub async fn seal_original(
    attachments: &Path,
    space: &Arc<UnlockedSpace>,
    source: OriginalSource,
    expected_hash: Option<String>,
) -> SessionResult<(ObjectRef, StagedObject)> {
    seal_source(
        attachments,
        space,
        ObjectRole::Original,
        source,
        expected_hash.clone(),
        expected_hash,
    )
    .await
}

pub async fn seal_thumbnail(
    attachments: &Path,
    space: &Arc<UnlockedSpace>,
    owner_content_hash: &str,
    bytes: Zeroizing<Vec<u8>>,
) -> SessionResult<(ObjectRef, StagedObject)> {
    seal_source(
        attachments,
        space,
        ObjectRole::Thumbnail,
        OriginalSource::Memory(Arc::new(bytes)),
        None,
        Some(owner_content_hash.to_string()),
    )
    .await
}

async fn seal_source(
    attachments: &Path,
    space: &Arc<UnlockedSpace>,
    role: ObjectRole,
    source: OriginalSource,
    expected_hash: Option<String>,
    recorded_hash: Option<String>,
) -> SessionResult<(ObjectRef, StagedObject)> {
    let object_id = ObjectId::random();
    let plaintext_len = source.len();
    let staged =
        vault_files::staged_path(attachments, &object_id.to_hex()).map_err(SessionError::Files)?;
    let space = Arc::clone(space);
    let sealed = tokio::task::spawn_blocking(move || {
        seal_source_to_file(
            &space,
            object_id,
            role,
            &source,
            &staged,
            expected_hash.as_deref(),
        )
    })
    .await
    .map_err(|e| SessionError::Files(e.to_string()))??;
    let reference = ObjectRef {
        object_id,
        role,
        content_hash: recorded_hash.unwrap_or(sealed.content_hash),
        plaintext_len,
        ciphertext_len: sealed.digest.ciphertext_len,
        ciphertext_sha256: sealed.digest.ciphertext_sha256_hex(),
    };
    Ok((
        reference,
        StagedObject {
            header: sealed.header,
            digest: sealed.digest,
        },
    ))
}

pub async fn seal_portable(
    attachments: &Path,
    space: &Arc<UnlockedSpace>,
    file: PortableFile,
) -> SessionResult<(FileRecord, Vec<ObjectRef>, Vec<StagedObject>)> {
    let PortableFile {
        mut record,
        original,
        thumbnail,
    } = file;
    let mut references = Vec::new();
    let mut staged = Vec::new();
    let owner_hash = record.content_hash.clone();
    match original {
        Original::Source(source) => {
            let (reference, object) =
                seal_original(attachments, space, source, Some(owner_hash.clone())).await?;
            references.push(reference);
            staged.push(object);
            match thumbnail {
                Some(bytes) => {
                    let (reference, object) =
                        seal_thumbnail(attachments, space, &owner_hash, bytes).await?;
                    references.push(reference);
                    staged.push(object);
                }
                None => record.thumbnail = None,
            }
        }
        Original::Presealed(sealed) => {
            let PresealedFile {
                original,
                thumbnail,
            } = *sealed;
            for part in std::iter::once(original).chain(thumbnail) {
                references.push(part.reference);
                staged.push(part.object);
            }
            if references.len() == 1 {
                record.thumbnail = None;
            }
        }
    }
    Ok((record, references, staged))
}

pub fn sealed_source(
    attachments: &Path,
    space: &Arc<UnlockedSpace>,
    reference: &ObjectRef,
) -> SessionResult<OriginalSource> {
    let path = vault_files::object_path(attachments, &reference.object_id.to_hex())
        .map_err(SessionError::Files)?;
    Ok(OriginalSource::Sealed {
        path,
        space: Arc::clone(space),
        object_id: reference.object_id,
        role: reference.role,
        len: reference.plaintext_len,
    })
}

pub async fn open_sealed_thumbnail(
    attachments: &Path,
    space: &Arc<UnlockedSpace>,
    reference: &ObjectRef,
) -> SessionResult<Zeroizing<Vec<u8>>> {
    let source = sealed_source(attachments, space, reference)?;
    tokio::task::spawn_blocking(move || source.read_all(SEALED_THUMBNAIL_LIMIT))
        .await
        .map_err(|e| SessionError::Files(e.to_string()))?
        .map_err(SessionError::from)
}

pub async fn write_plain_copy(
    original: &Original,
    target: std::path::PathBuf,
    expected_hash: &str,
) -> SessionResult<()> {
    let Original::Source(source) = original else {
        return Err(SessionError::Invalid(
            "a sealed copy cannot be written to the library".to_string(),
        ));
    };
    let source = source.clone();
    let expected_hash = expected_hash.to_string();
    tokio::task::spawn_blocking(move || -> SessionResult<()> {
        let outcome = copy_and_check(&source, &target, &expected_hash);
        if outcome.is_err() {
            let _ = std::fs::remove_file(&target);
        }
        outcome
    })
    .await
    .map_err(|e| SessionError::Files(e.to_string()))?
}

fn copy_and_check(
    source: &OriginalSource,
    target: &Path,
    expected_hash: &str,
) -> SessionResult<()> {
    let file = vault_files::create_for_writing(target)?;
    let mut writer = std::io::BufWriter::new(file);
    let hash = source.with_reader(|reader| {
        let mut hashing = HashingReader::new(reader);
        std::io::copy(&mut hashing, &mut writer)?;
        Ok(hashing.finish())
    })?;
    if hash != expected_hash {
        return Err(crate::vault::VaultError::ContentMismatch.into());
    }
    std::io::Write::flush(&mut writer)?;
    let file = writer.into_inner().map_err(|e| e.into_error())?;
    file.sync_all()?;
    vault_files::sync_parent(target)?;
    Ok(())
}

pub fn presealed_file(upload: FinishedUpload) -> PortableFile {
    let FinishedUpload {
        name,
        mime_type,
        content_hash,
        byte_size,
        width,
        height,
        original,
        thumbnail,
    } = upload;
    let staged_part = |part: crate::vault_stream::SealedPart, role, owner: &str| StagedPart {
        reference: ObjectRef {
            object_id: part.object_id,
            role,
            content_hash: owner.to_string(),
            plaintext_len: part.plaintext_len,
            ciphertext_len: part.sealed.digest.ciphertext_len,
            ciphertext_sha256: part.sealed.digest.ciphertext_sha256_hex(),
        },
        object: StagedObject {
            header: part.sealed.header,
            digest: part.sealed.digest,
        },
    };
    let thumbnail_record = thumbnail.as_ref().map(|sealed| FileThumbnailRecord {
        mime_type: "image/webp".to_string(),
        byte_size: sealed.part.plaintext_len as i64,
        width: Some(sealed.width as i64),
        height: Some(sealed.height as i64),
    });
    PortableFile {
        record: FileRecord {
            content_hash: content_hash.clone(),
            mime_type,
            byte_size: byte_size as i64,
            width,
            height,
            original_name: name,
            created_at: now_ms(),
            thumbnail: thumbnail_record,
        },
        original: Original::Presealed(Box::new(PresealedFile {
            original: staged_part(original, ObjectRole::Original, &content_hash),
            thumbnail: thumbnail
                .map(|sealed| staged_part(sealed.part, ObjectRole::Thumbnail, &content_hash)),
        })),
        thumbnail: None,
    }
}

pub fn staged_object_ids(file: &PortableFile) -> Vec<String> {
    match &file.original {
        Original::Presealed(sealed) => std::iter::once(&sealed.original)
            .chain(sealed.thumbnail.as_ref())
            .map(|part| part.reference.object_id.to_hex())
            .collect(),
        Original::Source(_) => Vec::new(),
    }
}

pub fn discard_staged_ids(attachments: &Path, object_ids: &[String]) {
    for object_id in object_ids {
        if let Ok(path) = vault_files::staged_path(attachments, object_id) {
            let _ = std::fs::remove_file(path);
        }
    }
}
