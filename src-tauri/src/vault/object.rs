use std::io::{Read, Write};

use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use super::chunk_cipher::ChunkCipher;
use super::descriptor::{Cursor, NONCE_LEN, TAG_LEN};
use super::error::VaultError;
use super::header::ObjectRole;
use super::ids::{ObjectId, SpaceId, ID_LEN};
use super::keys::{derive, UnlockedSpace};
use super::padding::padded_len;

pub const OBJECT_MAGIC: &[u8; 4] = b"NKZO";
pub const OBJECT_FORMAT: u8 = 1;
pub const OBJECT_SALT_LEN: usize = 16;
pub const CHUNK_PLAIN_LEN: usize = 64 * 1024;
pub const MAX_OBJECT_PLAINTEXT: u64 = 1024 * 1024 * 1024;
pub const OBJECT_HEADER_LEN: usize = 4 + 1 + ID_LEN + ID_LEN + OBJECT_SALT_LEN + 8 + 4;
pub(super) const LENGTH_PREFIX: usize = 8;
const OBJECT_KEY_DOMAIN: &[u8] = b"nostuva/vault/v1/object-key\0";
const CHUNK_AAD_DOMAIN: &[u8] = b"nostuva/vault/v1/object-chunk\0";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ObjectHeader {
    pub space_id: SpaceId,
    pub object_id: ObjectId,
    salt: [u8; OBJECT_SALT_LEN],
    pub padded_plaintext_len: u64,
    pub chunk_count: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ObjectDigest {
    pub plaintext_len: u64,
    pub ciphertext_len: u64,
    pub ciphertext_sha256: [u8; 32],
}

impl ObjectDigest {
    pub fn ciphertext_sha256_hex(&self) -> String {
        hex::encode(self.ciphertext_sha256)
    }
}

pub fn ciphertext_len_for(plaintext_len: u64) -> Result<u64, VaultError> {
    let layout = Layout::for_plaintext(plaintext_len)?;
    Ok(layout.ciphertext_len())
}

pub fn inspect_object_header(bytes: &[u8]) -> Result<ObjectHeader, VaultError> {
    if bytes.len() < OBJECT_HEADER_LEN {
        return Err(VaultError::InvalidObject("shorter than the object header"));
    }
    if &bytes[..4] != OBJECT_MAGIC {
        return Err(VaultError::InvalidObject("wrong magic"));
    }
    if bytes[4] != OBJECT_FORMAT {
        return Err(VaultError::UnsupportedFormat {
            found: bytes[4] as u32,
            supported: OBJECT_FORMAT as u32,
        });
    }
    let mut cursor = Cursor::new(&bytes[5..OBJECT_HEADER_LEN]);
    let header = ObjectHeader {
        space_id: SpaceId::from_bytes(cursor.array()),
        object_id: ObjectId::from_bytes(cursor.array()),
        salt: cursor.array(),
        padded_plaintext_len: u64::from_be_bytes(cursor.array()),
        chunk_count: u32::from_be_bytes(cursor.array()),
    };
    Layout::for_header(&header)?;
    Ok(header)
}

pub fn seal_object<R: Read, W: Write>(
    space: &UnlockedSpace,
    object_id: ObjectId,
    role: ObjectRole,
    plaintext_len: u64,
    reader: &mut R,
    writer: &mut W,
) -> Result<ObjectDigest, VaultError> {
    let mut salt = [0u8; OBJECT_SALT_LEN];
    rand::fill(&mut salt);
    seal_object_with(space, object_id, role, plaintext_len, salt, reader, writer)
}

pub(super) fn seal_object_with<R: Read, W: Write>(
    space: &UnlockedSpace,
    object_id: ObjectId,
    role: ObjectRole,
    plaintext_len: u64,
    salt: [u8; OBJECT_SALT_LEN],
    reader: &mut R,
    writer: &mut W,
) -> Result<ObjectDigest, VaultError> {
    let layout = Layout::for_plaintext(plaintext_len)?;
    let header = ObjectHeader {
        space_id: space.space_id(),
        object_id,
        salt,
        padded_plaintext_len: layout.padded_plaintext_len,
        chunk_count: layout.chunk_count,
    };
    let header_bytes = header.to_bytes();
    let cipher = object_cipher(space, &header, role);
    let mut digest = Sha256::new();
    digest.update(header_bytes);
    writer.write_all(&header_bytes)?;

    let mut stream = PlaintextStream::new(plaintext_len, reader);
    for index in 0..layout.chunk_count {
        let mut chunk = Zeroizing::new(vec![0u8; layout.chunk_len(index)]);
        stream.fill(&mut chunk)?;
        let sealed = cipher.seal(
            &chunk_nonce(index, layout.is_last(index)),
            &chunk_aad(&header_bytes, index, layout.chunk_count),
            &chunk,
        )?;
        digest.update(&sealed);
        writer.write_all(&sealed)?;
    }
    stream.finish()?;
    writer.flush()?;
    Ok(ObjectDigest {
        plaintext_len,
        ciphertext_len: layout.ciphertext_len(),
        ciphertext_sha256: digest.finalize().into(),
    })
}

pub fn open_object<R: Read, W: Write>(
    space: &UnlockedSpace,
    object_id: ObjectId,
    role: ObjectRole,
    reader: &mut R,
    writer: &mut W,
) -> Result<ObjectDigest, VaultError> {
    let mut header_bytes = [0u8; OBJECT_HEADER_LEN];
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
    let cipher = object_cipher(space, &header, role);
    let mut digest = Sha256::new();
    digest.update(header_bytes);

    let mut sink = PlaintextSink::new(writer);
    for index in 0..layout.chunk_count {
        let mut sealed = vec![0u8; layout.chunk_len(index) + TAG_LEN];
        read_exact(reader, &mut sealed)?;
        digest.update(&sealed);
        let chunk = cipher.open(
            &chunk_nonce(index, layout.is_last(index)),
            &chunk_aad(&header_bytes, index, layout.chunk_count),
            &sealed,
        )?;
        sink.accept(&chunk, layout.padded_plaintext_len)?;
    }
    if reader.read(&mut [0u8; 1])? != 0 {
        return Err(VaultError::InvalidObject(
            "trailing bytes after the last chunk",
        ));
    }
    let plaintext_len = sink.finish()?;
    Ok(ObjectDigest {
        plaintext_len,
        ciphertext_len: layout.ciphertext_len(),
        ciphertext_sha256: digest.finalize().into(),
    })
}

pub fn seal_object_bytes(
    space: &UnlockedSpace,
    object_id: ObjectId,
    role: ObjectRole,
    plaintext: &[u8],
) -> Result<(Vec<u8>, ObjectDigest), VaultError> {
    let mut out = Vec::new();
    let digest = seal_object(
        space,
        object_id,
        role,
        plaintext.len() as u64,
        &mut &plaintext[..],
        &mut out,
    )?;
    Ok((out, digest))
}

pub fn open_object_bytes(
    space: &UnlockedSpace,
    object_id: ObjectId,
    role: ObjectRole,
    sealed: &[u8],
) -> Result<Zeroizing<Vec<u8>>, VaultError> {
    let mut out = Zeroizing::new(Vec::new());
    open_object(space, object_id, role, &mut &sealed[..], &mut *out)?;
    Ok(out)
}

impl ObjectHeader {
    fn to_bytes(self) -> [u8; OBJECT_HEADER_LEN] {
        let mut out = Vec::with_capacity(OBJECT_HEADER_LEN);
        out.extend_from_slice(OBJECT_MAGIC);
        out.push(OBJECT_FORMAT);
        out.extend_from_slice(self.space_id.as_bytes());
        out.extend_from_slice(self.object_id.as_bytes());
        out.extend_from_slice(&self.salt);
        out.extend_from_slice(&self.padded_plaintext_len.to_be_bytes());
        out.extend_from_slice(&self.chunk_count.to_be_bytes());
        out.try_into().expect("the header has a fixed length")
    }
}

pub(super) struct Layout {
    pub(super) padded_plaintext_len: u64,
    pub(super) chunk_count: u32,
}

impl Layout {
    fn for_plaintext(plaintext_len: u64) -> Result<Self, VaultError> {
        if plaintext_len > MAX_OBJECT_PLAINTEXT {
            return Err(VaultError::TooLarge {
                bytes: plaintext_len,
                limit: MAX_OBJECT_PLAINTEXT,
            });
        }
        let stream_len = plaintext_len as usize + LENGTH_PREFIX;
        let padded = padded_len(stream_len).expect("a bounded length has a bucket");
        Ok(Self::of_padded(padded as u64))
    }

    pub(super) fn for_header(header: &ObjectHeader) -> Result<Self, VaultError> {
        let padded = header.padded_plaintext_len;
        let within_limit = padded <= max_padded_plaintext();
        if !within_limit || padded_len(padded as usize) != Some(padded as usize) {
            return Err(VaultError::InvalidObject(
                "padded length is not a bucket within limits",
            ));
        }
        let layout = Self::of_padded(padded);
        if layout.chunk_count != header.chunk_count {
            return Err(VaultError::InvalidObject(
                "chunk count does not match the padded length",
            ));
        }
        Ok(layout)
    }

    fn of_padded(padded_plaintext_len: u64) -> Self {
        Self {
            padded_plaintext_len,
            chunk_count: padded_plaintext_len.div_ceil(CHUNK_PLAIN_LEN as u64) as u32,
        }
    }

    pub(super) fn chunk_len(&self, index: u32) -> usize {
        let start = index as u64 * CHUNK_PLAIN_LEN as u64;
        (self.padded_plaintext_len - start).min(CHUNK_PLAIN_LEN as u64) as usize
    }

    pub(super) fn is_last(&self, index: u32) -> bool {
        index + 1 == self.chunk_count
    }

    pub(super) fn ciphertext_len(&self) -> u64 {
        OBJECT_HEADER_LEN as u64
            + self.padded_plaintext_len
            + TAG_LEN as u64 * self.chunk_count as u64
    }
}

struct PlaintextStream<'a, R: Read> {
    prefix: [u8; LENGTH_PREFIX],
    prefix_used: usize,
    remaining: u64,
    reader: &'a mut R,
}

