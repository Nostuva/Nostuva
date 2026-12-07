use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};

use super::descriptor::Cursor;
use super::error::VaultError;
use super::ids::{BlobId, SpaceId, ID_LEN};
use crate::identity::keys::verify_device_cert;

pub const GC_MAGIC: &[u8; 4] = b"NKZG";
pub const GC_FORMAT: u8 = 1;
pub const MAX_GC_BLOB_IDS: usize = 100_000;
const GC_SIGNATURE_DOMAIN: &[u8] = b"nostuva/vault/v1/gc-list\0";
const BODY_FIXED_LEN: usize = 4 + 1 + ID_LEN + 8 + 4;
const SIGNER_LEN: usize = 4 + 32 + 8 + 64 + 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GcList {
    pub space_id: SpaceId,
    pub issued_at: i64,
    pub obsolete_blobs: Vec<BlobId>,
}

pub struct GcSigner<'a> {
    pub device_key: &'a SigningKey,
    pub device_index: u32,
    pub cert_created_at: i64,
    pub device_cert: &'a [u8],
}

impl GcList {
    pub fn sign(&self, signer: &GcSigner) -> Result<Vec<u8>, VaultError> {
        let body = self.encode_body()?;
        let cert: [u8; 64] = signer
            .device_cert
            .try_into()
            .map_err(|_| VaultError::InvalidGcList("device certificate is not 64 bytes"))?;
        let signature = signer.device_key.sign(&signed_message(&body));
        let mut out = body;
        out.extend_from_slice(&signer.device_index.to_be_bytes());
        out.extend_from_slice(signer.device_key.verifying_key().as_bytes());
        out.extend_from_slice(&signer.cert_created_at.to_be_bytes());
        out.extend_from_slice(&cert);
        out.extend_from_slice(&signature.to_bytes());
        Ok(out)
    }

    pub fn verify(bytes: &[u8], account_key: &VerifyingKey) -> Result<Self, VaultError> {
        if bytes.len() < BODY_FIXED_LEN + SIGNER_LEN {
            return Err(VaultError::InvalidGcList("too short"));
        }
        let (body, signer_bytes) = bytes.split_at(bytes.len() - SIGNER_LEN);
        let list = Self::decode_body(body)?;

        let mut cursor = Cursor::new(signer_bytes);
        let device_index = u32::from_be_bytes(cursor.array());
        let device_pub = VerifyingKey::from_bytes(&cursor.array())
            .map_err(|_| VaultError::InvalidGcList("device key is not a valid point"))?;
        let cert_created_at = i64::from_be_bytes(cursor.array());
        let cert: [u8; 64] = cursor.array();
        let signature = Signature::from_bytes(&cursor.array());

        if !verify_device_cert(
            account_key,
            &cert,
            &device_pub,
            device_index,
            cert_created_at,
        ) {
            return Err(VaultError::InvalidGcList(
                "signer is not a device of this account",
            ));
        }
        device_pub
            .verify(&signed_message(body), &signature)
            .map_err(|_| VaultError::InvalidGcList("signature does not match"))?;
        Ok(list)
    }

    fn encode_body(&self) -> Result<Vec<u8>, VaultError> {
        if self.obsolete_blobs.len() > MAX_GC_BLOB_IDS {
            return Err(VaultError::InvalidGcList("too many blob ids"));
        }
        if !self.obsolete_blobs.windows(2).all(|pair| pair[0] < pair[1]) {
            return Err(VaultError::InvalidGcList(
                "blob ids must be sorted and distinct",
            ));
        }
        let mut out = Vec::with_capacity(BODY_FIXED_LEN + self.obsolete_blobs.len() * ID_LEN);
        out.extend_from_slice(GC_MAGIC);
        out.push(GC_FORMAT);
        out.extend_from_slice(self.space_id.as_bytes());
        out.extend_from_slice(&self.issued_at.to_be_bytes());
        out.extend_from_slice(&(self.obsolete_blobs.len() as u32).to_be_bytes());
        for id in &self.obsolete_blobs {
            out.extend_from_slice(id.as_bytes());
        }
        Ok(out)
    }

    fn decode_body(body: &[u8]) -> Result<Self, VaultError> {
        if &body[..4] != GC_MAGIC {
            return Err(VaultError::InvalidGcList("wrong magic"));
        }
        if body[4] != GC_FORMAT {
            return Err(VaultError::UnsupportedFormat {
                found: body[4] as u32,
                supported: GC_FORMAT as u32,
            });
        }
        let mut cursor = Cursor::new(&body[5..BODY_FIXED_LEN]);
        let space_id = SpaceId::from_bytes(cursor.array());
        let issued_at = i64::from_be_bytes(cursor.array());
        let count = u32::from_be_bytes(cursor.array()) as usize;
        let ids = &body[BODY_FIXED_LEN..];
        if count > MAX_GC_BLOB_IDS || ids.len() != count * ID_LEN {
            return Err(VaultError::InvalidGcList(
                "blob id count does not match the length",
            ));
        }
        let obsolete_blobs: Vec<BlobId> = ids
            .chunks_exact(ID_LEN)
            .map(|chunk| BlobId::from_bytes(chunk.try_into().expect("chunks_exact yields ID_LEN")))
            .collect();
        let list = Self {
            space_id,
            issued_at,
            obsolete_blobs,
        };
        list.encode_body()?;
        Ok(list)
    }
}

fn signed_message(body: &[u8]) -> Vec<u8> {
    [GC_SIGNATURE_DOMAIN, body].concat()
}
