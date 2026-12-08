mod archive;
pub(crate) mod crypto;
mod progress;
pub mod restore;
#[cfg(test)]
mod roundtrip_tests;
#[cfg(test)]
mod tests;

use crate::{db, migrations};
pub use progress::ExportControl;
use progress::{Counting, EventReport, Report, Silent, Stage};
use sha2::{Digest, Sha256};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{Row, SqlitePool};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_fs::{FsExt, OpenOptions};

#[tauri::command]
pub fn has_pending_restore(app: AppHandle) -> Result<bool, String> {
    restore::pending_exists(&app)
}

pub(crate) async fn snapshot_pool(path: &Path) -> Result<SqlitePool, String> {
    SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(SqliteConnectOptions::new().filename(path))
        .await
        .map_err(|e| format!("Could not open snapshot: {e}"))
}

pub(crate) async fn schema_version(pool: &SqlitePool) -> Result<i64, String> {
    sqlx::query_scalar("SELECT COALESCE(MAX(version), 0) FROM _sqlx_migrations WHERE success = 1")
        .fetch_one(pool)
        .await
        .map_err(|e| format!("Could not read database migration history: {e}"))
}

async fn validate_integrity(pool: &SqlitePool) -> Result<(), String> {
    let status: String = sqlx::query_scalar("PRAGMA quick_check")
        .fetch_one(pool)
        .await
        .map_err(|e| e.to_string())?;
    if status != "ok" {
        return Err(format!("Database integrity check failed: {status}"));
    }
    if sqlx::query("PRAGMA foreign_key_check")
        .fetch_optional(pool)
        .await
        .map_err(|e| e.to_string())?
        .is_some()
    {
        return Err("Database has broken relationships".to_string());
    }
    Ok(())
}

async fn validate_database(pool: &SqlitePool) -> Result<i64, String> {
    validate_integrity(pool).await?;
    let version = schema_version(pool).await?;
    if version != migrations::LATEST_VERSION {
        return Err(format!("Unsupported database schema version: {version}"));
    }
    Ok(version)
}

