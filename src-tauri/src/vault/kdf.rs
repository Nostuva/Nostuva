use argon2::{Algorithm, Argon2, Params, Version};
use zeroize::Zeroizing;

use super::error::VaultError;
use super::keys::KEY_LEN;

pub const KDF_ARGON2ID_V13: u8 = 1;
pub const SALT_LEN: usize = 32;
pub const MAX_PASSWORD_BYTES: usize = 1024;

pub const MEMORY_KIB_RANGE: (u32, u32) = (19_456, 262_144);
pub const ITERATIONS_RANGE: (u32, u32) = (1, 10);
pub const PARALLELISM_RANGE: (u32, u32) = (1, 8);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KdfParams {
    memory_kib: u32,
    iterations: u32,
    parallelism: u32,
}

impl KdfParams {
    pub const DEFAULT: KdfParams = KdfParams {
        memory_kib: 65_536,
        iterations: 3,
        parallelism: 4,
    };

    pub fn new(memory_kib: u32, iterations: u32, parallelism: u32) -> Result<Self, VaultError> {
        within(memory_kib, MEMORY_KIB_RANGE, "memory")?;
        within(iterations, ITERATIONS_RANGE, "iterations")?;
        within(parallelism, PARALLELISM_RANGE, "parallelism")?;
        Ok(Self {
            memory_kib,
            iterations,
            parallelism,
        })
    }

    pub fn memory_kib(&self) -> u32 {
        self.memory_kib
    }

    pub fn iterations(&self) -> u32 {
        self.iterations
    }

    pub fn parallelism(&self) -> u32 {
        self.parallelism
    }
}

fn within(value: u32, (low, high): (u32, u32), what: &'static str) -> Result<(), VaultError> {
    if (low..=high).contains(&value) {
        Ok(())
    } else {
        Err(VaultError::KdfOutOfBounds(what))
    }
}

pub(super) fn derive_password_key(
    password: &str,
    salt: &[u8; SALT_LEN],
    params: KdfParams,
) -> Result<Zeroizing<[u8; KEY_LEN]>, VaultError> {
    if password.is_empty() || password.len() > MAX_PASSWORD_BYTES {
        return Err(VaultError::PasswordLength);
    }
    let argon_params = Params::new(
        params.memory_kib,
        params.iterations,
        params.parallelism,
        Some(KEY_LEN),
    )
    .map_err(|_| VaultError::KdfOutOfBounds("argon2 rejected the parameters"))?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, argon_params);
    let mut out = Zeroizing::new([0u8; KEY_LEN]);
    argon2
        .hash_password_into(password.as_bytes(), salt, &mut out[..])
        .map_err(|_| VaultError::KdfOutOfBounds("argon2 failed"))?;
    Ok(out)
}