impl<'a, R: Read> PlaintextStream<'a, R> {
    fn new(plaintext_len: u64, reader: &'a mut R) -> Self {
        Self {
            prefix: plaintext_len.to_be_bytes(),
            prefix_used: 0,
            remaining: plaintext_len,
            reader,
        }
    }

    fn fill(&mut self, chunk: &mut [u8]) -> Result<(), VaultError> {
        let mut written = 0;
        if self.prefix_used < LENGTH_PREFIX {
            let take = (LENGTH_PREFIX - self.prefix_used).min(chunk.len());
            chunk[..take].copy_from_slice(&self.prefix[self.prefix_used..self.prefix_used + take]);
            self.prefix_used += take;
            written = take;
        }
        let take = (self.remaining).min((chunk.len() - written) as u64) as usize;
        read_exact(self.reader, &mut chunk[written..written + take])?;
        self.remaining -= take as u64;
        Ok(())
    }

    fn finish(&mut self) -> Result<(), VaultError> {
        if self.reader.read(&mut [0u8; 1])? != 0 {
            return Err(VaultError::InvalidObject(
                "the source is longer than the declared length",
            ));
        }
        Ok(())
    }
}

struct PlaintextSink<'a, W: Write> {
    writer: &'a mut W,
    prefix: Vec<u8>,
    plaintext_len: Option<u64>,
    written: u64,
}