async fn scrub_device_state(pool: &SqlitePool) -> Result<(), String> {
    for table in [
        "account_devices",
        "device_identity",
        "first_sync_backup",
        "sync_snapshot_files",
        "sync_snapshots",
        "sync_device_merges",
        "link_capture_jobs",
        "link_creation_receipts",
        "automatic_space_matches",
        "automatic_space_pending_receives",
        "automatic_space_memory_queue",
        "automatic_space_query_queue",
    ] {
        let exists: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?",
        )
        .bind(table)
        .fetch_one(pool)
        .await
        .map_err(|e| e.to_string())?;
        if exists != 0 {
            sqlx::query(&format!("DELETE FROM {table}"))
                .execute(pool)
                .await
                .map_err(|e| e.to_string())?;
        }
    }
    sqlx::query("DELETE FROM app_meta WHERE key IN ($1, $2, $3, $4)")
        .bind(crate::sync::transport::persisted::PEER_ADDRESSES_KEY)
        .bind(crate::sync::transport::persisted::LISTEN_PORT_KEY)
        .bind(crate::identity::PHRASE_JOIN_PENDING)
        .bind(crate::sync::devices::INVITER_KEY)
        .execute(pool)
        .await
        .map_err(|e| e.to_string())?;
    let stored: Option<String> =
        sqlx::query_scalar("SELECT value FROM app_meta WHERE key = 'enrichment_settings'")
            .fetch_optional(pool)
            .await
            .map_err(|e| e.to_string())?
            .flatten();
    if let Some(value) = stored {
        let mut settings: serde_json::Value = serde_json::from_str(&value)
            .map_err(|e| format!("Cannot safely remove stored API keys: {e}"))?;
        if let Some(config) = settings
            .get_mut("cloud_ai")
            .and_then(|v| v.as_object_mut())
        {
            config.remove("api_key");
        }
        sqlx::query("UPDATE app_meta SET value = ? WHERE key = 'enrichment_settings'")
            .bind(serde_json::to_string(&settings).map_err(|e| e.to_string())?)
            .execute(pool)
            .await
            .map_err(|e| e.to_string())?;
    }
    let has_clock: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name = 'automatic_space_library_clock')",
    )
    .fetch_one(pool)
    .await
    .map_err(|error| error.to_string())?;
    if has_clock {
        sqlx::query("UPDATE automatic_space_library_clock SET revision = 0")
            .execute(pool)
            .await
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
pub(crate) async fn attachment_paths(
    pool: &SqlitePool,
    root: &Path,
) -> Result<Vec<String>, String> {
    attachment_paths_reporting(pool, root, &Silent, Stage::Checking).await
}

async fn attachment_paths_reporting(
    pool: &SqlitePool,
    root: &Path,
    report: &dyn Report,
    stage: Stage,
) -> Result<Vec<String>, String> {
    let rows = sqlx::query(
        "SELECT id, storage_relpath, content_hash, byte_size FROM attachments
          WHERE id NOT IN (SELECT attachment_id FROM held_attachments)",
    )
    .fetch_all(pool)
    .await
    .map_err(|e| e.to_string())?;
    let total: u64 = rows
        .iter()
        .map(|row| row.get::<i64, _>("byte_size").max(0) as u64)
        .sum();
    let mut done = 0u64;
    report.report(stage, done, total)?;
    let mut paths = Vec::new();
    for row in rows {
        let id: String = row.get("id");
        let path: String = row.get("storage_relpath");
        archive::safe_relpath(&path)?;
        let expected: String = row.get("content_hash");
        let mut file = File::open(root.join(&path))
            .map_err(|e| format!("Attachment {id} is missing or unreadable: {e}"))?;
        let mut hash = Sha256::new();
        let mut buffer = [0u8; 64 * 1024];
        loop {
            let count = file.read(&mut buffer).map_err(|e| e.to_string())?;
            if count == 0 {
                break;
            }
            hash.update(&buffer[..count]);
            done += count as u64;
            report.report(stage, done, total.max(done))?;
        }
        if hex::encode(hash.finalize()) != expected {
            return Err(format!("Attachment {id} changed or failed its checksum"));
        }
        paths.push(path);
    }
    let thumbs: Vec<String> = sqlx::query_scalar("SELECT storage_relpath FROM attachment_thumbs")
        .fetch_all(pool)
        .await
        .map_err(|e| e.to_string())?;
    for path in thumbs {
        archive::safe_relpath(&path)?;
        if !root.join(&path).is_file() {
            return Err(format!("Thumbnail is missing: {path}"));
        }
        paths.push(path);
    }
    paths.extend(vault_object_paths(pool, root).await?);
    Ok(paths)
}

async fn vault_object_paths(pool: &SqlitePool, root: &Path) -> Result<Vec<String>, String> {
    let has_vault: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'vault_objects'",
    )
    .fetch_one(pool)
    .await
    .map_err(|e| e.to_string())?;
    if has_vault == 0 {
        return Ok(Vec::new());
    }
    let rows =
        sqlx::query("SELECT object_id, ciphertext_len, ciphertext_sha256 FROM vault_objects")
            .fetch_all(pool)
            .await
            .map_err(|e| e.to_string())?;
    let mut paths = Vec::with_capacity(rows.len());
    for row in rows {
        let object_id: String = row.get("object_id");
        let path = crate::vault_files::object_relpath(&object_id)?;
        archive::safe_relpath(&path)?;
        let expected_len: i64 = row.get("ciphertext_len");
        let expected_sha: String = row.get("ciphertext_sha256");
        let file = File::open(root.join(&path))
            .map_err(|e| format!("Sealed object {object_id} is missing or unreadable: {e}"))?;
        let (length, sha) = fingerprint(file)?;
        if length as i64 != expected_len || sha != expected_sha {
            return Err(format!(
                "Sealed object {object_id} changed or failed its checksum"
            ));
        }
        paths.push(path);
    }
    Ok(paths)
}

async fn check_imported_files(
    pool: &SqlitePool,
    root: &Path,
    manifest: &archive::Manifest,
) -> Result<(), String> {
    check_imported_files_reporting(pool, root, manifest, &Silent, Stage::Matching).await
}

async fn check_imported_files_reporting(
    pool: &SqlitePool,
    root: &Path,
    manifest: &archive::Manifest,
    report: &dyn Report,
    stage: Stage,
) -> Result<(), String> {
    let expected: HashSet<String> = attachment_paths_reporting(pool, root, report, stage)
        .await?
        .into_iter()
        .collect();
    let actual: HashSet<String> = manifest
        .files
        .iter()
        .filter_map(|file| file.name.strip_prefix("attachments/").map(str::to_string))
        .collect();
    if expected != actual {
        return Err("Archive attachments do not match the database".to_string());
    }
    Ok(())
}

