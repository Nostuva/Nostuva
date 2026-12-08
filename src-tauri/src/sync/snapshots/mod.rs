//! A local copy of the library taken before this device first merges with another device.
//!
//! The copy is the database (`VACUUM INTO`). The files it names stay in the live attachment
//! folder, held (`holds`) until the copy expires or is deleted, so a copy costs only its
//! database on every platform. Copies are kept 30 days and restored through the staged
//! restore, which keeps the live attachment folder and sets aside the files only the replaced
//! library used.

pub mod holds;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use sqlx::{Row, SqliteConnection, SqlitePool};

use crate::commands::backup::{schema_version, snapshot_pool};
use crate::migrations;
use crate::sync::devices;
use crate::sync::versions::floor;

pub const KEEP_FOR_MS: i64 = 30 * 24 * 60 * 60 * 1000;
pub const FOLDER: &str = "sync-snapshots";
const DATABASE: &str = "database.sqlite";
/// In a staged restore: apply the database and keep the live attachment folder. It lists the
/// hold keys the restored library needs; the other library files are set aside.
pub const KEEP_ATTACHMENTS: &str = "keep-attachments";
const PARTIAL_SUFFIX: &str = ".partial";
const HEADROOM_BYTES: u64 = 32 * 1024 * 1024;

/// Held while a copy is taken and while old ones are cleaned up, so cleanup never sees a
/// finished folder before its row exists.
static FOLDER_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Readiness {
    Ready,
    NoRoom { needed: u64, available: u64 },
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotEntry {
    pub id: String,
    pub device_name: String,
    pub device_pub_hex: String,
    pub created_at: i64,
    pub expires_at: i64,
    pub database_bytes: i64,
}

/// Where snapshots live: `<local data dir>/sync-snapshots`, beside `attachments`.
#[derive(Debug, Clone)]
pub struct SnapshotPlace {
    pub root: PathBuf,
    pub attachments: PathBuf,
    pub free_space: fn(&Path) -> Option<u64>,
}

impl SnapshotPlace {
    pub fn beside(attachments: &Path) -> Self {
        let local = attachments.parent().unwrap_or(attachments);
        Self {
            root: local.join(FOLDER),
            attachments: attachments.to_path_buf(),
            free_space: available_bytes,
        }
    }

    fn local_dir(&self) -> &Path {
        self.root.parent().unwrap_or(&self.root)
    }
}

pub fn now_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

pub(crate) async fn merge_recorded(pool: &SqlitePool, device_pub: &[u8]) -> Result<bool, String> {
    sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM sync_device_merges WHERE device_pub = $1)")
        .bind(device_pub)
        .fetch_one(pool)
        .await
        .map_err(|e| format!("Couldn't read the sync history: {e}"))
}

async fn record_merge(pool: &SqlitePool, device_pub: &[u8], snapshot: &str) -> Result<(), String> {
    sqlx::query(
        "INSERT INTO sync_device_merges (device_pub, snapshot) VALUES ($1, $2)
         ON CONFLICT(device_pub) DO NOTHING",
    )
    .bind(device_pub)
    .bind(snapshot)
    .execute(pool)
    .await
    .map(|_| ())
    .map_err(|e| format!("Couldn't record the sync history: {e}"))
}

async fn library_is_empty(pool: &SqlitePool) -> Result<bool, String> {
    sqlx::query_scalar(
        "SELECT NOT EXISTS(SELECT 1 FROM memories)
            AND NOT EXISTS(SELECT 1 FROM spaces)
            AND NOT EXISTS(SELECT 1 FROM vault_spaces)",
    )
    .fetch_one(pool)
    .await
    .map_err(|e| e.to_string())
}

async fn database_bytes(pool: &SqlitePool) -> Result<u64, String> {
    let bytes: i64 = sqlx::query_scalar(
        "SELECT (SELECT page_count FROM pragma_page_count) * (SELECT page_size FROM pragma_page_size)",
    )
    .fetch_one(pool)
    .await
    .map_err(|e| e.to_string())?;
    Ok(bytes.max(0) as u64)
}

/// Makes sure a snapshot exists, or is not needed, before the first pull from `device_pub`.
pub async fn before_first_pull(
    pool: &SqlitePool,
    place: &SnapshotPlace,
    device_pub: &[u8; 32],
    device_name: &str,
) -> Result<Readiness, String> {
    if merge_recorded(pool, device_pub).await? {
        return Ok(Readiness::Ready);
    }
    if library_is_empty(pool).await? {
        record_merge(pool, device_pub, "not_needed").await?;
        return Ok(Readiness::Ready);
    }
    fs::create_dir_all(&place.root)
        .map_err(|e| format!("Couldn't prepare the safety copy: {e}"))?;
    let needed = database_bytes(pool).await?.saturating_add(HEADROOM_BYTES);
    if let Some(available) = (place.free_space)(&place.root) {
        if available < needed {
            return Ok(Readiness::NoRoom { needed, available });
        }
    }
    take(pool, place, device_pub, device_name).await?;
    prune(pool, place, now_millis()).await;
    Ok(Readiness::Ready)
}

