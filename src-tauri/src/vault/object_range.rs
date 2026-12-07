use std::io::{Read, Seek, SeekFrom, Write};

use zeroize::Zeroizing;

use super::descriptor::TAG_LEN;
use super::error::VaultError;
use super::header::ObjectRole;
use super::ids::ObjectId;
use super::keys::UnlockedSpace;
use super::object::{
    chunk_aad, chunk_nonce, inspect_object_header, object_cipher, read_exact, Layout,
    CHUNK_PLAIN_LEN, LENGTH_PREFIX, OBJECT_HEADER_LEN,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ObjectRange {
    pub plaintext_len: u64,
    pub written: u64,
}

pub fn open_object_range<R: Read + Seek, W: Write>(
    space: &UnlockedSpace,
    object_id: ObjectId,
    role: ObjectRole,
    reader: &mut R,
    start: u64,
    max_len: u64,
    writer: &mut W,
) -> Result<ObjectRange, VaultError> {
    let mut header_bytes = [0u8; OBJECT_HEADER_LEN];
    reader.seek(SeekFrom::Start(0))?;
    read_exact(reader, &mut header_bytes)?;
    let header = inspect_object_header(&header_bytes)?;
    if header.space_id != space.space_id() {
        return Err(VaultError::WrongSpace);
    }
    if header.object_id != object_id {
        return Err(VaultError::InvalidObject(
            "the object id differs from the one requested",
        ));
    }
    let layout = Layout::for_header(&header)?;
    if reader.seek(SeekFrom::End(0))? != layout.ciphertext_len() {
        return Err(VaultError::InvalidObject(
            "the stored length differs from the header",
        ));
    }
    let cipher = object_cipher(space, &header, role);
    let decrypt_chunk = |reader: &mut R, index: u32| -> Result<Zeroizing<Vec<u8>>, VaultError> {
        let offset = OBJECT_HEADER_LEN as u64 + index as u64 * (CHUNK_PLAIN_LEN + TAG_LEN) as u64;
        reader.seek(SeekFrom::Start(offset))?;
        let mut sealed = vec![0u8; layout.chunk_len(index) + TAG_LEN];
        read_exact(reader, &mut sealed)?;
        cipher.open(
            &chunk_nonce(index, layout.is_last(index)),
            &chunk_aad(&header_bytes, index, layout.chunk_count),
            &sealed,
        )
    };

    let first = decrypt_chunk(reader, 0)?;
    let declared = u64::from_be_bytes(first[..LENGTH_PREFIX].try_into().expect("8 bytes"));
    if declared > layout.padded_plaintext_len - LENGTH_PREFIX as u64 {
        return Err(VaultError::InvalidObject(
            "declared length exceeds the padded stream",
        ));
    }
    let end = declared.min(start.saturating_add(max_len));
    if start >= end {
        return Ok(ObjectRange {
            plaintext_len: declared,
            written: 0,
        });
    }

    let stream_start = start + LENGTH_PREFIX as u64;
    let stream_end = end + LENGTH_PREFIX as u64;
    let first_index = (stream_start / CHUNK_PLAIN_LEN as u64) as u32;
    let last_index = ((stream_end - 1) / CHUNK_PLAIN_LEN as u64) as u32;
    for index in first_index..=last_index {
        let chunk = if index == 0 {
            first.clone()
        } else {
            decrypt_chunk(reader, index)?
        };
        let chunk_start = index as u64 * CHUNK_PLAIN_LEN as u64;
        let from = stream_start.max(chunk_start) - chunk_start;
        let to = stream_end.min(chunk_start + chunk.len() as u64) - chunk_start;
        writer.write_all(&chunk[from as usize..to as usize])?;
    }
    Ok(ObjectRange {
        plaintext_len: declared,
        written: end - start,
    })
}