pub(crate) async fn choose_save(
    app: &AppHandle,
    encrypted: bool,
) -> Result<Option<tauri_plugin_dialog::FilePath>, String> {
    let (send, receive) = tokio::sync::oneshot::channel();
    let extension = if encrypted { "nostuva" } else { "zip" };
    crate::commands::dialog_owner::owned_by_main_window(
        app,
        app.dialog()
            .file()
            .set_file_name(format!("nostuva-backup.{extension}")),
    )
    .save_file(move |result| {
        let _ = send.send(result);
    });
    receive.await.map_err(|e| e.to_string())
}

async fn choose_open(app: &AppHandle) -> Result<Option<tauri_plugin_dialog::FilePath>, String> {
    let (send, receive) = tokio::sync::oneshot::channel();
    crate::commands::dialog_owner::owned_by_main_window(app, app.dialog().file()).pick_file(
        move |result| {
            let _ = send.send(result);
        },
    );
    receive.await.map_err(|e| e.to_string())
}

pub(crate) fn private_workdir(app: &AppHandle) -> Result<tempfile::TempDir, String> {
    let cache = app.path().app_cache_dir().map_err(|e| e.to_string())?;
    fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
    tempfile::tempdir_in(cache).map_err(|e| e.to_string())
}

pub(crate) fn fingerprint(mut source: impl Read) -> Result<(u64, String), String> {
    let mut hash = Sha256::new();
    let mut total = 0u64;
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let count = source.read(&mut buffer).map_err(|e| e.to_string())?;
        if count == 0 {
            break;
        }
        total += count as u64;
        hash.update(&buffer[..count]);
    }
    Ok((total, hex::encode(hash.finalize())))
}

#[cfg(test)]
pub(crate) async fn build_archive(
    pool: &SqlitePool,
    attachments: &Path,
    work: &Path,
    password: Option<String>,
) -> Result<PathBuf, String> {
    build_archive_reporting(pool, attachments, work, password, Arc::new(Silent)).await
}

async fn build_archive_reporting(
    pool: &SqlitePool,
    attachments: &Path,
    work: &Path,
    password: Option<String>,
    report: Arc<dyn Report>,
) -> Result<PathBuf, String> {
    let original = work.join("original.sqlite");
    let clean = work.join("database.sqlite");
    report.report(Stage::Snapshot, 0, 0)?;
    sqlx::query("VACUUM INTO ?")
        .bind(original.to_string_lossy().as_ref())
        .execute(pool)
        .await
        .map_err(|e| format!("Could not snapshot database: {e}"))?;
    let staged = snapshot_pool(&original).await?;
    validate_database(&staged).await?;
    scrub_device_state(&staged).await?;
    report.report(Stage::Snapshot, 0, 0)?;
    sqlx::query("VACUUM INTO ?")
        .bind(clean.to_string_lossy().as_ref())
        .execute(&staged)
        .await
        .map_err(|e| format!("Could not finalize sanitized snapshot: {e}"))?;
    staged.close().await;
    fs::remove_file(&original).map_err(|e| e.to_string())?;
    let snapshot = snapshot_pool(&clean).await?;
    let version = validate_database(&snapshot).await?;
    let paths =
        attachment_paths_reporting(&snapshot, attachments, report.as_ref(), Stage::Checking)
            .await?;
    snapshot.close().await;
    let zipped = work.join("archive.zip");
    let zip_target = zipped.clone();
    let attachments_owned = attachments.to_path_buf();
    let pack_report = report.clone();
    tokio::task::spawn_blocking(move || {
        archive::create_reporting(
            &clean,
            &attachments_owned,
            &paths,
            version,
            &zip_target,
            pack_report.as_ref(),
        )
    })
    .await
    .map_err(|e| e.to_string())??;
    let verified = tempfile::tempdir_in(work).map_err(|e| e.to_string())?;
    let zip_for_check = zipped.clone();
    let extracted_path = verified.path().to_path_buf();
    let verify_report = report.clone();
    let manifest = tokio::task::spawn_blocking(move || {
        archive::extract_reporting(&zip_for_check, &extracted_path, verify_report.as_ref())
    })
    .await
    .map_err(|e| e.to_string())??;
    let verified_db = snapshot_pool(&verified.path().join("database.sqlite")).await?;
    check_imported_files_reporting(
        &verified_db,
        &verified.path().join("attachments"),
        &manifest,
        report.as_ref(),
        Stage::Matching,
    )
    .await?;
    verified_db.close().await;
    drop(verified);
    match password.filter(|p| !p.is_empty()) {
        Some(secret) => {
            let path = work.join("archive.nostuva");
            let output = File::create(&path).map_err(|e| e.to_string())?;
            let source = File::open(&zipped).map_err(|e| e.to_string())?;
            let total = source.metadata().map_err(|e| e.to_string())?.len();
            report.report(Stage::Encrypting, 0, total)?;
            let counted = Counting::new(source, report.clone(), Stage::Encrypting, total);
            let started = std::time::Instant::now();
            tokio::task::spawn_blocking(move || crypto::encrypt(counted, output, &secret))
                .await
                .map_err(|e| e.to_string())??;
            log::info!(
                "backup stage encrypting took {} ms",
                started.elapsed().as_millis()
            );
            Ok(path)
        }
        None => Ok(zipped),
    }
}

