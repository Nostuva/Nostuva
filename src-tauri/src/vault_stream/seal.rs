use std::fs::{self, File};
use std::io::{BufWriter, Read, Write};
use std::path::Path;

use super::hashing::HashingReader;
use super::source::OriginalSource;
use crate::vault::{
    seal_object, ObjectDigest, ObjectId, ObjectRole, UnlockedSpace, VaultError, OBJECT_HEADER_LEN,
};
use crate::vault_files;

const WRITE_BUFFER_LEN: usize = 1024 * 1024;

pub struct SealedFile {
    pub header: Vec<u8>,
    pub digest: ObjectDigest,
    pub content_hash: String,
}

pub fn seal_source_to_file(
    space: &UnlockedSpace,
    object_id: ObjectId,
    role: ObjectRole,
    source: &OriginalSource,
    target: &Path,
    expected_hash: Option<&str>,
) -> Result<SealedFile, VaultError> {
    let len = source.len();
    source.with_reader(|reader| {
        seal_reader_to_file(space, object_id, role, len, reader, target, expected_hash)
    })
}

pub fn seal_reader_to_file(
    space: &UnlockedSpace,
    object_id: ObjectId,
    role: ObjectRole,
    plaintext_len: u64,
    reader: &mut dyn Read,
    target: &Path,
    expected_hash: Option<&str>,
) -> Result<SealedFile, VaultError> {
    let outcome = write_and_check(
        space,
        object_id,
        role,
        plaintext_len,
        reader,
        target,
        expected_hash,
    );
    if outcome.is_err() {
        let _ = fs::remove_file(target);
    }
    outcome
}

fn write_and_check(
    space: &UnlockedSpace,
    object_id: ObjectId,
    role: ObjectRole,
    plaintext_len: u64,
    reader: &mut dyn Read,
    target: &Path,
    expected_hash: Option<&str>,
) -> Result<SealedFile, VaultError> {
    let file = vault_files::create_for_writing(target).map_err(VaultError::Io)?;
    let mut writer = BufWriter::with_capacity(WRITE_BUFFER_LEN, file);
    let mut hashing = HashingReader::new(reader);
    let digest = seal_object(
        space,
        object_id,
        role,
        plaintext_len,
        &mut hashing,
        &mut writer,
    )?;
    let content_hash = hashing.finish();
    if expected_hash.is_some_and(|expected| expected != content_hash) {
        return Err(VaultError::ContentMismatch);
    }
    writer.flush()?;
    let file = writer
        .into_inner()
        .map_err(|e| VaultError::Io(e.into_error()))?;
    file.sync_all()?;
    vault_files::sync_parent(target).map_err(VaultError::Io)?;
    Ok(SealedFile {
        header: read_header(target)?,
        digest,
        content_hash,
    })
}

fn read_header(path: &Path) -> Result<Vec<u8>, VaultError> {
    let mut header = vec![0u8; OBJECT_HEADER_LEN];
    File::open(path)?.read_exact(&mut header)?;
    Ok(header)
}
