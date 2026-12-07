use std::fmt;
use std::path::Path;

use serde::Serialize;
use sqlx::SqlitePool;

use super::marker::{self, FirstSyncBackup};
use crate::commands::backup::restore;
use crate::migrations::{LATEST_VERSION, OLDEST_VERSION};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Blocker {
    PendingRestore,
    BackupMissing,
    BackupFileMissing,
    BackupFileChanged,
    BackupSchemaUnsupported,
}

impl fmt::Display for Blocker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Blocker::PendingRestore => {
                "A backup restore is pending. Close and reopen the app to finish it before syncing."
            }
            Blocker::BackupMissing => {
                "Sync needs a verified, password-protected backup first. Create one in Settings."
            }
            Blocker::BackupFileMissing => {
                "The backup recorded for sync can no longer be found. Create a new backup."
            }
            Blocker::BackupFileChanged => {
                "The backup recorded for sync has changed on disk. Create a new backup."
            }
            Blocker::BackupSchemaUnsupported => {
                "The recorded backup was made by a different app version. Create a new backup."
            }
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FirstSyncBackupStatus {
    pub ready: bool,
    pub blockers: Vec<Blocker>,
    pub backup: Option<FirstSyncBackup>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncRefused(pub Vec<Blocker>);

impl fmt::Display for SyncRefused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let reasons: Vec<String> = self.0.iter().map(ToString::to_string).collect();
        f.write_str(&reasons.join(" "))
    }
}

impl From<SyncRefused> for String {
    fn from(refused: SyncRefused) -> Self {
        refused.to_string()
    }
}

fn locate_on_disk(archive_path: &str) -> Option<&Path> {
    let path = Path::new(archive_path);
    path.is_absolute().then_some(path)
}

fn backup_file_blocker(backup: &FirstSyncBackup) -> Option<Blocker> {
    let path = locate_on_disk(&backup.archive_path)?;
    match std::fs::metadata(path) {
        Ok(meta) if meta.is_file() && meta.len() == backup.archive_bytes => None,
        Ok(meta) if meta.is_file() => Some(Blocker::BackupFileChanged),
        _ => Some(Blocker::BackupFileMissing),
    }
}

fn marker_blockers(backup: Option<&FirstSyncBackup>) -> Vec<Blocker> {
    let Some(backup) = backup else {
        return vec![Blocker::BackupMissing];
    };
    if !(OLDEST_VERSION..=LATEST_VERSION).contains(&backup.schema_version) {
        return vec![Blocker::BackupSchemaUnsupported];
    }
    backup_file_blocker(backup).into_iter().collect()
}

pub fn prerequisite_blockers(config_dir: &Path) -> Vec<Blocker> {
    let mut blockers = Vec::new();
    if restore::pending_exists_at(config_dir) {
        blockers.push(Blocker::PendingRestore);
    }
    blockers
}

pub async fn status(pool: &SqlitePool, config_dir: &Path) -> Result<FirstSyncBackupStatus, String> {
    let mut blockers = prerequisite_blockers(config_dir);
    let backup = marker::read(pool).await?;
    blockers.extend(marker_blockers(backup.as_ref()));
    Ok(FirstSyncBackupStatus {
        ready: blockers.is_empty(),
        blockers,
        backup,
    })
}

pub async fn require_ready(pool: &SqlitePool, config_dir: &Path) -> Result<(), String> {
    let status = status(pool, config_dir).await?;
    if status.ready {
        Ok(())
    } else {
        Err(SyncRefused(status.blockers).into())
    }
}
