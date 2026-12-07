use std::io::Read;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use super::files::partial_dir;
use crate::sync::protocol::{BlobKey, ProtocolError, CHUNK_BYTES};

const HASH_BUFFER_BYTES: usize = 1024 * 1024;

pub struct ResumePoint {
    pub from_chunk: u32,
    pub hasher: Sha256,
}

impl ResumePoint {
    pub fn fresh() -> Self {
        Self {
            from_chunk: 0,
            hasher: Sha256::new(),
        }
    }

    pub fn is_fresh(&self) -> bool {
        self.from_chunk == 0
    }

    pub fn prefix_sha256(&self) -> String {
        hex::encode(self.hasher.clone().finalize())
    }

    pub fn bytes_held(&self) -> u64 {
        self.from_chunk as u64 * CHUNK_BYTES as u64
    }
}

pub fn partial_path(root: &Path, key: &BlobKey) -> Result<PathBuf, ProtocolError> {
    let name = match key {
        BlobKey::File(hash) => format!("file-{hash}.part"),
        BlobKey::Object(id) => format!("object-{id}.part"),
        BlobKey::Thumbnail(hash) => format!("thumbnail-{hash}.part"),
        _ => {
            return Err(ProtocolError::Local(
                "only files, thumbnails and sealed objects are kept as partial transfers"
                    .to_string(),
            ))
        }
    };
    if !key.is_well_formed() {
        return Err(ProtocolError::Local("bad transfer key".to_string()));
    }
    Ok(partial_dir(root).join(name))
}

pub async fn prepare_resume(path: &Path, expected_len: u64) -> Result<ResumePoint, ProtocolError> {
    let path = path.to_path_buf();
    tokio::task::spawn_blocking(move || prepare_resume_blocking(&path, expected_len))
        .await
        .map_err(|error| ProtocolError::Local(error.to_string()))?
}

fn prepare_resume_blocking(path: &Path, expected_len: u64) -> Result<ResumePoint, ProtocolError> {
    let metadata = match std::fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(ResumePoint::fresh())
        }
        Err(error) => return Err(error.into()),
    };
    if !metadata.is_file() || expected_len == 0 {
        remove_quietly(path);
        return Ok(ResumePoint::fresh());
    }
    let last_chunk_index = (expected_len - 1) / CHUNK_BYTES as u64;
    let held_chunks = (metadata.len() / CHUNK_BYTES as u64).min(last_chunk_index);
    if held_chunks == 0 {
        remove_quietly(path);
        return Ok(ResumePoint::fresh());
    }
    let keep_len = held_chunks * CHUNK_BYTES as u64;
    let hasher = hash_prefix_and_truncate(path, keep_len)?;
    Ok(ResumePoint {
        from_chunk: held_chunks as u32,
        hasher,
    })
}

fn hash_prefix_and_truncate(path: &Path, keep_len: u64) -> Result<Sha256, ProtocolError> {
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)?;
    file.set_len(keep_len)?;
    Ok(hash_reader(file, keep_len)?)
}

pub fn hash_prefix(path: &Path, len: u64) -> std::io::Result<String> {
    let file = std::fs::File::open(path)?;
    Ok(hex::encode(hash_reader(file, len)?.finalize()))
}

fn hash_reader(mut reader: impl Read, len: u64) -> std::io::Result<Sha256> {
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; HASH_BUFFER_BYTES];
    let mut remaining = len;
    while remaining > 0 {
        let want = remaining.min(buffer.len() as u64) as usize;
        reader.read_exact(&mut buffer[..want])?;
        hasher.update(&buffer[..want]);
        remaining -= want as u64;
    }
    Ok(hasher)
}

pub fn remove_quietly(path: &Path) {
    let _ = std::fs::remove_file(path);
}

pub fn is_partial_name(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".part") else {
        return false;
    };
    match stem.split_once('-') {
        Some(("file" | "thumbnail", hash)) => crate::aggregate::is_content_hash(hash),
        Some(("object", id)) => crate::sync::protocol::is_opaque_id(id),
        _ => false,
    }
}
