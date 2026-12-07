use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use hkdf::Hkdf;
use sha2::Sha256;
use zeroize::Zeroizing;

use super::error::VaultError;
use super::ids::{SpaceId, ID_LEN};
use super::kdf::{derive_password_key, KdfParams, KDF_ARGON2ID_V13, SALT_LEN};
use super::keys::{SpaceKey, UnlockedSpace, KEY_LEN};

pub const DESCRIPTOR_MAGIC: &[u8; 4] = b"NKZD";
pub const DESCRIPTOR_FORMAT: u8 = 1;
pub const NONCE_LEN: usize = 12;
pub const TAG_LEN: usize = 16;
pub const DESCRIPTOR_LEN: usize =
    4 + 1 + 1 + ID_LEN + 4 + 1 + 4 + 4 + 4 + SALT_LEN + NONCE_LEN + KEY_LEN + TAG_LEN;
const PREFIX_LEN: usize = DESCRIPTOR_LEN - NONCE_LEN - KEY_LEN - TAG_LEN;
const WRAP_AAD_DOMAIN: &[u8] = b"nostuva/vault/v1/key-wrap\0";
const WRAP_KEY_INFO: &[u8] = b"nostuva/vault/v1/key-wrap-key";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpaceKeyDescriptor {
    space_id: SpaceId,
    epoch: u32,
    kdf: KdfParams,
    salt: [u8; SALT_LEN],
    wrap_nonce: [u8; NONCE_LEN],
    wrapped_key: [u8; KEY_LEN + TAG_LEN],
}

impl SpaceKeyDescriptor {
    pub fn create(password: &str, kdf: KdfParams) -> Result<(Self, UnlockedSpace), VaultError> {
        Self::create_for(SpaceId::random(), password, kdf)
    }

    pub fn create_for(
        space_id: SpaceId,
        password: &str,
        kdf: KdfParams,
    ) -> Result<(Self, UnlockedSpace), VaultError> {
        let unlocked = UnlockedSpace::new(space_id, 1, SpaceKey::random());
        let descriptor = Self::wrap(&unlocked, password, kdf)?;
        Ok((descriptor, unlocked))
    }

    pub fn rewrap(
        &self,
        unlocked: &UnlockedSpace,
        new_password: &str,
        kdf: KdfParams,
    ) -> Result<Self, VaultError> {
        if unlocked.space_id() != self.space_id || unlocked.epoch() != self.epoch {
            return Err(VaultError::WrongSpace);
        }
        Self::wrap(unlocked, new_password, kdf)
    }

    pub fn unlock(&self, password: &str) -> Result<UnlockedSpace, VaultError> {
        let wrap_key = wrap_key(password, &self.salt, self.kdf)?;
        let opened = Aes256Gcm::new_from_slice(&wrap_key[..])
            .expect("the wrap key is 32 bytes")
            .decrypt(
                &gcm_nonce(&self.wrap_nonce),
                Payload {
                    msg: &self.wrapped_key,
                    aad: &self.wrap_aad(),
                },
            )
            .map(Zeroizing::new)
            .map_err(|_| VaultError::WrongPassword)?;
        let mut key = Zeroizing::new([0u8; KEY_LEN]);
        if opened.len() != KEY_LEN {
            return Err(VaultError::WrongPassword);
        }
        key.copy_from_slice(&opened);
        Ok(UnlockedSpace::new(
            self.space_id,
            self.epoch,
            SpaceKey::from_bytes(key),
        ))
    }

    pub fn space_id(&self) -> SpaceId {
        self.space_id
    }

    pub fn epoch(&self) -> u32 {
        self.epoch
    }

    pub fn kdf(&self) -> KdfParams {
        self.kdf
    }