/// The person chose to sync without a safety copy after "No room for a safety copy".
pub async fn skip(pool: &SqlitePool, device_pub: &[u8]) -> Result<(), String> {
    record_merge(pool, device_pub, "skipped").await
}

async fn referenced_files(snapshot: &mut SqliteConnection) -> Result<Vec<String>, String> {
    let mut paths: Vec<String> = sqlx::query_scalar(
        "SELECT storage_relpath FROM attachments
          WHERE id NOT IN (SELECT attachment_id FROM held_attachments)
         UNION SELECT storage_relpath FROM attachment_thumbs",
    )
    .fetch_all(&mut *snapshot)
    .await
    .map_err(|e| e.to_string())?;
    let objects: Vec<String> = sqlx::query_scalar("SELECT object_id FROM vault_objects")
        .fetch_all(&mut *snapshot)
        .await
        .map_err(|e| e.to_string())?;
    for object in objects {
        paths.push(crate::vault_files::object_relpath(&object)?);
    }
    // The other side of an open conflict keeps its files with no attachment row.
    let conflicted = crate::sync::exchange::open_conflict_files(&mut *snapshot)
        .await
        .map_err(|e| e.to_string())?;
    paths.extend(conflicted);
    Ok(paths)
}

fn safe_relpath(path: &str) -> Option<&Path> {
    let relative = Path::new(path);
    relative
        .components()
        .all(|part| matches!(part, std::path::Component::Normal(_)))
        .then_some(relative)
}

fn missing_files(attachments: &Path, paths: &[String]) -> usize {
    paths
        .iter()
        .filter(|path| safe_relpath(path).is_none_or(|relative| !attachments.join(relative).is_file()))
        .count()
}

/// Holds what the live library names, in one write transaction, so no cleanup can remove a
/// file between now and the copy.
async fn hold_live_files(pool: &SqlitePool, id: &str) -> Result<(), String> {
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|e| e.to_string())?;
    let files = referenced_files(&mut tx).await?;
    holds::record(&mut tx, id, &files)
        .await
        .map_err(|e| e.to_string())?;
    tx.commit().await.map_err(|e| e.to_string())
}

