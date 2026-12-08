use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use ed25519_dalek::SigningKey;
use serde::Serialize;
use sqlx::{Row, SqlitePool};

use crate::secrets::{SecretError, SecretStore};

const WRAPPING_KEY_NAME: &str = "sync_wrapping_key";
const NONCE_LEN: usize = 12;

fn encrypt_secret(wrapping_key: &[u8; 32], plaintext: &[u8]) -> Result<Vec<u8>, String> {
    let cipher =
        Aes256Gcm::new_from_slice(wrapping_key).map_err(|e| format!("Cipher init: {e}"))?;
    let mut nonce_bytes = [0u8; NONCE_LEN];
    rand::fill(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);
    let ciphertext = cipher
        .encrypt(nonce, plaintext)
        .map_err(|e| format!("Encryption failed: {e}"))?;
    let mut result = nonce_bytes.to_vec();
    result.extend_from_slice(&ciphertext);
    Ok(result)
}

fn decrypt_secret(wrapping_key: &[u8; 32], encrypted: &[u8]) -> Result<Vec<u8>, String> {
    if encrypted.len() < NONCE_LEN + 16 {
        return Err("Encrypted data too short".to_string());
    }
    let (nonce_bytes, ciphertext) = encrypted.split_at(NONCE_LEN);
    let cipher =
        Aes256Gcm::new_from_slice(wrapping_key).map_err(|e| format!("Cipher init: {e}"))?;
    let nonce = Nonce::from_slice(nonce_bytes);
    cipher
        .decrypt(nonce, ciphertext)
        .map_err(|e| format!("Decryption failed: {e}"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncSecretsStatus {
    Ok,
    NeedsSeed,
    NoIdentity,
    StoreUnavailable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SealedSecrets {
    device_priv_enc: Vec<u8>,
    sync_enc_key_enc: Vec<u8>,
    master_priv_enc: Option<Vec<u8>>,
}

#[derive(Debug, Clone, Default)]
pub struct StoredSecrets {
    pub device_priv_enc: Option<Vec<u8>>,
    pub sync_enc_key_enc: Option<Vec<u8>>,
}

fn load_wrapping_key(store: &dyn SecretStore) -> Result<Option<[u8; 32]>, SecretError> {
    let Some(key_hex) = store.get(WRAPPING_KEY_NAME)? else {
        return Ok(None);
    };
    let unreadable = |message: &str| SecretError::Unreadable(message.to_string());
    let key_bytes =
        hex::decode(key_hex.trim()).map_err(|_| unreadable("Invalid wrapping key hex"))?;
    let key: [u8; 32] = key_bytes
        .try_into()
        .map_err(|_| unreadable("Invalid wrapping key length"))?;
    Ok(Some(key))
}

fn require_wrapping_key(store: &dyn SecretStore) -> Result<[u8; 32], String> {
    load_wrapping_key(store)?
        .ok_or_else(|| "Sync wrapping key missing from the secret store".to_string())
}

fn open_key_bytes(
    wrapping_key: &[u8; 32],
    encrypted: &[u8],
    what: &str,
) -> Result<[u8; 32], String> {
    decrypt_secret(wrapping_key, encrypted)?
        .try_into()
        .map_err(|_| format!("Invalid {what} length"))
}

pub fn assess_secrets(
    store: &dyn SecretStore,
    identity: Option<&StoredSecrets>,
) -> SyncSecretsStatus {
    let wrapping_key = match load_wrapping_key(store) {
        Err(SecretError::Unavailable(_)) => return SyncSecretsStatus::StoreUnavailable,
        Err(SecretError::Unreadable(_)) | Ok(None) => None,
        Ok(Some(key)) => Some(key),
    };
    let Some(identity) = identity else {
        return SyncSecretsStatus::NoIdentity;
    };
    let usable = match (
        wrapping_key,
        &identity.device_priv_enc,
        &identity.sync_enc_key_enc,
    ) {
        (Some(key), Some(device_priv), Some(sync_enc_key)) => {
            open_key_bytes(&key, device_priv, "device private key").is_ok()
                && open_key_bytes(&key, sync_enc_key, "sync encryption key").is_ok()
        }
        _ => false,
    };
    if usable {
        SyncSecretsStatus::Ok
    } else {
        SyncSecretsStatus::NeedsSeed
    }
}

pub async fn load_stored_secrets(pool: &SqlitePool) -> Result<Option<StoredSecrets>, String> {
    let row =
        sqlx::query("SELECT device_priv_enc, sync_enc_key_enc FROM device_identity WHERE id = 1")
            .fetch_optional(pool)
            .await
            .map_err(|e| format!("Failed to query device secrets: {e}"))?;
    Ok(row.map(|row| StoredSecrets {
        device_priv_enc: row.get("device_priv_enc"),
        sync_enc_key_enc: row.get("sync_enc_key_enc"),
    }))
}

pub async fn sync_secrets_status(
    pool: &SqlitePool,
    store: &dyn SecretStore,
) -> Result<SyncSecretsStatus, String> {
    let stored = load_stored_secrets(pool).await?;
    Ok(assess_secrets(store, stored.as_ref()))
}

/// Seals the device's keys under a fresh wrapping key. `master_priv` is the account signing
/// key; None leaves the device without it (it then asks for the phrase before adding a device).
pub fn seal_device_secrets(
    store: &dyn SecretStore,
    device_priv: &[u8; 32],
    sync_enc_key: &[u8; 32],
    master_priv: Option<&[u8; 32]>,
) -> Result<SealedSecrets, String> {
    let mut wrapping_key = [0u8; 32];
    rand::fill(&mut wrapping_key);

    let sealed = SealedSecrets {
        device_priv_enc: encrypt_secret(&wrapping_key, device_priv)?,
        sync_enc_key_enc: encrypt_secret(&wrapping_key, sync_enc_key)?,
        master_priv_enc: master_priv
            .map(|key| encrypt_secret(&wrapping_key, key))
            .transpose()?,
    };
    store.set(WRAPPING_KEY_NAME, &hex::encode(wrapping_key))?;
    Ok(sealed)
}

pub async fn persist_sealed_secrets(
    pool: &SqlitePool,
    sealed: &SealedSecrets,
) -> Result<(), String> {
    sqlx::query(
        "UPDATE device_identity SET device_priv_enc = $1, sync_enc_key_enc = $2, \
         master_priv_enc = $3, key_wrapping_method = 'keyring_v1' WHERE id = 1",
    )
    .bind(&sealed.device_priv_enc)
    .bind(&sealed.sync_enc_key_enc)
    .bind(&sealed.master_priv_enc)
    .execute(pool)
    .await
    .map_err(|e| format!("Failed to store encrypted keys: {e}"))?;

    log::info!("Device secrets stored successfully");
    Ok(())
}

pub async fn store_device_secrets(
    pool: &SqlitePool,
    store: &dyn SecretStore,
    device_priv: &[u8; 32],
    sync_enc_key: &[u8; 32],
    master_priv: Option<&[u8; 32]>,
) -> Result<(), String> {
    let sealed = seal_device_secrets(store, device_priv, sync_enc_key, master_priv)?;
    persist_sealed_secrets(pool, &sealed).await
}

pub async fn load_device_signing_key(
    pool: &SqlitePool,
    store: &dyn SecretStore,
) -> Result<SigningKey, String> {
    let stored = load_stored_secrets(pool)
        .await?
        .ok_or("No device identity found")?;
    let encrypted = stored.device_priv_enc.ok_or("Device private key not stored (identity created before sync transport was available — re-initialize identity)")?;

    let wrapping_key = require_wrapping_key(store)?;
    let key_bytes = open_key_bytes(&wrapping_key, &encrypted, "device private key")?;
    Ok(SigningKey::from_bytes(&key_bytes))
}

/// The account signing key, or None on a device set up before it was kept.
pub async fn load_master_signing_key(
    pool: &SqlitePool,
    store: &dyn SecretStore,
) -> Result<Option<SigningKey>, String> {
    let sealed: Option<Option<Vec<u8>>> =
        sqlx::query_scalar("SELECT master_priv_enc FROM device_identity WHERE id = 1")
            .fetch_optional(pool)
            .await
            .map_err(|e| format!("Failed to read the account key: {e}"))?;
    let Some(sealed) = sealed.ok_or("No device identity found")? else {
        return Ok(None);
    };
    let wrapping_key = require_wrapping_key(store)?;
    let bytes = open_key_bytes(&wrapping_key, &sealed, "account key")?;
    Ok(Some(SigningKey::from_bytes(&bytes)))
}

/// Seals the account signing key under the device's current wrapping key.
pub async fn store_master_signing_key(
    pool: &SqlitePool,
    store: &dyn SecretStore,
    master_priv: &[u8; 32],
) -> Result<(), String> {
    let wrapping_key = require_wrapping_key(store)?;
    sqlx::query("UPDATE device_identity SET master_priv_enc = $1 WHERE id = 1")
        .bind(encrypt_secret(&wrapping_key, master_priv)?)
        .execute(pool)
        .await
        .map_err(|e| format!("Failed to store the account key: {e}"))?;
    Ok(())
}

pub async fn load_sync_enc_key(
    pool: &SqlitePool,
    store: &dyn SecretStore,
) -> Result<[u8; 32], String> {
    let stored = load_stored_secrets(pool)
        .await?
        .ok_or("No device identity found")?;
    let encrypted = stored
        .sync_enc_key_enc
        .ok_or("Sync encryption key not stored")?;
    open_key_bytes(&require_wrapping_key(store)?, &encrypted, "sync encryption key")
}
