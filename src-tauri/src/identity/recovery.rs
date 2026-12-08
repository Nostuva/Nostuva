use sqlx::{Row, SqlitePool};

use super::{keys, seed};
use crate::secrets::SecretStore;
use crate::sync::keystore;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecoveryError {
    NoIdentity,
    InvalidPhrase(String),
    WrongIdentity,
    DeviceKeyMismatch,
    Storage(String),
}

impl std::fmt::Display for RecoveryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RecoveryError::NoIdentity => f.write_str("This device has no account to recover."),
            RecoveryError::InvalidPhrase(reason) => f.write_str(reason),
            RecoveryError::WrongIdentity => {
                f.write_str("That recovery phrase doesn't belong to this account.")
            }
            RecoveryError::DeviceKeyMismatch => f.write_str(
                "That recovery phrase matches this account, but it doesn't reproduce this device's key. Nothing was changed.",
            ),
            RecoveryError::Storage(reason) => write!(f, "Couldn't save the sync keys: {reason}"),
        }
    }
}

impl From<RecoveryError> for String {
    fn from(error: RecoveryError) -> Self {
        error.to_string()
    }
}

struct StoredIdentity {
    device_index: u32,
    master_pub: Vec<u8>,
    device_pub: Vec<u8>,
}

async fn load_identity(pool: &SqlitePool) -> Result<StoredIdentity, RecoveryError> {
    let row = sqlx::query(
        "SELECT device_index, master_pub, device_pub FROM device_identity WHERE id = 1",
    )
    .fetch_optional(pool)
    .await
    .map_err(|e| RecoveryError::Storage(format!("Failed to read the device identity: {e}")))?
    .ok_or(RecoveryError::NoIdentity)?;
    Ok(StoredIdentity {
        device_index: row.get::<i64, _>("device_index") as u32,
        master_pub: row.get("master_pub"),
        device_pub: row.get("device_pub"),
    })
}

pub async fn recover_sync_secrets(
    pool: &SqlitePool,
    store: &dyn SecretStore,
    seed_phrase: &str,
) -> Result<(), RecoveryError> {
    let stored = load_identity(pool).await?;

    let raw_seed = seed::mnemonic_to_seed(seed_phrase).map_err(RecoveryError::InvalidPhrase)?;

    let (_, master_pub) = keys::derive_master_keypair(&raw_seed);
    if master_pub.as_bytes()[..] != stored.master_pub[..] {
        return Err(RecoveryError::WrongIdentity);
    }

    let (master_signing, _) = keys::derive_master_keypair(&raw_seed);
    let (seeded, _) = keys::derive_device_keypair(&raw_seed, stored.device_index);
    let (paired, _) = keys::derive_paired_device_keypair(&master_signing, stored.device_index);
    let device_signing = [seeded, paired]
        .into_iter()
        .find(|key| key.verifying_key().as_bytes()[..] == stored.device_pub[..])
        .ok_or(RecoveryError::DeviceKeyMismatch)?;

    let sync_enc_key = keys::derive_sync_enc_key(&raw_seed);
    keystore::store_device_secrets(
        pool,
        store,
        &device_signing.to_bytes(),
        &sync_enc_key,
        Some(&master_signing.to_bytes()),
    )
    .await
    .map_err(RecoveryError::Storage)
}

