use std::fs::{self, File};
use std::future::Future;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sqlx::SqlitePool;

use super::destination::Destination;
use super::disk;
use super::error::FirstBackupError;
use super::gate::{self, Blocker};
use super::marker::{self, FirstSyncBackup};
use super::pause::WriterPause;
use crate::commands::backup::crypto::WRONG_PASSWORD_MESSAGE;
use crate::commands::backup::{
    build_archive, fingerprint, open_archive, schema_version, snapshot_pool,
};

pub const WRITER_PAUSE_WAIT: Duration = Duration::from_secs(15);

pub struct FirstBackupContext<'a> {
    pub pool: &'a SqlitePool,
    pub db_path: &'a Path,
    pub attachments: &'a Path,
    pub work: &'a Path,
    pub config: &'a Path,
    pub available_bytes: fn(&Path) -> Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Completed(FirstSyncBackup),
    Cancelled,
}

fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as i64)
}

fn fresh_dir(dir: &Path) -> Result<(), FirstBackupError> {
    let _ = fs::remove_dir_all(dir);
    fs::create_dir_all(dir).map_err(|e| FirstBackupError::Archive(e.to_string()))
}

async fn ensure_allowed(ctx: &FirstBackupContext<'_>) -> Result<(), FirstBackupError> {
    let blockers = gate::prerequisite_blockers(ctx.config);
    match blockers.first() {
        Some(blocker) => Err(FirstBackupError::Blocked(*blocker)),
        None => Ok(()),
    }
}

async fn ensure_room_to_stage(ctx: &FirstBackupContext<'_>) -> Result<(), FirstBackupError> {
    let needed = disk::working_space_needed(disk::library_bytes(ctx.pool).await?);
    disk::ensure_room((ctx.available_bytes)(ctx.work), needed)
}

async fn build_encrypted_archive(
    ctx: &FirstBackupContext<'_>,
    password: &str,
) -> Result<std::path::PathBuf, FirstBackupError> {
    let pause = WriterPause::acquire(ctx.db_path, WRITER_PAUSE_WAIT).await?;
    let built = build_archive(
        ctx.pool,
        ctx.attachments,
        ctx.work,
        Some(password.to_string()),
    )
    .await;
    pause.release().await;
    built.map_err(FirstBackupError::Archive)
}

fn verification_failure(message: String) -> FirstBackupError {
    if message == WRONG_PASSWORD_MESSAGE {
        FirstBackupError::WrongPassword
    } else {
        FirstBackupError::Verification(message)
    }
}

async fn restore_into_isolated_dir(
    archive: &Path,
    password: &str,
    work: &Path,
) -> Result<i64, FirstBackupError> {
    let restored = open_archive(
        archive,
        Some(password.to_string()),
        work,
        &work.join("isolated-restore"),
    )
    .await
    .map_err(verification_failure)?;
    let database = snapshot_pool(&restored.path().join("database.sqlite"))
        .await
        .map_err(FirstBackupError::Verification)?;
    let schema = schema_version(&database)
        .await
        .map_err(FirstBackupError::Verification);
    database.close().await;
    schema
}

fn fingerprint_of(path: &Path) -> Result<(u64, String), FirstBackupError> {
    File::open(path)
        .map_err(|e| FirstBackupError::Verification(e.to_string()))
        .and_then(|file| fingerprint(file).map_err(FirstBackupError::Verification))
}

async fn verify_saved_copy<D: Destination>(
    destination: &D,
    built: &Path,
    password: &str,
    work: &Path,
) -> Result<FirstSyncBackup, FirstBackupError> {
    let read_back = work.join("read-back.nostuva");
    destination.read_back(&read_back)?;
    let saved = fingerprint_of(&read_back)?;
    if saved != fingerprint_of(built)? {
        return Err(FirstBackupError::Verification(
            "the saved file differs from the archive that was built".into(),
        ));
    }
    let schema_version = restore_into_isolated_dir(&read_back, password, work).await?;
    Ok(FirstSyncBackup {
        archive_path: destination.location(),
        archive_bytes: saved.0,
        archive_sha256: saved.1,
        schema_version,
        validated_at: now_millis(),
    })
}

async fn publish<D: Destination>(
    ctx: &FirstBackupContext<'_>,
    destination: &D,
    built: &Path,
    password: &str,
) -> Result<FirstSyncBackup, FirstBackupError> {
    destination.write(built)?;
    let backup = verify_saved_copy(destination, built, password, ctx.work).await?;
    marker::write(ctx.pool, &backup)
        .await
        .map_err(FirstBackupError::Marker)?;
    Ok(backup)
}

async fn withdraw<D: Destination>(ctx: &FirstBackupContext<'_>, destination: &D) {
    if !destination.discard() {
        return;
    }
    if let Ok(Some(existing)) = marker::read(ctx.pool).await {
        if existing.archive_path == destination.location() {
            let _ = marker::clear(ctx.pool).await;
        }
    }
}

async fn stage_and_publish<D, Choose, Chosen>(
    ctx: &FirstBackupContext<'_>,
    password: &str,
    choose: Choose,
) -> Result<Outcome, FirstBackupError>
where
    D: Destination,
    Choose: FnOnce() -> Chosen,
    Chosen: Future<Output = Result<Option<D>, String>>,
{
    fresh_dir(ctx.work)?;
    ensure_room_to_stage(ctx).await?;
    let built = build_encrypted_archive(ctx, password).await?;
    let Some(destination) = choose().await.map_err(FirstBackupError::Destination)? else {
        return Ok(Outcome::Cancelled);
    };
    match publish(ctx, &destination, &built, password).await {
        Ok(backup) => Ok(Outcome::Completed(backup)),
        Err(error) => {
            withdraw(ctx, &destination).await;
            Err(error)
        }
    }
}

pub async fn create<D, Choose, Chosen>(
    ctx: &FirstBackupContext<'_>,
    password: &str,
    choose: Choose,
) -> Result<Outcome, FirstBackupError>
where
    D: Destination,
    Choose: FnOnce() -> Chosen,
    Chosen: Future<Output = Result<Option<D>, String>>,
{
    if password.is_empty() {
        return Err(FirstBackupError::PasswordRequired);
    }
    ensure_allowed(ctx).await?;
    let outcome = stage_and_publish(ctx, password, choose).await;
    let _ = fs::remove_dir_all(ctx.work);
    outcome
}

pub async fn verify_recorded<D: Destination>(
    ctx: &FirstBackupContext<'_>,
    destination: &D,
    password: &str,
) -> Result<(), FirstBackupError> {
    let recorded = marker::read(ctx.pool)
        .await
        .map_err(FirstBackupError::Marker)?
        .ok_or(FirstBackupError::Blocked(Blocker::BackupMissing))?;
    fresh_dir(ctx.work)?;
    let read_back = ctx.work.join("recorded.nostuva");
    let outcome = async {
        destination.read_back(&read_back)?;
        let saved = fingerprint_of(&read_back)?;
        if saved != (recorded.archive_bytes, recorded.archive_sha256.clone()) {
            return Err(FirstBackupError::Blocked(Blocker::BackupFileChanged));
        }
        restore_into_isolated_dir(&read_back, password, ctx.work)
            .await
            .map(drop)
    }
    .await;
    let _ = fs::remove_dir_all(ctx.work);
    outcome
}