async fn take(
    pool: &SqlitePool,
    place: &SnapshotPlace,
    device_pub: &[u8; 32],
    device_name: &str,
) -> Result<(), String> {
    let _folder = FOLDER_LOCK.lock().await;
    remove_interrupted_copies(place);
    forget_unclaimed_holds(pool).await;
    let id = uuid::Uuid::new_v4().simple().to_string();
    let partial = place.root.join(format!("{id}{PARTIAL_SUFFIX}"));
    fs::create_dir_all(&partial).map_err(|e| e.to_string())?;
    let outcome = async {
        hold_live_files(pool, &id).await?;
        let database = partial.join(DATABASE);
        sqlx::query("VACUUM INTO ?")
            .bind(database.to_string_lossy().as_ref())
            .execute(pool)
            .await
            .map_err(|e| format!("Couldn't copy the library: {e}"))?;
        let copy = snapshot_pool(&database).await?;
        let files = match copy.acquire().await {
            Ok(mut conn) => referenced_files(&mut conn).await,
            Err(error) => Err(error.to_string()),
        };
        copy.close().await;
        let files = files?;
        let missing = missing_files(&place.attachments, &files);
        if missing > 0 {
            log::warn!("Safety copy: {missing} files were already missing from the library");
        }
        let bytes = fs::metadata(&database).map_err(|e| e.to_string())?.len();
        let finished = place.root.join(&id);
        fs::rename(&partial, &finished).map_err(|e| e.to_string())?;
        let relpath = format!("{FOLDER}/{id}");
        let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
        sqlx::query(
            "INSERT INTO sync_snapshots (id, device_pub, device_name, relpath, database_bytes, created_at)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(&id)
        .bind(&device_pub[..])
        .bind(device_name)
        .bind(&relpath)
        .bind(bytes as i64)
        .bind(now_millis())
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
        holds::record(&mut tx, &id, &files)
            .await
            .map_err(|e| e.to_string())?;
        sqlx::query(
            "INSERT INTO sync_device_merges (device_pub, snapshot) VALUES ($1, 'taken')
             ON CONFLICT(device_pub) DO NOTHING",
        )
        .bind(&device_pub[..])
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
        tx.commit().await.map_err(|e| e.to_string())?;
        log::info!("Took a safety copy before the first sync with a new device");
        Ok::<(), String>(())
    }
    .await;
    if outcome.is_err() {
        let _ = fs::remove_dir_all(&partial);
        let _ = fs::remove_dir_all(place.root.join(&id));
        let _ = sqlx::query("DELETE FROM sync_snapshot_files WHERE snapshot_id = $1")
            .bind(&id)
            .execute(pool)
            .await;
    }
    outcome
}

/// Only the device that just joined reviews duplicates; the others receive its merges.
const DUPLICATE_REVIEW_DUE: &str = "duplicate_review_due";

/// Called when this device joins an account, by code or by phrase.
pub async fn expect_duplicate_review(pool: &SqlitePool) -> Result<(), String> {
    crate::app_meta::write_meta(pool, DUPLICATE_REVIEW_DUE, "1").await
}

/// A device that adds another is not the newcomer, whatever a "Set up anyway" left behind.
pub async fn inviting(pool: &SqlitePool) -> Result<(), String> {
    sqlx::query("DELETE FROM app_meta WHERE key = $1")
        .bind(DUPLICATE_REVIEW_DUE)
        .execute(pool)
        .await
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Records the end of the first complete pull from a device. Returns true the first time.
/// On a device that just joined, that first merge opens the duplicate review.
pub async fn note_merged(pool: &SqlitePool, device_pub: &[u8]) -> Result<bool, String> {
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    let changed = sqlx::query(
        "UPDATE sync_device_merges
            SET merged_at = $2,
                review_state = CASE WHEN snapshot <> 'before_update'
                                     AND EXISTS (SELECT 1 FROM app_meta WHERE key = $3)
                                    THEN 'pending' ELSE review_state END
          WHERE device_pub = $1 AND merged_at IS NULL",
    )
    .bind(device_pub)
    .bind(now_millis())
    .bind(DUPLICATE_REVIEW_DUE)
    .execute(&mut *tx)
    .await
    .map_err(|e| e.to_string())?
    .rows_affected();
    if changed > 0 {
        sqlx::query("DELETE FROM app_meta WHERE key = $1")
            .bind(DUPLICATE_REVIEW_DUE)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
    }
    tx.commit().await.map_err(|e| e.to_string())?;
    Ok(changed > 0)
}

pub async fn list(pool: &SqlitePool) -> Result<Vec<SnapshotEntry>, String> {
    let rows = sqlx::query(
        "SELECT s.id, COALESCE(d.device_name, s.device_name) AS device_name, s.device_pub,
                s.created_at, s.database_bytes
           FROM sync_snapshots s
           LEFT JOIN account_devices d ON d.device_pub = s.device_pub
          ORDER BY s.created_at DESC",
    )
    .fetch_all(pool)
    .await
    .map_err(|e| e.to_string())?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let created_at: i64 = row.get("created_at");
            SnapshotEntry {
                id: row.get("id"),
                device_name: row.get("device_name"),
                device_pub_hex: hex::encode(row.get::<Vec<u8>, _>("device_pub")),
                created_at,
                expires_at: created_at + KEEP_FOR_MS,
                database_bytes: row.get("database_bytes"),
            }
        })
        .collect())
}

