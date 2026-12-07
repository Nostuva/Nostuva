use ed25519_dalek::VerifyingKey;
use iroh::SecretKey;
use sqlx::{Row, SqlitePool};

use super::certificate::{EndpointCertificate, SyncCredentials};
use crate::identity::keys;
use crate::secrets::SecretStore;
use crate::sync::keystore;

struct StoredDevice {
    device_index: u32,
    created_at: i64,
    master_pub: Vec<u8>,
    device_pub: Vec<u8>,
    device_cert: Vec<u8>,
}

async fn load_stored_device(pool: &SqlitePool) -> Result<StoredDevice, String> {
    let row = sqlx::query(
        "SELECT device_index, created_at, master_pub, device_pub, device_cert \
         FROM device_identity WHERE id = 1",
    )
    .fetch_optional(pool)
    .await
    .map_err(|e| format!("Failed to read the device identity: {e}"))?
    .ok_or("No device identity found")?;
    Ok(StoredDevice {
        device_index: row.get::<i64, _>("device_index") as u32,
        created_at: row.get("created_at"),
        master_pub: row.get("master_pub"),
        device_pub: row.get("device_pub"),
        device_cert: row.get("device_cert"),
    })
}

fn verifying_key(bytes: &[u8], what: &str) -> Result<VerifyingKey, String> {
    let array: [u8; 32] = bytes
        .try_into()
        .map_err(|_| format!("Stored {what} has the wrong length"))?;
    VerifyingKey::from_bytes(&array).map_err(|_| format!("Stored {what} is not a valid key"))
}

pub async fn load_sync_credentials(
    pool: &SqlitePool,
    store: &dyn SecretStore,
    endpoint_key: &SecretKey,
) -> Result<SyncCredentials, String> {
    let stored = load_stored_device(pool).await?;
    let device_key = keystore::load_device_signing_key(pool, store).await?;
    let account_key = verifying_key(&stored.master_pub, "account key")?;
    let device_pub = verifying_key(&stored.device_pub, "device key")?;
    if device_key.verifying_key() != device_pub {
        return Err("The stored device secret does not match this device's public key".to_string());
    }
    let certified = keys::verify_device_cert(
        &account_key,
        &stored.device_cert,
        &device_pub,
        stored.device_index,
        stored.created_at,
    );
    if !certified {
        return Err("This device's account certificate does not verify".to_string());
    }
    let certificate = EndpointCertificate::issue(
        &device_key,
        stored.device_index,
        stored.created_at,
        stored.device_cert,
        endpoint_key.public(),
    );
    Ok(SyncCredentials::new(account_key, certificate))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::create_identity;
    use crate::secrets::testing::MemoryStore;
    use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};

    const PHRASE: &str =
        "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";
    const OTHER_PHRASE: &str =
        "legal winner thank year wave sausage worth useful legal winner thank yellow";

    async fn pool_with_identity(
        dir: &tempfile::TempDir,
        store: &MemoryStore,
        phrase: &str,
    ) -> SqlitePool {
        let options = SqliteConnectOptions::new()
            .filename(dir.path().join("test.db"))
            .create_if_missing(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await
            .unwrap();
        crate::testing::apply_migrations(&pool).await;
        create_identity(&pool, store, phrase, "laptop")
            .await
            .unwrap();
        pool
    }

    #[test]
    fn credentials_from_a_stored_identity_bind_the_endpoint_key() {
        tauri::async_runtime::block_on(async {
            let dir = tempfile::tempdir().unwrap();
            let store = MemoryStore::default();
            let pool = pool_with_identity(&dir, &store, PHRASE).await;
            let endpoint_key = SecretKey::generate();

            let credentials = load_sync_credentials(&pool, &store, &endpoint_key)
                .await
                .unwrap();

            assert_eq!(credentials.endpoint_id().unwrap(), endpoint_key.public());
            let reflected = credentials
                .verify_peer(credentials.certificate(), endpoint_key.public())
                .unwrap();
            assert_eq!(reflected.endpoint_id, endpoint_key.public());
        });
    }

    #[test]
    fn two_stores_of_the_same_seed_trust_each_other_and_a_different_seed_trusts_neither() {
        tauri::async_runtime::block_on(async {
            let dir_a = tempfile::tempdir().unwrap();
            let dir_b = tempfile::tempdir().unwrap();
            let dir_c = tempfile::tempdir().unwrap();
            let (store_a, store_b, store_c) = (
                MemoryStore::default(),
                MemoryStore::default(),
                MemoryStore::default(),
            );
            let pool_a = pool_with_identity(&dir_a, &store_a, PHRASE).await;
            let pool_b = pool_with_identity(&dir_b, &store_b, PHRASE).await;
            let pool_c = pool_with_identity(&dir_c, &store_c, OTHER_PHRASE).await;
            let (key_a, key_b, key_c) = (
                SecretKey::generate(),
                SecretKey::generate(),
                SecretKey::generate(),
            );
            let a = load_sync_credentials(&pool_a, &store_a, &key_a)
                .await
                .unwrap();
            let b = load_sync_credentials(&pool_b, &store_b, &key_b)
                .await
                .unwrap();
            let c = load_sync_credentials(&pool_c, &store_c, &key_c)
                .await
                .unwrap();

            assert!(a.verify_peer(b.certificate(), key_b.public()).is_ok());
            assert!(b.verify_peer(a.certificate(), key_a.public()).is_ok());
            assert!(a.verify_peer(c.certificate(), key_c.public()).is_err());
            assert!(c.verify_peer(a.certificate(), key_a.public()).is_err());
        });
    }

    #[test]
    fn missing_wrapping_key_is_an_error_not_a_fresh_identity() {
        tauri::async_runtime::block_on(async {
            let dir = tempfile::tempdir().unwrap();
            let store = MemoryStore::default();
            let pool = pool_with_identity(&dir, &store, PHRASE).await;
            store.delete("sync_wrapping_key").unwrap();

            let error = load_sync_credentials(&pool, &store, &SecretKey::generate())
                .await
                .unwrap_err();

            assert!(error.contains("wrapping key"));
        });
    }

    #[test]
    fn no_identity_is_reported() {
        tauri::async_runtime::block_on(async {
            let dir = tempfile::tempdir().unwrap();
            let store = MemoryStore::default();
            let options = SqliteConnectOptions::new()
                .filename(dir.path().join("test.db"))
                .create_if_missing(true);
            let pool = SqlitePoolOptions::new()
                .max_connections(1)
                .connect_with(options)
                .await
                .unwrap();
            crate::testing::apply_migrations(&pool).await;

            let error = load_sync_credentials(&pool, &store, &SecretKey::generate())
                .await
                .unwrap_err();

            assert_eq!(error, "No device identity found");
        });
    }
}
