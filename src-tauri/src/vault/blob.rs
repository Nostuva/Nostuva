use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::Aes256Gcm;
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use super::descriptor::{gcm_nonce, NONCE_LEN, TAG_LEN};
use super::error::VaultError;
use super::header::SealedHeaderV1;
use super::ids::{BlobId, SpaceId, ID_LEN};
use super::keys::{derive, UnlockedSpace};
use super::padding::{is_bucket, padded_len};
use crate::aggregate::{MemoryAggregateV1, Package, MAX_ENCODED_BYTES};

pub const BLOB_MAGIC: &[u8; 4] = b"NKZB";
pub const BLOB_FORMAT: u8 = 1;
pub const OUTER_HEADER_LEN: usize = 4 + 1 + ID_LEN + ID_LEN + 4 + NONCE_LEN;
pub const MAX_BLOB_LEN: usize = 18 * 1024 * 1024;
const BLOB_AAD_DOMAIN: &[u8] = b"nostuva/vault/v1/sealed-blob\0";
const BLOB_KEY_DOMAIN: &[u8] = b"nostuva/vault/v1/blob-key\0";
const PROFILE_AAD_DOMAIN: &[u8] = b"nostuva/vault/v1/sealed-profile\0";
const PROFILE_KEY_DOMAIN: &[u8] = b"nostuva/vault/v1/profile-key\0";
const CONFLICT_AAD_DOMAIN: &[u8] = b"nostuva/vault/v1/sealed-conflict\0";
const CONFLICT_KEY_DOMAIN: &[u8] = b"nostuva/vault/v1/conflict-key\0";
const LENGTH_PREFIX: usize = 4;

impl SealedMemory {
    pub fn supersedes(&self, older: &SealedMemory) -> bool {
        let (newer, older) = (&self.header, &older.header);
        newer.version_id != older.version_id
            && (newer.parents.contains(&older.version_id)
                || (newer.vector.covers(&older.vector) && !older.vector.covers(&newer.vector)))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OuterHeader {
    pub space_id: SpaceId,
    pub blob_id: BlobId,
    pub padded_len: u32,
    nonce: [u8; NONCE_LEN],
}

#[derive(Clone, Debug, PartialEq)]
pub struct SealedMemory {
    pub header: SealedHeaderV1,
    pub aggregate: Option<MemoryAggregateV1>,
}

#[derive(Clone, Debug)]
pub struct SealedBlob {
    pub blob_id: BlobId,
    pub bytes: Vec<u8>,
}

pub fn inspect_blob(bytes: &[u8]) -> Result<OuterHeader, VaultError> {
    if bytes.len() < OUTER_HEADER_LEN {
        return Err(VaultError::InvalidBlob("shorter than the outer header"));
    }
    if bytes.len() > MAX_BLOB_LEN {
        return Err(VaultError::TooLarge {
            bytes: bytes.len() as u64,
            limit: MAX_BLOB_LEN as u64,
        });
    }
    if &bytes[..4] != BLOB_MAGIC {
        return Err(VaultError::InvalidBlob("wrong magic"));
    }
    if bytes[4] != BLOB_FORMAT {
        return Err(VaultError::UnsupportedFormat {
            found: bytes[4] as u32,
            supported: BLOB_FORMAT as u32,
        });
    }
    let mut cursor = super::descriptor::Cursor::new(&bytes[5..OUTER_HEADER_LEN]);
    let space_id = SpaceId::from_bytes(cursor.array());
    let blob_id = BlobId::from_bytes(cursor.array());
    let declared = u32::from_be_bytes(cursor.array());
    let nonce = cursor.array();
    if declared as usize != bytes.len() || !is_bucket(bytes.len()) {
        return Err(VaultError::InvalidBlob(
            "length is not the declared padded bucket",
        ));
    }
    if bytes.len() < OUTER_HEADER_LEN + TAG_LEN + 2 * LENGTH_PREFIX {
        return Err(VaultError::InvalidBlob("too short to hold a payload"));
    }
    Ok(OuterHeader {
        space_id,
        blob_id,
        padded_len: declared,
        nonce,
    })
}

#[derive(Clone, Copy)]
pub(super) enum PayloadKind {
    Memory,
    Profile,
    Conflict,
}

impl PayloadKind {
    fn aad_domain(self) -> &'static [u8] {
        match self {
            PayloadKind::Memory => BLOB_AAD_DOMAIN,
            PayloadKind::Profile => PROFILE_AAD_DOMAIN,
            PayloadKind::Conflict => CONFLICT_AAD_DOMAIN,
        }
    }

    fn key_domain(self) -> &'static [u8] {
        match self {
            PayloadKind::Memory => BLOB_KEY_DOMAIN,
            PayloadKind::Profile => PROFILE_KEY_DOMAIN,
            PayloadKind::Conflict => CONFLICT_KEY_DOMAIN,
        }
    }
}

