pub mod keys;
pub mod recovery;
pub mod seed;

use crate::db;
use crate::secrets::{self, SecretStore};
use crate::structs::sync::DeviceIdentityResponse;
use crate::sync::keystore;
use sqlx::{Row, SqlitePool};
use tauri::AppHandle;

pub async fn initialize_identity(
    app: &AppHandle,
    seed_phrase: &str,
    device_name: &str,
) -> Result<DeviceIdentityResponse, String> {
    let pool = db::get_pool(app)?;
    let store = secrets::app_store(app)?;
    create_identity(&pool, store.as_ref(), seed_phrase, device_name).await
}

const MAX_DEVICE_INDEX: u32 = 1 << 31;

async fn fresh_device_index(pool: &SqlitePool) -> Result<u32, String> {
    let known: Vec<i64> = sqlx::query_scalar("SELECT device_index FROM account_devices")
        .fetch_all(pool)
        .await
        .map_err(|e| format!("Failed to read the known devices: {e}"))?;
    loop {
        let candidate = rand::random_range(1..MAX_DEVICE_INDEX);
        if !known.contains(&i64::from(candidate)) {
            return Ok(candidate);
        }
    }
}

pub async fn create_identity(
    pool: &SqlitePool,
    store: &dyn SecretStore,
    seed_phrase: &str,
    device_name: &str,
) -> Result<DeviceIdentityResponse, String> {
    seed::validate_seed_phrase(seed_phrase)?;
    let raw_seed = seed::mnemonic_to_seed(seed_phrase)?;

    let (master_signing, master_pub) = keys::derive_master_keypair(&raw_seed);
    let (_, x25519_pub) = keys::derive_x25519_keypair(&raw_seed);

    let device_index = fresh_device_index(pool).await?;

    let (device_signing, device_pub) = keys::derive_device_keypair(&raw_seed, device_index);

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| format!("Time error: {e}"))?
        .as_millis() as i64;

    let device_cert = keys::sign_device_cert(&master_signing, &device_pub, device_index, now);

    let sync_enc_key = keys::derive_sync_enc_key(&raw_seed);
    let sealed = keystore::seal_device_secrets(store, &device_signing.to_bytes(), &sync_enc_key)?;

    let platform = get_platform();

    let master_pub_bytes = master_pub.to_bytes();
    let device_pub_bytes = device_pub.to_bytes();
    let x25519_pub_bytes = x25519_pub.as_bytes();

    // Insert device identity (singleton)
    sqlx::query(
        "INSERT OR REPLACE INTO device_identity \
         (id, device_index, device_name, device_platform, master_pub, device_pub, device_cert, x25519_pub, created_at) \
         VALUES (1, $1, $2, $3, $4, $5, $6, $7, $8)"
    )
    .bind(device_index as i64)
    .bind(device_name)
    .bind(&platform)
    .bind(&master_pub_bytes[..])
    .bind(&device_pub_bytes[..])
    .bind(&device_cert)
    .bind(&x25519_pub_bytes[..])
    .bind(now)
    .execute(pool)
    .await
    .map_err(|e| format!("Failed to store device identity: {e}"))?;

    // Also register this device in account_devices
    sqlx::query(
        "INSERT OR REPLACE INTO account_devices \
         (device_index, device_name, device_platform, device_pub, device_cert, last_seen_at, added_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(device_index as i64)
    .bind(device_name)
    .bind(&platform)
    .bind(&device_pub_bytes[..])
    .bind(&device_cert)
    .bind(now)
    .bind(now)
    .execute(pool)
    .await
    .map_err(|e| format!("Failed to register device: {e}"))?;

    keystore::persist_sealed_secrets(pool, &sealed).await?;

    Ok(DeviceIdentityResponse {
        device_index,
        device_name: device_name.to_string(),
        device_platform: platform,
        master_pub_hex: hex::encode(master_pub_bytes),
        device_pub_hex: hex::encode(device_pub_bytes),
        created_at: now,
    })
}

pub async fn get_device_identity(
    app: &AppHandle,
) -> Result<Option<DeviceIdentityResponse>, String> {
    let pool = db::get_pool(app)?;
    let row = sqlx::query(
        "SELECT device_index, device_name, device_platform, master_pub, device_pub, created_at \
         FROM device_identity WHERE id = 1",
    )
    .fetch_optional(&pool)
    .await
    .map_err(|e| format!("Failed to query device identity: {e}"))?;

    match row {
        Some(row) => {
            let master_pub_bytes: Vec<u8> = row.get("master_pub");
            let device_pub_bytes: Vec<u8> = row.get("device_pub");
            Ok(Some(DeviceIdentityResponse {
                device_index: row.get::<i64, _>("device_index") as u32,
                device_name: row.get("device_name"),
                device_platform: row.get("device_platform"),
                master_pub_hex: hex::encode(&master_pub_bytes),
                device_pub_hex: hex::encode(&device_pub_bytes),
                created_at: row.get("created_at"),
            }))
        }
        None => Ok(None),
    }
}

pub async fn has_identity(app: &AppHandle) -> Result<bool, String> {
    let pool = db::get_pool(app)?;
    let row = sqlx::query("SELECT COUNT(*) as cnt FROM device_identity")
        .fetch_one(&pool)
        .await
        .map_err(|e| format!("Failed to check identity: {e}"))?;

    Ok(row.get::<i64, _>("cnt") > 0)
}

fn get_platform() -> String {
    #[cfg(target_os = "macos")]
    return "macos".to_string();
    #[cfg(target_os = "linux")]
    return "linux".to_string();
    #[cfg(target_os = "windows")]
    return "windows".to_string();
    #[cfg(target_os = "android")]
    return "android".to_string();
    #[cfg(target_os = "ios")]
    return "ios".to_string();
    #[cfg(not(any(
        target_os = "macos",
        target_os = "linux",
        target_os = "windows",
        target_os = "android",
        target_os = "ios"
    )))]
    return "unknown".to_string();
}