const BACKUP_FROM_NEWER_APP: &str =
    "This backup was made by a newer version of Nostuva. Update the app, then restore it.";
const BACKUP_FROM_UNKNOWN_APP: &str = "This backup was created by a different app version.";

fn check_restorable_version(version: i64, too_old: &str) -> Result<(), String> {
    if version > migrations::LATEST_VERSION {
        Err(BACKUP_FROM_NEWER_APP.to_string())
    } else if version < migrations::OLDEST_VERSION {
        Err(too_old.to_string())
    } else {
        Ok(())
    }
}

pub(crate) async fn open_archive(
    raw: &Path,
    password: Option<String>,
    work: &Path,
    staging_parent: &Path,
    live: Option<&SqlitePool>,
) -> Result<tempfile::TempDir, String> {
    let mut header = [0u8; 8];
    File::open(raw)
        .map_err(|e| e.to_string())?
        .read_exact(&mut header)
        .map_err(|e| e.to_string())?;
    let encrypted = crypto::is_encrypted(&header);
    let zip_path = if encrypted {
        let pass = password
            .filter(|p| !p.is_empty())
            .ok_or("Archive password is required")?;
        let path = work.join("decrypted.zip");
        let output = File::create(&path).map_err(|e| e.to_string())?;
        let source = File::open(raw).map_err(|e| e.to_string())?;
        tokio::task::spawn_blocking(move || crypto::decrypt(source, output, &pass))
            .await
            .map_err(|e| e.to_string())??;
        path
    } else {
        raw.to_path_buf()
    };
    fs::create_dir_all(staging_parent).map_err(|e| e.to_string())?;
    let extracted = tempfile::tempdir_in(staging_parent).map_err(|e| e.to_string())?;
    let destination = extracted.path().to_path_buf();
    let manifest = tokio::task::spawn_blocking(move || archive::extract(&zip_path, &destination))
        .await
        .map_err(|e| e.to_string())??;
    check_restorable_version(manifest.schema_version, BACKUP_FROM_UNKNOWN_APP)?;
    let database = extracted.path().join("database.sqlite");
    let snapshot = snapshot_pool(&database).await?;
    validate_integrity(&snapshot).await?;
    let actual = schema_version(&snapshot).await?;
    check_restorable_version(
        actual,
        &format!("Unsupported database schema version: {actual}"),
    )?;
    if actual != manifest.schema_version {
        return Err("The backup's manifest does not match its database.".to_string());
    }
    migrations::sqlx_migrator(migrations::REGISTRY)
        .run(&snapshot)
        .await
        .map_err(|error| format!("Backup migration history does not match this app: {error}"))?;
    validate_database(&snapshot).await?;
    check_imported_files(&snapshot, &extracted.path().join("attachments"), &manifest).await?;
    // Safety copies stay recovery points for this device whatever library it restores.
    if let Some(live) = live {
        crate::sync::snapshots::carry_snapshot_list(live, &snapshot).await?;
        let held = crate::sync::snapshots::holds::all_relpaths(live).await?;
        let list = serde_json::to_vec(&held).map_err(|e| e.to_string())?;
        std::fs::write(extracted.path().join(restore::CARRY_FILES), list)
            .map_err(|e| e.to_string())?;
    }
    snapshot.close().await;
    Ok(extracted)
}

pub const PROTECTED_SPACES_NEED_PASSWORD: &str =
    "You have protected spaces. Enter a backup password to export them.";

async fn has_protected_spaces(pool: &SqlitePool) -> Result<bool, String> {
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM vault_spaces")
        .fetch_one(pool)
        .await
        .map_err(|e| e.to_string())?;
    Ok(count > 0)
}