/// Only `take` runs this, under the folder lock: no other copy can be in progress.
fn remove_interrupted_copies(place: &SnapshotPlace) {
    let Ok(entries) = fs::read_dir(&place.root) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_name().to_string_lossy().ends_with(PARTIAL_SUFFIX) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

/// Only `take` runs this, under the folder lock: holds whose copy never got its row.
async fn forget_unclaimed_holds(pool: &SqlitePool) {
    if let Err(error) = sqlx::query(
        "DELETE FROM sync_snapshot_files WHERE snapshot_id NOT IN (SELECT id FROM sync_snapshots)",
    )
    .execute(pool)
    .await
    {
        log::warn!("Couldn't forget an interrupted safety copy's files: {error}");
    }
}

/// Deletes a copy's folder, then releases its files.
async fn forget(pool: &SqlitePool, place: &SnapshotPlace, id: &str, relpath: &str) -> Result<(), String> {
    if let Some(relative) = safe_relpath(relpath) {
        let folder = place.local_dir().join(relative);
        if folder.exists() {
            fs::remove_dir_all(&folder).map_err(|e| format!("Couldn't delete a safety copy: {e}"))?;
        }
    }
    let removed = holds::release(pool, &place.attachments, id).await?;
    if removed > 0 {
        log::info!("A safety copy ended: {removed} files nothing else used were removed");
    }
    Ok(())
}

/// Removes snapshots older than 30 days, and any finished folder no row names.
pub async fn prune(pool: &SqlitePool, place: &SnapshotPlace, now: i64) {
    let _folder = FOLDER_LOCK.lock().await;
    let expired: Vec<(String, String)> =
        match sqlx::query_as("SELECT id, relpath FROM sync_snapshots WHERE created_at <= $1")
            .bind(now - KEEP_FOR_MS)
            .fetch_all(pool)
            .await
        {
            Ok(rows) => rows,
            Err(error) => {
                log::warn!("Couldn't read the safety copies: {error}");
                return;
            }
        };
    for (id, relpath) in expired {
        if let Err(error) = forget(pool, place, &id, &relpath).await {
            log::warn!("Couldn't forget an expired safety copy: {error}");
        }
    }
    let known: Vec<String> = sqlx::query_scalar("SELECT id FROM sync_snapshots")
        .fetch_all(pool)
        .await
        .unwrap_or_default();
    let Ok(entries) = fs::read_dir(&place.root) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !known.contains(&name) && !name.ends_with(PARTIAL_SUFFIX) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

/// Deletes every safety copy and the plain files only they kept, for someone who protects a
/// space the copies hold in plain text.
pub async fn delete_all(pool: &SqlitePool, place: &SnapshotPlace) -> Result<usize, String> {
    let _folder = FOLDER_LOCK.lock().await;
    let rows: Vec<(String, String)> = sqlx::query_as("SELECT id, relpath FROM sync_snapshots")
        .fetch_all(pool)
        .await
        .map_err(|e| e.to_string())?;
    for (id, relpath) in &rows {
        forget(pool, place, id, relpath).await?;
    }
    Ok(rows.len())
}

async fn snapshot_row(pool: &SqlitePool, id: &str) -> Result<(Vec<u8>, String), String> {
    sqlx::query_as("SELECT device_pub, relpath FROM sync_snapshots WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "That safety copy is gone.".to_string())
}

/// Copies the snapshot's database into a staging folder under `staging_parent`, marked to keep
/// the live attachment folder, which still has every file the copy holds. Sync is off in it.
pub async fn prepare_restore(
    pool: &SqlitePool,
    place: &SnapshotPlace,
    id: &str,
    staging_parent: &Path,
    remove_device: bool,
) -> Result<tempfile::TempDir, String> {
    let (device_pub, relpath) = snapshot_row(pool, id).await?;
    let source = safe_relpath(&relpath)
        .map(|relative| place.local_dir().join(relative))
        .ok_or("The safety copy has an unsafe path.")?;
    if !source.join(DATABASE).is_file() {
        return Err("The safety copy's files are missing.".to_string());
    }
    fs::create_dir_all(staging_parent).map_err(|e| e.to_string())?;
    let staged = tempfile::tempdir_in(staging_parent).map_err(|e| e.to_string())?;
    let database = staged.path().join(DATABASE);
    fs::copy(source.join(DATABASE), &database).map_err(|e| e.to_string())?;
    let copy = snapshot_pool(&database).await?;
    let version = schema_version(&copy).await?;
    if version > migrations::LATEST_VERSION {
        return Err("This safety copy was made by a newer version of Nostuva.".to_string());
    }
    migrations::sqlx_migrator(migrations::REGISTRY)
        .run(&copy)
        .await
        .map_err(|e| format!("The safety copy doesn't match this app: {e}"))?;
    let missing = missing_files(&place.attachments, &holds::relpaths_of(pool, id).await?);
    if missing > 0 {
        log::warn!("Restoring a safety copy: {missing} of its files are missing from the library");
    }
    crate::sync::preferences::set_enabled(&copy, false).await?;
    // A copy taken mid phrase join would reopen the search with sync off.
    sqlx::query("DELETE FROM app_meta WHERE key = $1")
        .bind(crate::identity::PHRASE_JOIN_PENDING)
        .execute(&copy)
        .await
        .map_err(|e| e.to_string())?;
    carry_snapshot_list(pool, &copy).await?;
    let needed = needed_keys(&copy).await?;
    fs::write(
        staged.path().join(KEEP_ATTACHMENTS),
        serde_json::to_vec(&needed).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    if let Ok(device) = crate::sync::engine::local_device_id(pool).await {
        let floor = floor::after_restore(pool, &device, now_millis()).await?;
        floor::store(&copy, floor).await?;
    }
    if remove_device {
        carry_device_profile(pool, &copy, &device_pub).await?;
        remove_in(&copy, &device_pub).await?;
    }
    copy.close().await;
    Ok(staged)
}

/// The files a restored library uses or its copies hold, by hold key.
async fn needed_keys(restored: &SqlitePool) -> Result<BTreeSet<String>, String> {
    let mut conn = restored.acquire().await.map_err(|e| e.to_string())?;
    let mut keys: BTreeSet<String> = referenced_files(&mut conn)
        .await?
        .iter()
        .filter_map(|path| holds::file_key(path))
        .collect();
    let more: Vec<String> = sqlx::query_scalar(
        "SELECT content_hash FROM attachments UNION SELECT file_key FROM sync_snapshot_files",
    )
    .fetch_all(&mut *conn)
    .await
    .map_err(|e| e.to_string())?;
    keys.extend(more);
    Ok(keys)
}

pub(crate) async fn carry_snapshot_list(live: &SqlitePool, staged: &SqlitePool) -> Result<(), String> {
    let rows: Vec<(String, Vec<u8>, String, String, i64, i64)> = sqlx::query_as(
        "SELECT s.id, s.device_pub, COALESCE(d.device_name, s.device_name), s.relpath,
                s.database_bytes, s.created_at
           FROM sync_snapshots s LEFT JOIN account_devices d ON d.device_pub = s.device_pub",
    )
    .fetch_all(live)
    .await
    .map_err(|e| e.to_string())?;
    let mut tx = staged.begin().await.map_err(|e| e.to_string())?;
    sqlx::query("DELETE FROM sync_snapshots")
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    let held: Vec<(String, String, String)> =
        sqlx::query_as("SELECT snapshot_id, file_key, relpath FROM sync_snapshot_files")
            .fetch_all(live)
            .await
            .map_err(|e| e.to_string())?;
    sqlx::query("DELETE FROM sync_snapshot_files")
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    for (snapshot_id, key, relpath) in held {
        sqlx::query(
            "INSERT INTO sync_snapshot_files (snapshot_id, file_key, relpath) VALUES ($1, $2, $3)",
        )
        .bind(snapshot_id)
        .bind(key)
        .bind(relpath)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    }
    for (id, device_pub, name, relpath, bytes, created_at) in rows {
        sqlx::query(
            "INSERT INTO sync_snapshots (id, device_pub, device_name, relpath, database_bytes, created_at)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(id)
        .bind(device_pub)
        .bind(name)
        .bind(relpath)
        .bind(bytes)
        .bind(created_at)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    }
    tx.commit().await.map_err(|e| e.to_string())
}

/// A copy taken right after a device authenticated may predate its name.
async fn carry_device_profile(
    live: &SqlitePool,
    staged: &SqlitePool,
    device_pub: &[u8],
) -> Result<(), String> {
    let profile: Option<(String, String)> = sqlx::query_as(
        "SELECT device_name, device_platform FROM account_devices WHERE device_pub = $1",
    )
    .bind(device_pub)
    .fetch_optional(live)
    .await
    .map_err(|e| e.to_string())?;
    if let Some((name, platform)) = profile {
        sqlx::query(
            "UPDATE account_devices SET device_name = $2, device_platform = $3 WHERE device_pub = $1",
        )
        .bind(device_pub)
        .bind(name)
        .bind(platform)
        .execute(staged)
        .await
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

async fn remove_in(staged: &SqlitePool, device_pub: &[u8]) -> Result<(), String> {
    let index: Option<i64> =
        sqlx::query_scalar("SELECT device_index FROM account_devices WHERE device_pub = $1")
            .bind(device_pub)
            .fetch_optional(staged)
            .await
            .map_err(|e| e.to_string())?;
    match index {
        Some(index) => devices::remove_remote_device(staged, index as u32)
            .await
            .map(|_| ()),
        None => devices::remember_removed(staged, device_pub).await,
    }
}

#[cfg(unix)]
#[allow(clippy::unnecessary_cast)]
fn available_bytes(path: &Path) -> Option<u64> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    let c_path = CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut stats = std::mem::MaybeUninit::<libc::statvfs>::zeroed();
    let status = unsafe { libc::statvfs(c_path.as_ptr(), stats.as_mut_ptr()) };
    if status != 0 {
        return None;
    }
    let stats = unsafe { stats.assume_init() };
    Some((stats.f_bavail as u64).saturating_mul(stats.f_frsize as u64))
}

#[cfg(not(unix))]
fn available_bytes(_path: &Path) -> Option<u64> {
    None
}