impl<'a, W: Write> PlaintextSink<'a, W> {
    fn new(writer: &'a mut W) -> Self {
        Self {
            writer,
            prefix: Vec::with_capacity(LENGTH_PREFIX),
            plaintext_len: None,
            written: 0,
        }
    }

    fn accept(&mut self, chunk: &[u8], padded_plaintext_len: u64) -> Result<(), VaultError> {
        let mut rest = chunk;
        if self.plaintext_len.is_none() {
            let take = (LENGTH_PREFIX - self.prefix.len()).min(rest.len());
            self.prefix.extend_from_slice(&rest[..take]);
            rest = &rest[take..];
            if self.prefix.len() == LENGTH_PREFIX {
                let declared = u64::from_be_bytes(self.prefix[..].try_into().expect("8 bytes"));
                if declared > padded_plaintext_len - LENGTH_PREFIX as u64 {
                    return Err(VaultError::InvalidObject(
                        "declared length exceeds the padded stream",
                    ));
                }
                self.plaintext_len = Some(declared);
            }
        }
        if let Some(declared) = self.plaintext_len {
            let data = ((declared - self.written) as usize).min(rest.len());
            self.writer.write_all(&rest[..data])?;
            self.written += data as u64;
            if rest[data..].iter().any(|byte| *byte != 0) {
                return Err(VaultError::InvalidObject("padding is not zero"));
            }
        }
        Ok(())
    }

    fn finish(self) -> Result<u64, VaultError> {
        match self.plaintext_len {
            Some(declared) if declared == self.written => {
                self.writer.flush()?;
                Ok(declared)
            }
            _ => Err(VaultError::InvalidObject(
                "the stream ended before its declared length",
            )),
        }
    }
}

pub(super) fn read_exact<R: Read>(reader: &mut R, buf: &mut [u8]) -> Result<(), VaultError> {
    reader.read_exact(buf).map_err(|error| {
        if error.kind() == std::io::ErrorKind::UnexpectedEof {
            VaultError::InvalidObject("truncated")
        } else {
            VaultError::Io(error)
        }
    })
}

pub(super) fn object_cipher(
    space: &UnlockedSpace,
    header: &ObjectHeader,
    role: ObjectRole,
) -> ChunkCipher {
    let key = derive(
        space.key(),
        Some(&header.salt),
        &[
            OBJECT_KEY_DOMAIN,
            header.space_id.as_bytes(),
            header.object_id.as_bytes(),
            &[role.tag()],
            &space.epoch().to_be_bytes(),
        ],
    );
    ChunkCipher::new(&key[..])
}

pub(super) fn chunk_nonce(index: u32, is_last: bool) -> [u8; NONCE_LEN] {
    let mut nonce = [0u8; NONCE_LEN];
    nonce[..4].copy_from_slice(&index.to_be_bytes());
    nonce[4] = is_last as u8;
    nonce
}

fn max_padded_plaintext() -> u64 {
    padded_len((MAX_OBJECT_PLAINTEXT + LENGTH_PREFIX as u64) as usize)
        .expect("the limit has a bucket") as u64
}

pub(super) fn chunk_aad(header: &[u8; OBJECT_HEADER_LEN], index: u32, total: u32) -> Vec<u8> {
    let mut aad = Vec::with_capacity(CHUNK_AAD_DOMAIN.len() + OBJECT_HEADER_LEN + 9);
    aad.extend_from_slice(CHUNK_AAD_DOMAIN);
    aad.extend_from_slice(header);
    aad.extend_from_slice(&index.to_be_bytes());
    aad.extend_from_slice(&total.to_be_bytes());
    aad.push((index + 1 == total) as u8);
    aad
}
