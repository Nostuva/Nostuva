//! A restored safety copy holds older versions under this device's own identity. Peers
//! already hold the counters this device issued after the copy, for other content, so
//! from then on the device issues every counter above the highest it may have used.

use std::collections::HashMap;
use std::sync::{LazyLock, RwLock};

use sqlx::{SqliteConnection, SqlitePool};

use super::vector::DeviceId;

const FLOOR_KEY: &str = "sync_counter_floor";
/// The highest counter this device issued, written with every sealed write: protected
/// vectors can't be read back, and the clock alone isn't monotonic.
const ISSUED_KEY: &str = "sync_counter_issued";

static FLOORS: LazyLock<RwLock<HashMap<String, i64>>> = LazyLock::new(Default::default);
static ISSUED: LazyLock<RwLock<HashMap<String, i64>>> = LazyLock::new(Default::default);

pub(super) fn note_issued(device: &str, counter: i64) {
    if let Ok(mut issued) = ISSUED.write() {
        let entry = issued.entry(device.to_string()).or_insert(0);
        *entry = (*entry).max(counter);
    }
}

fn issued_by(device: &str) -> i64 {
    ISSUED
        .read()
        .map(|issued| issued.get(device).copied().unwrap_or(0))
        .unwrap_or(0)
}

/// Records, in the caller's transaction, the highest counter this device has issued.
pub async fn persist_issued(conn: &mut SqliteConnection) -> Result<(), sqlx::Error> {
    let device: Option<Vec<u8>> =
        sqlx::query_scalar("SELECT device_pub FROM device_identity WHERE id = 1")
            .fetch_optional(&mut *conn)
            .await?;
    match device {
        Some(device) => persist_issued_for(conn, &hex::encode(device)).await,
        None => Ok(()),
    }
}

pub(crate) async fn persist_issued_for(
    conn: &mut SqliteConnection,
    device: &str,
) -> Result<(), sqlx::Error> {
    let issued = issued_by(device);
    if issued == 0 {
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO app_meta (key, value) VALUES ($1, $2)
         ON CONFLICT(key) DO UPDATE SET value =
           CAST(max(CAST(app_meta.value AS INTEGER), CAST(excluded.value AS INTEGER)) AS TEXT)",
    )
    .bind(ISSUED_KEY)
    .bind(issued.to_string())
    .execute(&mut *conn)
    .await?;
    Ok(())
}

#[cfg(test)]
pub(crate) fn forget_in_memory(device: &str) {
    for map in [&FLOORS, &ISSUED] {
        if let Ok(mut values) = map.write() {
            values.remove(device);
        }
    }
}

/// The highest counter `device` may already have issued; its next one is above it.
pub fn floor_for(device: &str) -> i64 {
    FLOORS
        .read()
        .map(|floors| floors.get(device).copied().unwrap_or(0))
        .unwrap_or(0)
}

pub fn raise(device: &str, floor: i64) {
    if let Ok(mut floors) = FLOORS.write() {
        let entry = floors.entry(device.to_string()).or_insert(0);
        *entry = (*entry).max(floor);
    }
}

async fn stored(pool: &SqlitePool) -> Result<i64, String> {
    stored_value(pool, FLOOR_KEY).await
}

async fn stored_value(pool: &SqlitePool, key: &str) -> Result<i64, String> {
    let value: Option<String> = sqlx::query_scalar("SELECT value FROM app_meta WHERE key = $1")
        .bind(key)
        .fetch_optional(pool)
        .await
        .map_err(|e| e.to_string())?
        .flatten();
    Ok(value.and_then(|text| text.parse().ok()).unwrap_or(0))
}

/// Applies the floor a restore left in this library, before anything writes a version.
pub async fn load(pool: &SqlitePool) {
    let Ok(device) = crate::sync::engine::local_device_id(pool).await else {
        return;
    };
    match stored(pool).await {
        Ok(floor) if floor > 0 => raise(device.as_str(), floor),
        Ok(_) => {}
        Err(error) => log::warn!("Couldn't read the sync counter floor: {error}"),
    }
}

/// The floor for a copy replacing `live`: above every counter `device` issued in it.
/// Protected versions keep their vectors sealed: the issued high-water mark covers those, and
/// the restore time in milliseconds is a lower bound for libraries written before it existed.
pub async fn after_restore(
    live: &SqlitePool,
    device: &DeviceId,
    now_ms: i64,
) -> Result<i64, String> {
    let path = format!("$.\"{}\"", device.as_str());
    let plain: Option<i64> = sqlx::query_scalar(
        "SELECT max(json_extract(vector_json, $1)) FROM sync_versions",
    )
    .bind(path)
    .fetch_one(live)
    .await
    .map_err(|e| e.to_string())?;
    Ok(plain
        .unwrap_or(0)
        .max(stored(live).await?)
        .max(stored_value(live, ISSUED_KEY).await?)
        .max(floor_for(device.as_str()))
        .max(issued_by(device.as_str()))
        .max(now_ms))
}

pub async fn store(staged: &SqlitePool, floor: i64) -> Result<(), String> {
    sqlx::query(
        "INSERT INTO app_meta (key, value) VALUES ($1, $2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
    )
    .bind(FLOOR_KEY)
    .bind(floor.to_string())
    .execute(staged)
    .await
    .map_err(|e| e.to_string())?;
    Ok(())
}
