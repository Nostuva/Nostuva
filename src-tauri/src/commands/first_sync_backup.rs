use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;
use tauri::{AppHandle, Manager};
use tauri_plugin_fs::{FilePath, FsExt, OpenOptions};

use crate::commands::backup::choose_save;
use crate::db;
use crate::sync::first_backup::coordinator::{self, FirstBackupContext, Outcome};
use crate::sync::first_backup::destination::{Destination, FileDestination};
use crate::sync::first_backup::disk;
use crate::sync::first_backup::error::FirstBackupError;
use crate::sync::first_backup::gate::{self, FirstSyncBackupStatus};
use crate::sync::first_backup::marker::{self, FirstSyncBackup};
use crate::sync::state::SyncManagedState;

const STAGING_DIR: &str = "first-sync-backup";

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateFirstSyncBackupResponse {
    pub completed: bool,
    pub backup: Option<FirstSyncBackup>,
}

struct ChosenLocation {
    app: AppHandle,
    target: FilePath,
    on_disk: Option<FileDestination>,
    overwritten: AtomicBool,
}

impl ChosenLocation {
    fn new(app: AppHandle, target: FilePath) -> Self {
        let on_disk = match &target {
            FilePath::Path(path) => Some(FileDestination::new(path.clone())),
            FilePath::Url(_) => None,
        };
        Self {
            app,
            target,
            on_disk,
            overwritten: AtomicBool::new(false),
        }
    }

    fn open(&self, options: OpenOptions) -> Result<File, FirstBackupError> {
        self.app
            .fs()
            .open(self.target.clone(), options)
            .map_err(|e| FirstBackupError::Destination(e.to_string()))
    }
}

impl Destination for ChosenLocation {
    fn location(&self) -> String {
        self.target.to_string()
    }

    fn write(&self, from: &Path) -> Result<(), FirstBackupError> {
        if let Some(file) = &self.on_disk {
            return file.write(from);
        }
        self.overwritten.store(false, Ordering::SeqCst);
        let mut options = OpenOptions::new();
        options.write(true).create(true).truncate(true);
        let mut output = self.open(options)?;
        self.overwritten.store(true, Ordering::SeqCst);
        let mut source =
            File::open(from).map_err(|e| FirstBackupError::Destination(e.to_string()))?;
        std::io::copy(&mut source, &mut output)
            .and_then(|_| output.flush())
            .map_err(|e| FirstBackupError::Destination(e.to_string()))
    }

    fn read_back(&self, to: &Path) -> Result<(), FirstBackupError> {
        if let Some(file) = &self.on_disk {
            return file.read_back(to);
        }
        let mut options = OpenOptions::new();
        options.read(true);
        let mut saved = self.open(options)?;
        let mut copy =
            File::create(to).map_err(|e| FirstBackupError::Verification(e.to_string()))?;
        std::io::copy(&mut saved, &mut copy)
            .map(drop)
            .map_err(|e| FirstBackupError::Verification(e.to_string()))
    }

    fn discard(&self) -> bool {
        match &self.on_disk {
            Some(file) => file.discard(),
            None => self.overwritten.load(Ordering::SeqCst),
        }
    }
}

struct Paths {
    db_path: std::path::PathBuf,
    attachments: std::path::PathBuf,
    work: std::path::PathBuf,
    config: std::path::PathBuf,
}

fn paths(app: &AppHandle) -> Result<Paths, String> {
    Ok(Paths {
        db_path: db::get_db_path(app)?,
        attachments: db::get_attachments_dir(app)?,
        work: app
            .path()
            .app_cache_dir()
            .map_err(|e| e.to_string())?
            .join(STAGING_DIR),
        config: app.path().app_config_dir().map_err(|e| e.to_string())?,
    })
}

#[tauri::command]
pub async fn get_first_sync_backup_status(app: AppHandle) -> Result<FirstSyncBackupStatus, String> {
    let paths = paths(&app)?;
    gate::status(&db::get_pool(&app)?, &paths.config).await
}

#[tauri::command]
pub async fn create_first_sync_backup(
    app: AppHandle,
    password: String,
) -> Result<CreateFirstSyncBackupResponse, String> {
    let pool = db::get_pool(&app)?;
    let paths = paths(&app)?;
    let state = app.state::<SyncManagedState>();
    let engine = state.engine.lock().await;
    if engine.is_some() {
        return Err(FirstBackupError::SyncRunning.into());
    }
    let context = FirstBackupContext {
        pool: &pool,
        db_path: &paths.db_path,
        attachments: &paths.attachments,
        work: &paths.work,
        config: &paths.config,
        available_bytes: disk::available_bytes,
    };
    let chooser_app = app.clone();
    let outcome = coordinator::create(&context, &password, || async move {
        let selected = choose_save(&chooser_app, true).await?;
        Ok(selected.map(|target| ChosenLocation::new(chooser_app, target)))
    })
    .await?;
    drop(engine);
    Ok(match outcome {
        Outcome::Completed(backup) => {
            log::info!("First-sync backup verified and recorded");
            CreateFirstSyncBackupResponse {
                completed: true,
                backup: Some(backup),
            }
        }
        Outcome::Cancelled => CreateFirstSyncBackupResponse {
            completed: false,
            backup: None,
        },
    })
}

#[tauri::command]
pub async fn verify_first_sync_backup(app: AppHandle, password: String) -> Result<(), String> {
    let pool = db::get_pool(&app)?;
    let paths = paths(&app)?;
    let recorded = marker::read(&pool)
        .await?
        .ok_or(FirstBackupError::Blocked(gate::Blocker::BackupMissing))?;
    let target = FilePath::from_str(&recorded.archive_path).map_err(|e| e.to_string())?;
    let context = FirstBackupContext {
        pool: &pool,
        db_path: &paths.db_path,
        attachments: &paths.attachments,
        work: &paths.work,
        config: &paths.config,
        available_bytes: disk::available_bytes,
    };
    let location = ChosenLocation::new(app.clone(), target);
    coordinator::verify_recorded(&context, &location, &password).await?;
    Ok(())
}
