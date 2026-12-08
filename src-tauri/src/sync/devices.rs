use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

use crate::app_meta::{read_meta, write_meta};
use crate::sync::protocol::DeviceProfile;

const REMOVED_DEVICES_KEY: &str = "sync_removed_devices";
/// The device whose code this one joined with, until it first connects.
pub const INVITER_KEY: &str = "sync_inviter";
const MAX_NAME_CHARS: usize = 64;
const MAX_PLATFORM_CHARS: usize = 16;
const UNKNOWN_PLATFORM: &str = "unknown";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemovedDevice {
    pub device_index: u32,
    pub device_name: String,
    pub device_platform: String,
    pub device_pub_hex: String,
    pub removed_at: i64,
}

fn now_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

pub fn clean_name(raw: &str) -> String {
    raw.chars()
        .filter(|c| !c.is_control())
        .take(MAX_NAME_CHARS)
        .collect::<String>()
        .trim()
        .to_string()
}

pub fn clean_platform(raw: &str) -> String {
    let platform: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(MAX_PLATFORM_CHARS)
        .collect::<String>()
        .to_ascii_lowercase();
    if platform.is_empty() {
        UNKNOWN_PLATFORM.to_string()
    } else {
        platform
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InvitingDevice {
    pub endpoint_id: String,
    pub device_name: String,
    pub device_platform: String,
}

/// Keeps the name the pairing step gave the inviting device; its row only exists once it connects.
pub async fn remember_inviter(
    pool: &SqlitePool,
    endpoint_id: &str,
    name: &str,
    platform: &str,
) -> Result<(), String> {
    let inviter = InvitingDevice {
        endpoint_id: endpoint_id.to_string(),
        device_name: clean_name(name),
        device_platform: clean_platform(platform),
    };
    let raw = serde_json::to_string(&inviter).map_err(|e| e.to_string())?;
    write_meta(pool, INVITER_KEY, &raw).await
}

pub async fn inviting_device(pool: &SqlitePool) -> Result<Option<InvitingDevice>, String> {
    Ok(read_meta(pool, INVITER_KEY)
        .await?
        .and_then(|raw| serde_json::from_str(&raw).ok()))
}

/// Gives the inviting device's placeholder row the name from pairing once it connects.
pub async fn name_inviter(
    pool: &SqlitePool,
    endpoint_id: &str,
    device_pub: &[u8; 32],
) -> Result<bool, String> {
    let Some(inviter) = inviting_device(pool).await? else {
        return Ok(false);
    };
    if inviter.endpoint_id != endpoint_id {
        return Ok(false);
    }
    let named = sqlx::query(
        "UPDATE account_devices SET device_name = $1, device_platform = $2 \
         WHERE device_pub = $3 AND device_name = 'Device ' || device_index",
    )
    .bind(&inviter.device_name)
    .bind(&inviter.device_platform)
    .bind(&device_pub[..])
    .execute(pool)
    .await
    .map_err(|e| format!("Failed to name the inviting device: {e}"))?
    .rows_affected();
    sqlx::query("DELETE FROM app_meta WHERE key = $1")
        .bind(INVITER_KEY)
        .execute(pool)
        .await
        .map_err(|e| e.to_string())?;
    Ok(named > 0)
}

pub async fn removed_devices(pool: &SqlitePool) -> Result<Vec<RemovedDevice>, String> {
    let raw = read_meta(pool, REMOVED_DEVICES_KEY).await?;
    Ok(raw
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default())
}

async fn save_removed(pool: &SqlitePool, removed: &[RemovedDevice]) -> Result<(), String> {
    let raw = serde_json::to_string(removed).map_err(|e| e.to_string())?;
    write_meta(pool, REMOVED_DEVICES_KEY, &raw).await
}

pub async fn is_removed(pool: &SqlitePool, device_pub: &[u8; 32]) -> bool {
    let hex = hex::encode(device_pub);
    removed_devices(pool)
        .await
        .inspect_err(|error| log::warn!("Could not read the removed devices: {error}"))
        .unwrap_or_default()
        .iter()
        .any(|device| device.device_pub_hex == hex)
}

pub async fn display_name(pool: &SqlitePool, device_pub: &[u8; 32]) -> String {
    sqlx::query_scalar::<_, String>("SELECT device_name FROM account_devices WHERE device_pub = $1")
        .bind(&device_pub[..])
        .fetch_optional(pool)
        .await
        .ok()
        .flatten()
        .unwrap_or_else(|| "another device".to_string())
}

pub async fn note_authenticated_peer(
    pool: &SqlitePool,
    device_index: u32,
    device_pub: &[u8; 32],
) -> Result<bool, String> {
    let own_pub: Option<Vec<u8>> =
        sqlx::query_scalar("SELECT device_pub FROM device_identity WHERE id = 1")
            .fetch_optional(pool)
            .await
            .map_err(|e| e.to_string())?;
    if own_pub.as_deref() == Some(&device_pub[..]) {
        return Ok(false);
    }
    let known: Option<Vec<u8>> =
        sqlx::query_scalar("SELECT device_pub FROM account_devices WHERE device_index = $1")
            .bind(i64::from(device_index))
            .fetch_optional(pool)
            .await
            .map_err(|e| e.to_string())?;
    let placeholder = format!("Device {device_index}");
    sqlx::query(
        "INSERT INTO account_devices \
         (device_index, device_name, device_platform, device_pub, device_cert, last_seen_at) \
         VALUES ($1, $2, $3, $4, x'', $5) \
         ON CONFLICT(device_index) DO UPDATE SET \
           device_pub = excluded.device_pub, last_seen_at = excluded.last_seen_at",
    )
    .bind(i64::from(device_index))
    .bind(placeholder)
    .bind(UNKNOWN_PLATFORM)
    .bind(&device_pub[..])
    .bind(now_millis())
    .execute(pool)
    .await
    .map_err(|e| format!("Failed to remember the device: {e}"))?;
    Ok(known.as_deref() != Some(&device_pub[..]))
}

pub async fn note_profile(
    pool: &SqlitePool,
    device_pub_hex: &str,
    profile: &DeviceProfile,
) -> Result<bool, String> {
    let Ok(device_pub) = hex::decode(device_pub_hex) else {
        return Ok(false);
    };
    let name = clean_name(&profile.name);
    if name.is_empty() {
        return Ok(false);
    }
    let platform = clean_platform(&profile.platform);
    sqlx::query(
        "UPDATE account_devices SET device_name = $1, device_platform = $2 \
         WHERE device_pub = $3 AND (device_name != $1 OR device_platform != $2)",
    )
    .bind(name)
    .bind(platform)
    .bind(device_pub)
    .execute(pool)
    .await
    .map(|done| done.rows_affected() > 0)
    .map_err(|e| format!("Failed to save the device details: {e}"))
}

/// Marks a device removed that this library never listed (restoring a copy made before it joined).
pub async fn remember_removed(pool: &SqlitePool, device_pub: &[u8]) -> Result<(), String> {
    let device_pub_hex = hex::encode(device_pub);
    let mut all = removed_devices(pool).await?;
    if all
        .iter()
        .any(|device| device.device_pub_hex == device_pub_hex)
    {
        return Ok(());
    }
    all.push(RemovedDevice {
        device_index: 0,
        device_name: String::new(),
        device_platform: UNKNOWN_PLATFORM.to_string(),
        device_pub_hex,
        removed_at: now_millis(),
    });
    save_removed(pool, &all).await
}

pub async fn remove_remote_device(
    pool: &SqlitePool,
    device_index: u32,
) -> Result<RemovedDevice, String> {
    let row: Option<(String, String, Vec<u8>)> = sqlx::query_as(
        "SELECT device_name, device_platform, device_pub FROM account_devices \
         WHERE device_index = $1 \
           AND device_pub != (SELECT device_pub FROM device_identity WHERE id = 1)",
    )
    .bind(i64::from(device_index))
    .fetch_optional(pool)
    .await
    .map_err(|e| e.to_string())?;
    let (device_name, device_platform, device_pub) =
        row.ok_or("That device isn't linked here, or it is this device.")?;
    let removed = RemovedDevice {
        device_index,
        device_name,
        device_platform,
        device_pub_hex: hex::encode(device_pub),
        removed_at: now_millis(),
    };
    let mut all = removed_devices(pool).await?;
    all.retain(|device| device.device_pub_hex != removed.device_pub_hex);
    all.push(removed.clone());
    save_removed(pool, &all).await?;
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|e| e.to_string())?;
    let cleared = sqlx::query("DELETE FROM automatic_space_pending_receives WHERE peer_id = ?")
        .bind(&removed.device_pub_hex)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?
        .rows_affected();
    if cleared > 0 {
        sqlx::query(
            "UPDATE automatic_space_library_clock SET revision = revision + 1 WHERE singleton = 1",
        )
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    }
    sqlx::query("DELETE FROM account_devices WHERE device_index = $1")
        .bind(i64::from(device_index))
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("Failed to remove device: {e}"))?;
    tx.commit().await.map_err(|e| e.to_string())?;
    Ok(removed)
}