    pub fn is_protected(&self) -> bool {
        true
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(DESCRIPTOR_LEN);
        out.extend_from_slice(&self.prefix());
        out.extend_from_slice(&self.wrap_nonce);
        out.extend_from_slice(&self.wrapped_key);
        out
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, VaultError> {
        if bytes.len() != DESCRIPTOR_LEN {
            return Err(VaultError::InvalidDescriptor("wrong length"));
        }
        if &bytes[..4] != DESCRIPTOR_MAGIC {
            return Err(VaultError::InvalidDescriptor("wrong magic"));
        }
        if bytes[4] != DESCRIPTOR_FORMAT {
            return Err(VaultError::UnsupportedFormat {
                found: bytes[4] as u32,
                supported: DESCRIPTOR_FORMAT as u32,
            });
        }
        if bytes[5] != 1 {
            return Err(VaultError::InvalidDescriptor("not marked protected"));
        }
        let mut cursor = Cursor::new(&bytes[6..]);
        let space_id = SpaceId::from_bytes(cursor.array());
        let epoch = u32::from_be_bytes(cursor.array());
        if epoch == 0 {
            return Err(VaultError::InvalidDescriptor("epoch starts at 1"));
        }
        let [kdf_id] = cursor.array();
        if kdf_id != KDF_ARGON2ID_V13 {
            return Err(VaultError::InvalidDescriptor("unknown kdf"));
        }
        let kdf = KdfParams::new(
            u32::from_be_bytes(cursor.array()),
            u32::from_be_bytes(cursor.array()),
            u32::from_be_bytes(cursor.array()),
        )?;
        Ok(Self {
            space_id,
            epoch,
            kdf,
            salt: cursor.array(),
            wrap_nonce: cursor.array(),
            wrapped_key: cursor.array(),
        })
    }

    fn wrap(unlocked: &UnlockedSpace, password: &str, kdf: KdfParams) -> Result<Self, VaultError> {
        let mut salt = [0u8; SALT_LEN];
        let mut wrap_nonce = [0u8; NONCE_LEN];
        rand::fill(&mut salt);
        rand::fill(&mut wrap_nonce);
        Self::wrap_with(unlocked, password, kdf, salt, wrap_nonce)
    }

    pub(super) fn wrap_with(
        unlocked: &UnlockedSpace,
        password: &str,
        kdf: KdfParams,
        salt: [u8; SALT_LEN],
        wrap_nonce: [u8; NONCE_LEN],
    ) -> Result<Self, VaultError> {
        let mut descriptor = Self {
            space_id: unlocked.space_id(),
            epoch: unlocked.epoch(),
            kdf,
            salt,
            wrap_nonce,
            wrapped_key: [0u8; KEY_LEN + TAG_LEN],
        };
        let wrap_key = wrap_key(password, &descriptor.salt, kdf)?;
        let sealed = Aes256Gcm::new_from_slice(&wrap_key[..])
            .expect("the wrap key is 32 bytes")
            .encrypt(
                &gcm_nonce(&descriptor.wrap_nonce),
                Payload {
                    msg: unlocked.key().expose(),
                    aad: &descriptor.wrap_aad(),
                },
            )
            .map_err(|_| VaultError::AuthenticationFailed)?;
        descriptor.wrapped_key.copy_from_slice(&sealed);
        Ok(descriptor)
    }

    fn prefix(&self) -> [u8; PREFIX_LEN] {
        let mut out = Vec::with_capacity(PREFIX_LEN);
        out.extend_from_slice(DESCRIPTOR_MAGIC);
        out.push(DESCRIPTOR_FORMAT);
        out.push(1);
        out.extend_from_slice(self.space_id.as_bytes());
        out.extend_from_slice(&self.epoch.to_be_bytes());
        out.push(KDF_ARGON2ID_V13);
        out.extend_from_slice(&self.kdf.memory_kib().to_be_bytes());
        out.extend_from_slice(&self.kdf.iterations().to_be_bytes());
        out.extend_from_slice(&self.kdf.parallelism().to_be_bytes());
        out.extend_from_slice(&self.salt);
        out.try_into().expect("the prefix has a fixed length")
    }

    fn wrap_aad(&self) -> Vec<u8> {
        [WRAP_AAD_DOMAIN, &self.prefix()].concat()
    }
}

fn wrap_key(
    password: &str,
    salt: &[u8; SALT_LEN],
    kdf: KdfParams,
) -> Result<Zeroizing<[u8; KEY_LEN]>, VaultError> {
    let password_key = derive_password_key(password, salt, kdf)?;
    let mut out = Zeroizing::new([0u8; KEY_LEN]);
    Hkdf::<Sha256>::new(None, &password_key[..])
        .expand(WRAP_KEY_INFO, &mut out[..])
        .expect("32 bytes is a valid HKDF-SHA256 output length");
    Ok(out)
}

pub(super) struct Cursor<'a> {
    rest: &'a [u8],
}

impl<'a> Cursor<'a> {
    pub(super) fn new(bytes: &'a [u8]) -> Self {
        Self { rest: bytes }
    }

    pub(super) fn array<const N: usize>(&mut self) -> [u8; N] {
        let (head, tail) = self.rest.split_at(N);
        self.rest = tail;
        head.try_into().expect("split_at returned N bytes")
    }

    pub(super) fn remaining(&self) -> &'a [u8] {
        self.rest
    }
}

pub(super) fn gcm_nonce(bytes: &[u8; NONCE_LEN]) -> Nonce<aes_gcm::aead::consts::U12> {
    Nonce::from(*bytes)
}