/// A device set up before the account key was kept asks for the phrase once before it adds a
/// device. The phrase must reproduce the stored account public key; only the key is kept.
pub async fn unlock_account_key(
    pool: &SqlitePool,
    store: &dyn SecretStore,
    seed_phrase: &str,
) -> Result<(), RecoveryError> {
    let stored = load_identity(pool).await?;
    let raw_seed = seed::mnemonic_to_seed(seed_phrase).map_err(RecoveryError::InvalidPhrase)?;
    let (master_signing, master_pub) = keys::derive_master_keypair(&raw_seed);
    if master_pub.as_bytes()[..] != stored.master_pub[..] {
        return Err(RecoveryError::WrongIdentity);
    }
    keystore::store_master_signing_key(pool, store, &master_signing.to_bytes())
        .await
        .map_err(RecoveryError::Storage)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::create_identity;
    use crate::secrets::testing::MemoryStore;
    use crate::sync::keystore::{sync_secrets_status, SyncSecretsStatus};
    use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};

    const PHRASE: &str =
        "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";
    const OTHER_PHRASE: &str =
        "legal winner thank year wave sausage worth useful legal winner thank yellow";
    const WRAPPING_KEY: &str = "sync_wrapping_key";

    async fn migrated_pool(dir: &tempfile::TempDir) -> SqlitePool {
        let options = SqliteConnectOptions::new()
            .filename(dir.path().join("test.db"))
            .create_if_missing(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await
            .unwrap();
        crate::testing::apply_migrations(&pool).await;
        pool
    }

    async fn identity_rows(pool: &SqlitePool) -> Vec<Vec<u8>> {
        let row = sqlx::query(
            "SELECT device_priv_enc, sync_enc_key_enc, device_cert, device_pub, master_pub \
             FROM device_identity WHERE id = 1",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        [
            "device_priv_enc",
            "sync_enc_key_enc",
            "device_cert",
            "device_pub",
            "master_pub",
        ]
        .iter()
        .map(|column| row.get::<Vec<u8>, _>(*column))
        .collect()
    }

    async fn device_count(pool: &SqlitePool) -> i64 {
        sqlx::query_scalar("SELECT COUNT(*) FROM account_devices")
            .fetch_one(pool)
            .await
            .unwrap()
    }

    async fn status(pool: &SqlitePool, store: &MemoryStore) -> SyncSecretsStatus {
        sync_secrets_status(pool, store).await.unwrap()
    }

    #[test]
    fn the_right_seed_restores_the_secrets_of_the_same_device() {
        tauri::async_runtime::block_on(async {
            let dir = tempfile::tempdir().unwrap();
            let pool = migrated_pool(&dir).await;
            let store = MemoryStore::default();
            sqlx::query(
                "INSERT INTO account_devices (device_index, device_name, device_platform, device_pub, device_cert) \
                 VALUES (0, 'other', 'linux', x'00', x'00')",
            )
            .execute(&pool)
            .await
            .unwrap();
            let created = create_identity(&pool, &store, PHRASE, "laptop")
                .await
                .unwrap();
            assert_ne!(created.device_index, 0);
            assert_eq!(status(&pool, &store).await, SyncSecretsStatus::Ok);
            let before = identity_rows(&pool).await;
            let devices_before = device_count(&pool).await;

            store.delete(WRAPPING_KEY).unwrap();
            assert_eq!(status(&pool, &store).await, SyncSecretsStatus::NeedsSeed);

            recover_sync_secrets(&pool, &store, PHRASE).await.unwrap();

            assert_eq!(status(&pool, &store).await, SyncSecretsStatus::Ok);
            let after = identity_rows(&pool).await;
            assert_ne!(after[0], before[0]);
            assert_eq!(after[2..], before[2..]);
            assert_eq!(device_count(&pool).await, devices_before);
            let index: i64 = sqlx::query_scalar("SELECT device_index FROM device_identity")
                .fetch_one(&pool)
                .await
                .unwrap();
            assert_eq!(index, i64::from(created.device_index));
        });
    }

    #[test]
    fn two_installs_of_one_phrase_get_different_device_keys() {
        tauri::async_runtime::block_on(async {
            let mut keys = Vec::new();
            for _ in 0..2 {
                let dir = tempfile::tempdir().unwrap();
                let pool = migrated_pool(&dir).await;
                let store = MemoryStore::default();
                let created = create_identity(&pool, &store, PHRASE, "laptop")
                    .await
                    .unwrap();
                assert_ne!(created.device_index, 0);
                keys.push((created.device_index, created.device_pub_hex));
            }
            assert_ne!(keys[0].0, keys[1].0);
            assert_ne!(keys[0].1, keys[1].1);
        });
    }

    #[test]
    fn a_wrapping_key_from_another_install_needs_the_seed_and_recovers() {
        tauri::async_runtime::block_on(async {
            let dir = tempfile::tempdir().unwrap();
            let pool = migrated_pool(&dir).await;
            let store = MemoryStore::default();
            create_identity(&pool, &store, PHRASE, "laptop")
                .await
                .unwrap();

            store.set(WRAPPING_KEY, &"ab".repeat(32)).unwrap();
            assert_eq!(status(&pool, &store).await, SyncSecretsStatus::NeedsSeed);
            store.set(WRAPPING_KEY, "not hex").unwrap();
            assert_eq!(status(&pool, &store).await, SyncSecretsStatus::NeedsSeed);

            recover_sync_secrets(&pool, &store, PHRASE).await.unwrap();
            assert_eq!(status(&pool, &store).await, SyncSecretsStatus::Ok);
        });
    }

    #[test]
    fn blobs_that_fail_to_decrypt_need_the_seed() {
        tauri::async_runtime::block_on(async {
            let dir = tempfile::tempdir().unwrap();
            let pool = migrated_pool(&dir).await;
            let store = MemoryStore::default();
            create_identity(&pool, &store, PHRASE, "laptop")
                .await
                .unwrap();

            sqlx::query("UPDATE device_identity SET sync_enc_key_enc = zeroblob(60)")
                .execute(&pool)
                .await
                .unwrap();
            assert_eq!(status(&pool, &store).await, SyncSecretsStatus::NeedsSeed);

            sqlx::query(
                "UPDATE device_identity SET device_priv_enc = NULL, sync_enc_key_enc = NULL",
            )
            .execute(&pool)
            .await
            .unwrap();
            assert_eq!(status(&pool, &store).await, SyncSecretsStatus::NeedsSeed);
        });
    }

    #[test]
    fn a_wrong_seed_is_rejected_and_nothing_is_written() {
        tauri::async_runtime::block_on(async {
            let dir = tempfile::tempdir().unwrap();
            let pool = migrated_pool(&dir).await;
            let store = MemoryStore::default();
            create_identity(&pool, &store, PHRASE, "laptop")
                .await
                .unwrap();
            store.delete(WRAPPING_KEY).unwrap();
            let rows_before = identity_rows(&pool).await;
            let store_before = store.snapshot();

            let wrong = recover_sync_secrets(&pool, &store, OTHER_PHRASE).await;
            let invalid = recover_sync_secrets(&pool, &store, "not a recovery phrase").await;

            assert_eq!(wrong, Err(RecoveryError::WrongIdentity));
            assert!(matches!(invalid, Err(RecoveryError::InvalidPhrase(_))));
            assert_eq!(identity_rows(&pool).await, rows_before);
            assert_eq!(store.snapshot(), store_before);
            assert_eq!(status(&pool, &store).await, SyncSecretsStatus::NeedsSeed);
        });
    }

    #[test]
    fn a_seed_that_does_not_reproduce_the_device_key_is_rejected() {
        tauri::async_runtime::block_on(async {
            let dir = tempfile::tempdir().unwrap();
            let pool = migrated_pool(&dir).await;
            let store = MemoryStore::default();
            create_identity(&pool, &store, PHRASE, "laptop")
                .await
                .unwrap();
            store.delete(WRAPPING_KEY).unwrap();
            sqlx::query("UPDATE device_identity SET device_pub = zeroblob(32)")
                .execute(&pool)
                .await
                .unwrap();
            let rows_before = identity_rows(&pool).await;

            let result = recover_sync_secrets(&pool, &store, PHRASE).await;

            assert_eq!(result, Err(RecoveryError::DeviceKeyMismatch));
            assert_eq!(identity_rows(&pool).await, rows_before);
            assert!(store.snapshot().is_empty());
        });
    }

    #[test]
    fn a_missing_identity_is_reported_and_nothing_is_written() {
        tauri::async_runtime::block_on(async {
            let dir = tempfile::tempdir().unwrap();
            let pool = migrated_pool(&dir).await;
            let store = MemoryStore::default();

            assert_eq!(status(&pool, &store).await, SyncSecretsStatus::NoIdentity);
            let result = recover_sync_secrets(&pool, &store, PHRASE).await;

            assert_eq!(result, Err(RecoveryError::NoIdentity));
            assert!(store.snapshot().is_empty());
            assert_eq!(device_count(&pool).await, 0);
        });
    }

    #[test]
    fn an_unavailable_store_is_reported_and_never_replaced_by_the_database() {
        tauri::async_runtime::block_on(async {
            let dir = tempfile::tempdir().unwrap();
            let pool = migrated_pool(&dir).await;
            let working = MemoryStore::default();
            create_identity(&pool, &working, PHRASE, "laptop")
                .await
                .unwrap();
            let unavailable = MemoryStore {
                unavailable: true,
                ..Default::default()
            };
            let rows_before = identity_rows(&pool).await;

            assert_eq!(
                status(&pool, &unavailable).await,
                SyncSecretsStatus::StoreUnavailable
            );
            let result = recover_sync_secrets(&pool, &unavailable, PHRASE).await;

            assert!(matches!(result, Err(RecoveryError::Storage(_))));
            assert_eq!(identity_rows(&pool).await, rows_before);
        });
    }

    #[test]
    fn setting_up_without_a_working_store_creates_no_identity() {
        tauri::async_runtime::block_on(async {
            let dir = tempfile::tempdir().unwrap();
            let pool = migrated_pool(&dir).await;
            let unavailable = MemoryStore {
                unavailable: true,
                ..Default::default()
            };

            assert!(create_identity(&pool, &unavailable, PHRASE, "laptop")
                .await
                .is_err());

            let identities: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM device_identity")
                .fetch_one(&pool)
                .await
                .unwrap();
            assert_eq!(identities, 0);
            assert_eq!(device_count(&pool).await, 0);
        });
    }

    #[test]
    fn an_unavailable_store_wins_over_a_missing_identity() {
        tauri::async_runtime::block_on(async {
            let dir = tempfile::tempdir().unwrap();
            let pool = migrated_pool(&dir).await;
            let unavailable = MemoryStore {
                unavailable: true,
                ..Default::default()
            };

            assert_eq!(
                status(&pool, &unavailable).await,
                SyncSecretsStatus::StoreUnavailable
            );
        });
    }

    async fn forget_account_key(pool: &SqlitePool) {
        sqlx::query("UPDATE device_identity SET master_priv_enc = NULL")
            .execute(pool)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn a_device_set_up_before_the_update_is_asked_for_the_phrase_once() {
        let dir = tempfile::tempdir().unwrap();
        let pool = migrated_pool(&dir).await;
        let store = MemoryStore::default();
        let created = create_identity(&pool, &store, PHRASE, "laptop").await.unwrap();
        forget_account_key(&pool).await;
        assert!(keystore::load_master_signing_key(&pool, &store)
            .await
            .unwrap()
            .is_none());

        assert_eq!(
            unlock_account_key(&pool, &store, OTHER_PHRASE).await,
            Err(RecoveryError::WrongIdentity)
        );
        assert!(keystore::load_master_signing_key(&pool, &store)
            .await
            .unwrap()
            .is_none());

        unlock_account_key(&pool, &store, PHRASE).await.unwrap();
        let master = keystore::load_master_signing_key(&pool, &store)
            .await
            .unwrap()
            .expect("the account key is kept after one phrase entry");
        assert_eq!(hex::encode(master.verifying_key().to_bytes()), created.master_pub_hex);
        assert_eq!(status(&pool, &store).await, SyncSecretsStatus::Ok);
    }

    #[tokio::test]
    async fn the_phrase_recovers_a_paired_device_and_its_account_key() {
        let dir = tempfile::tempdir().unwrap();
        let pool = migrated_pool(&dir).await;
        let store = MemoryStore::default();
        let raw_seed = seed::mnemonic_to_seed(PHRASE).unwrap();
        let account = crate::identity::AccountKeys {
            master: keys::derive_master_keypair(&raw_seed).0,
            x25519_pub: *keys::derive_x25519_keypair(&raw_seed).1.as_bytes(),
            sync_enc_key: keys::derive_sync_enc_key(&raw_seed),
        };
        crate::identity::create_paired_identity(&pool, &store, &account, 42, "phone")
            .await
            .unwrap();
        store.delete(WRAPPING_KEY).unwrap();
        assert_eq!(status(&pool, &store).await, SyncSecretsStatus::NeedsSeed);
        recover_sync_secrets(&pool, &store, PHRASE).await.unwrap();
        assert_eq!(status(&pool, &store).await, SyncSecretsStatus::Ok);
        assert!(keystore::load_master_signing_key(&pool, &store)
            .await
            .unwrap()
            .is_some());
    }
}