pub async fn allow_removed_device(pool: &SqlitePool, device_pub_hex: &str) -> Result<(), String> {
    let mut all = removed_devices(pool).await?;
    let before = all.len();
    all.retain(|device| device.device_pub_hex != device_pub_hex);
    if all.len() == before {
        return Ok(());
    }
    save_removed(pool, &all).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::apply_migrations;
    use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};

    async fn pool(dir: &tempfile::TempDir) -> SqlitePool {
        let options = SqliteConnectOptions::new()
            .filename(dir.path().join("test.db"))
            .create_if_missing(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await
            .unwrap();
        apply_migrations(&pool).await;
        pool
    }

    async fn own_device(pool: &SqlitePool, device_pub: [u8; 32]) {
        sqlx::query(
            "INSERT INTO device_identity \
             (id, device_index, device_name, device_platform, master_pub, device_pub, device_cert, \
              x25519_pub, created_at) \
             VALUES (1, 3, 'this', 'linux', x'00', $1, x'00', x'00', 1)",
        )
        .bind(&device_pub[..])
        .execute(pool)
        .await
        .unwrap();
    }

    async fn names(pool: &SqlitePool) -> Vec<(i64, String, String)> {
        sqlx::query_as(
            "SELECT device_index, device_name, device_platform FROM account_devices \
             ORDER BY device_index",
        )
        .fetch_all(pool)
        .await
        .unwrap()
    }

    #[test]
    fn an_authenticated_peer_is_listed_once_with_a_placeholder_name() {
        tauri::async_runtime::block_on(async {
            let dir = tempfile::tempdir().unwrap();
            let pool = pool(&dir).await;
            own_device(&pool, [1; 32]).await;
            note_authenticated_peer(&pool, 9, &[2; 32]).await.unwrap();
            note_authenticated_peer(&pool, 9, &[2; 32]).await.unwrap();
            assert_eq!(
                names(&pool).await,
                vec![(9, "Device 9".to_string(), "unknown".to_string())]
            );
        });
    }

    #[test]
    fn the_roster_counts_as_changed_only_when_a_listed_detail_changed() {
        tauri::async_runtime::block_on(async {
            let dir = tempfile::tempdir().unwrap();
            let pool = pool(&dir).await;
            own_device(&pool, [1; 32]).await;
            let laptop = |name: &str| DeviceProfile {
                name: name.to_string(),
                platform: "linux".to_string(),
            };
            let hex = hex::encode([2u8; 32]);
            assert!(note_authenticated_peer(&pool, 9, &[2; 32]).await.unwrap());
            assert!(!note_authenticated_peer(&pool, 9, &[2; 32]).await.unwrap());
            assert!(!note_authenticated_peer(&pool, 3, &[1; 32]).await.unwrap());
            assert!(note_profile(&pool, &hex, &laptop("Laptop B"))
                .await
                .unwrap());
            assert!(!note_profile(&pool, &hex, &laptop("Laptop B"))
                .await
                .unwrap());
            assert!(note_profile(&pool, &hex, &laptop("Studio")).await.unwrap());
            assert!(!note_profile(&pool, &hex, &laptop(" \n ")).await.unwrap());
            assert!(!note_authenticated_peer(&pool, 9, &[2; 32]).await.unwrap());
        });
    }

    #[test]
    fn the_inviting_device_is_named_from_pairing_when_it_first_connects() {
        tauri::async_runtime::block_on(async {
            let dir = tempfile::tempdir().unwrap();
            let pool = pool(&dir).await;
            own_device(&pool, [1; 32]).await;
            remember_inviter(&pool, "inviter", "Studio desktop", "Linux")
                .await
                .unwrap();
            note_authenticated_peer(&pool, 7, &[3; 32]).await.unwrap();
            assert!(!name_inviter(&pool, "someone-else", &[3; 32]).await.unwrap());
            assert!(inviting_device(&pool).await.unwrap().is_some());

            note_authenticated_peer(&pool, 9, &[2; 32]).await.unwrap();
            assert!(name_inviter(&pool, "inviter", &[2; 32]).await.unwrap());

            assert_eq!(
                names(&pool).await,
                vec![
                    (7, "Device 7".to_string(), "unknown".to_string()),
                    (9, "Studio desktop".to_string(), "linux".to_string()),
                ]
            );
            assert_eq!(inviting_device(&pool).await.unwrap(), None);
        });
    }

    #[test]
    fn a_name_from_the_device_itself_wins_over_the_one_from_pairing() {
        tauri::async_runtime::block_on(async {
            let dir = tempfile::tempdir().unwrap();
            let pool = pool(&dir).await;
            remember_inviter(&pool, "inviter", "Old name", "linux")
                .await
                .unwrap();
            note_authenticated_peer(&pool, 9, &[2; 32]).await.unwrap();
            let profile = DeviceProfile {
                name: "Studio".to_string(),
                platform: "macos".to_string(),
            };
            note_profile(&pool, &hex::encode([2u8; 32]), &profile)
                .await
                .unwrap();
            assert!(!name_inviter(&pool, "inviter", &[2; 32]).await.unwrap());
            assert_eq!(names(&pool).await[0].1, "Studio");
        });
    }

    #[test]
    fn this_device_is_never_listed_as_a_peer() {
        tauri::async_runtime::block_on(async {
            let dir = tempfile::tempdir().unwrap();
            let pool = pool(&dir).await;
            own_device(&pool, [1; 32]).await;
            note_authenticated_peer(&pool, 3, &[1; 32]).await.unwrap();
            assert!(names(&pool).await.is_empty());
        });
    }

    #[test]
    fn a_hello_profile_is_cleaned_before_it_is_stored() {
        tauri::async_runtime::block_on(async {
            let dir = tempfile::tempdir().unwrap();
            let pool = pool(&dir).await;
            note_authenticated_peer(&pool, 9, &[2; 32]).await.unwrap();
            let profile = DeviceProfile {
                name: format!("  Pixel\n\u{7}{}  ", "x".repeat(200)),
                platform: "Android; DROP".to_string(),
            };
            note_profile(&pool, &hex::encode([2u8; 32]), &profile)
                .await
                .unwrap();
            let rows = names(&pool).await;
            assert_eq!(rows.len(), 1);
            assert!(rows[0].1.starts_with("Pixel"));
            assert!(!rows[0].1.contains('\n') && rows[0].1.chars().count() <= 64);
            assert_eq!(rows[0].2, "androiddrop");
        });
    }

    #[test]
    fn an_empty_profile_name_keeps_the_placeholder() {
        tauri::async_runtime::block_on(async {
            let dir = tempfile::tempdir().unwrap();
            let pool = pool(&dir).await;
            note_authenticated_peer(&pool, 9, &[2; 32]).await.unwrap();
            let profile = DeviceProfile {
                name: " \n ".to_string(),
                platform: "linux".to_string(),
            };
            note_profile(&pool, &hex::encode([2u8; 32]), &profile)
                .await
                .unwrap();
            assert_eq!(names(&pool).await[0].1, "Device 9");
        });
    }

    #[test]
    fn removing_a_device_blocks_it_until_it_is_allowed_again() {
        tauri::async_runtime::block_on(async {
            let dir = tempfile::tempdir().unwrap();
            let pool = pool(&dir).await;
            own_device(&pool, [1; 32]).await;
            note_authenticated_peer(&pool, 9, &[2; 32]).await.unwrap();
            assert!(!is_removed(&pool, &[2; 32]).await);

            let removed = remove_remote_device(&pool, 9).await.unwrap();

            assert!(names(&pool).await.is_empty());
            assert!(is_removed(&pool, &[2; 32]).await);
            assert_eq!(removed.device_pub_hex, hex::encode([2u8; 32]));
            assert_eq!(removed_devices(&pool).await.unwrap().len(), 1);

            allow_removed_device(&pool, &removed.device_pub_hex)
                .await
                .unwrap();
            assert!(!is_removed(&pool, &[2; 32]).await);
        });
    }

    #[test]
    fn this_device_cannot_be_removed() {
        tauri::async_runtime::block_on(async {
            let dir = tempfile::tempdir().unwrap();
            let pool = pool(&dir).await;
            own_device(&pool, [1; 32]).await;
            sqlx::query(
                "INSERT INTO account_devices (device_index, device_name, device_platform, device_pub, device_cert) \
                 VALUES (3, 'this', 'linux', $1, x'')",
            )
            .bind(&[1u8; 32][..])
            .execute(&pool)
            .await
            .unwrap();
            assert!(remove_remote_device(&pool, 3).await.is_err());
            assert_eq!(names(&pool).await.len(), 1);
        });
    }
}