pub fn seal_memory(space: &UnlockedSpace, memory: &SealedMemory) -> Result<SealedBlob, VaultError> {
    let mut nonce = [0u8; NONCE_LEN];
    rand::fill(&mut nonce);
    seal_memory_with(space, memory, BlobId::random(), nonce)
}

pub(super) fn seal_memory_with(
    space: &UnlockedSpace,
    memory: &SealedMemory,
    blob_id: BlobId,
    nonce: [u8; NONCE_LEN],
) -> Result<SealedBlob, VaultError> {
    let plaintext = Zeroizing::new(encode_payload(memory)?);
    seal_payload(space, PayloadKind::Memory, &plaintext, blob_id, nonce)
}

pub(super) fn seal_payload(
    space: &UnlockedSpace,
    kind: PayloadKind,
    plaintext: &[u8],
    blob_id: BlobId,
    nonce: [u8; NONCE_LEN],
) -> Result<SealedBlob, VaultError> {
    let total = padded_len(OUTER_HEADER_LEN + plaintext.len() + TAG_LEN)
        .filter(|total| *total <= MAX_BLOB_LEN)
        .ok_or(VaultError::TooLarge {
            bytes: plaintext.len() as u64,
            limit: MAX_BLOB_LEN as u64,
        })?;
    let mut padded = Zeroizing::new(plaintext.to_vec());
    padded.resize(total - OUTER_HEADER_LEN - TAG_LEN, 0);

    let outer = outer_bytes(space.space_id(), blob_id, total, &nonce);
    let ciphertext = cipher(space, kind, space.space_id(), blob_id)
        .encrypt(
            &gcm_nonce(&nonce),
            Payload {
                msg: &padded,
                aad: &aad(kind, &outer),
            },
        )
        .map_err(|_| VaultError::AuthenticationFailed)?;
    let mut bytes = outer;
    bytes.extend_from_slice(&ciphertext);
    Ok(SealedBlob { blob_id, bytes })
}

pub fn open_memory(space: &UnlockedSpace, bytes: &[u8]) -> Result<SealedMemory, VaultError> {
    let plaintext = open_payload(space, PayloadKind::Memory, bytes)?;
    decode_payload(&plaintext)
}

pub(super) fn open_payload(
    space: &UnlockedSpace,
    kind: PayloadKind,
    bytes: &[u8],
) -> Result<Zeroizing<Vec<u8>>, VaultError> {
    let outer = inspect_blob(bytes)?;
    if outer.space_id != space.space_id() {
        return Err(VaultError::WrongSpace);
    }
    cipher(space, kind, outer.space_id, outer.blob_id)
        .decrypt(
            &gcm_nonce(&outer.nonce),
            Payload {
                msg: &bytes[OUTER_HEADER_LEN..],
                aad: &aad(kind, &bytes[..OUTER_HEADER_LEN]),
            },
        )
        .map(Zeroizing::new)
        .map_err(|_| VaultError::AuthenticationFailed)
}