#[tauri::command]
pub async fn export_needs_password(app: AppHandle) -> Result<bool, String> {
    has_protected_spaces(&db::get_pool(&app)?).await
}

#[tauri::command]
pub fn cancel_export(control: tauri::State<'_, Arc<ExportControl>>) {
    control.request_cancel();
}

#[tauri::command]
pub async fn export_archive(
    app: AppHandle,
    control: tauri::State<'_, Arc<ExportControl>>,
    password: Option<String>,
) -> Result<bool, String> {
    if restore::pending_exists(&app)? {
        return Err("Finish the pending restore before exporting".to_string());
    }
    let pool = db::get_pool(&app)?;
    let encrypted = password.as_deref().is_some_and(|value| !value.is_empty());
    let started = std::time::Instant::now();
    let protected = has_protected_spaces(&pool).await?;
    log::info!(
        "backup waited {} ms for the database",
        started.elapsed().as_millis()
    );
    if !encrypted && protected {
        return Err(PROTECTED_SPACES_NEED_PASSWORD.to_string());
    }
    let control = control.inner().clone();
    control.begin()?;
    let outcome = export_prepared(&app, &pool, &control, password, encrypted).await;
    control.finish();
    match outcome {
        Err(message) if message == progress::CANCELLED => Ok(false),
        other => other,
    }
}

async fn export_prepared(
    app: &AppHandle,
    pool: &SqlitePool,
    control: &Arc<ExportControl>,
    password: Option<String>,
    encrypted: bool,
) -> Result<bool, String> {
    let attachments = db::get_attachments_dir(app)?;
    let work = private_workdir(app)?;
    let report: Arc<dyn Report> = Arc::new(EventReport::new(app.clone(), control.clone(), true));
    let prepared =
        build_archive_reporting(pool, &attachments, work.path(), password, report).await?;
    let selected = match choose_save(app, encrypted).await? {
        Some(path) => path,
        None => return Ok(false),
    };
    let expected = fingerprint(File::open(&prepared).map_err(|e| e.to_string())?)?;
    let total = expected.0;
    let saving: Arc<dyn Report> = Arc::new(EventReport::new(app.clone(), control.clone(), false));
    saving.report(Stage::Saving, 0, total * 2)?;
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    let mut output = app
        .fs()
        .open(selected.clone(), options)
        .map_err(|e| format!("Could not create archive destination: {e}"))?;
    let mut source = Counting::new(
        File::open(&prepared).map_err(|e| e.to_string())?,
        saving.clone(),
        Stage::Saving,
        total * 2,
    );
    std::io::copy(&mut source, &mut output).map_err(|e| format!("Could not write backup: {e}"))?;
    output.flush().map_err(|e| e.to_string())?;
    drop(output);
    let mut options = OpenOptions::new();
    options.read(true);
    let saved = app
        .fs()
        .open(selected, options)
        .map_err(|e| format!("Could not verify saved backup: {e}"))?;
    let readback = Counting::offset(saved, saving, Stage::Saving, total, total * 2);
    if fingerprint(readback)? != expected {
        return Err("Saved backup does not match the verified archive".to_string());
    }
    log::info!("Portable backup exported");
    Ok(true)
}

#[tauri::command]
pub async fn import_archive(app: AppHandle, password: Option<String>) -> Result<bool, String> {
    if restore::pending_exists(&app)? {
        return Err("A restore is already pending; close and reopen the app".to_string());
    }
    let selected = match choose_open(&app).await? {
        Some(path) => path,
        None => return Ok(false),
    };
    let work = private_workdir(&app)?;
    let raw = work.path().join("selected.archive");
    let mut options = OpenOptions::new();
    options.read(true);
    let mut input = app
        .fs()
        .open(selected, options)
        .map_err(|e| format!("Could not read selected archive: {e}"))?;
    let mut copied = File::create(&raw).map_err(|e| e.to_string())?;
    std::io::copy(&mut input, &mut copied).map_err(|e| e.to_string())?;
    drop(copied);
    let config = app.path().app_config_dir().map_err(|e| e.to_string())?;
    let live = crate::db::get_pool(&app)?;
    let extracted = open_archive(&raw, password, work.path(), &config, Some(&live)).await?;
    restore::stage(&app, extracted.path())?;
    crate::commands::sync::stop_running_engine(&app).await;
    log::info!("Portable backup verified and staged for next startup");
    Ok(true)
}