fn encode_payload(memory: &SealedMemory) -> Result<Vec<u8>, VaultError> {
    let body = match (&memory.aggregate, memory.header.tombstone) {
        (None, true) => Vec::new(),
        (Some(aggregate), false) => {
            if aggregate.memory.id != memory.header.memory_id {
                return Err(VaultError::header(
                    "the aggregate belongs to another memory",
                ));
            }
            aggregate.encode()?
        }
        _ => {
            return Err(VaultError::header(
                "a tombstone has no aggregate and any other version has one",
            ))
        }
    };
    let declared = memory.header.content_hash.as_deref();
    let actual = (!body.is_empty()).then(|| hex::encode(Sha256::digest(&body)));
    if declared != actual.as_deref() {
        return Err(VaultError::header(
            "the content hash does not match the aggregate",
        ));
    }
    let header = memory.header.encode()?;
    let mut out = Vec::with_capacity(2 * LENGTH_PREFIX + header.len() + body.len());
    out.extend_from_slice(&(header.len() as u32).to_be_bytes());
    out.extend_from_slice(&header);
    out.extend_from_slice(&(body.len() as u32).to_be_bytes());
    out.extend_from_slice(&body);
    Ok(out)
}

fn decode_payload(plaintext: &[u8]) -> Result<SealedMemory, VaultError> {
    let (header_bytes, rest) = take_prefixed(plaintext)?;
    let (body, padding) = take_prefixed(rest)?;
    if padding.iter().any(|byte| *byte != 0) {
        return Err(VaultError::InvalidBlob("padding is not zero"));
    }
    if body.len() > MAX_ENCODED_BYTES {
        return Err(VaultError::TooLarge {
            bytes: body.len() as u64,
            limit: MAX_ENCODED_BYTES as u64,
        });
    }
    let header = SealedHeaderV1::decode(header_bytes)?;
    let aggregate = if header.tombstone {
        if !body.is_empty() {
            return Err(VaultError::header("a tombstone carries no body"));
        }
        None
    } else {
        if header.content_hash.as_deref() != Some(&hex::encode(Sha256::digest(body))) {
            return Err(VaultError::header(
                "the content hash does not match the body",
            ));
        }
        let aggregate = MemoryAggregateV1::decode(body)?;
        if aggregate.memory.id != header.memory_id {
            return Err(VaultError::header(
                "the aggregate belongs to another memory",
            ));
        }
        Some(aggregate)
    };
    Ok(SealedMemory { header, aggregate })
}

fn take_prefixed(bytes: &[u8]) -> Result<(&[u8], &[u8]), VaultError> {
    let prefix: [u8; LENGTH_PREFIX] = bytes
        .get(..LENGTH_PREFIX)
        .and_then(|slice| slice.try_into().ok())
        .ok_or(VaultError::InvalidBlob("truncated payload"))?;
    let length = u32::from_be_bytes(prefix) as usize;
    let rest = &bytes[LENGTH_PREFIX..];
    if length > rest.len() {
        return Err(VaultError::InvalidBlob(
            "declared length exceeds the payload",
        ));
    }
    Ok(rest.split_at(length))
}

fn outer_bytes(
    space_id: SpaceId,
    blob_id: BlobId,
    total: usize,
    nonce: &[u8; NONCE_LEN],
) -> Vec<u8> {
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(BLOB_MAGIC);
    out.push(BLOB_FORMAT);
    out.extend_from_slice(space_id.as_bytes());
    out.extend_from_slice(blob_id.as_bytes());
    out.extend_from_slice(&(total as u32).to_be_bytes());
    out.extend_from_slice(nonce);
    out
}

fn aad(kind: PayloadKind, outer: &[u8]) -> Vec<u8> {
    [kind.aad_domain(), outer].concat()
}

fn cipher(
    space: &UnlockedSpace,
    kind: PayloadKind,
    space_id: SpaceId,
    blob_id: BlobId,
) -> Aes256Gcm {
    let key = derive(
        space.key(),
        None,
        &[
            kind.key_domain(),
            space_id.as_bytes(),
            &space.epoch().to_be_bytes(),
            blob_id.as_bytes(),
        ],
    );
    Aes256Gcm::new_from_slice(&key[..]).expect("the blob key is 32 bytes")
}
