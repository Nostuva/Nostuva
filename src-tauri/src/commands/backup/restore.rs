use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

const ACTIVE_FILES: [&str; 4] = [
    "memories.db",
    "memories.db-wal",
    "memories.db-shm",
    "attachments",
];

fn config_dir(app: &AppHandle) -> Result<PathBuf, String> {
    app.path().app_config_dir().map_err(|e| e.to_string())
}

fn local_dir(app: &AppHandle) -> Result<PathBuf, String> {
    app.path().app_local_data_dir().map_err(|e| e.to_string())
}

fn active_path(config: &Path, local: &Path, name: &str) -> PathBuf {
    if name == "attachments" {
        local.join(name)
    } else {
        config.join(name)
    }
}

fn move_existing(from: &Path, to: &Path) -> Result<(), String> {
    if from.exists() {
        fs::rename(from, to).map_err(|e| format!("Could not move {}: {e}", from.display()))?;
    }
    Ok(())
}

fn write_sync(path: &Path, data: &[u8]) -> Result<(), String> {
    let mut file = fs::File::create(path).map_err(|e| e.to_string())?;
    file.write_all(data).map_err(|e| e.to_string())?;
    file.sync_all().map_err(|e| e.to_string())
}

fn rollback(config: &Path, local: &Path, previous: &Path, pending: &Path) -> Result<(), String> {
    let inventory: Vec<String> = serde_json::from_slice(
        &fs::read(pending.join("previous.json")).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    for name in ACTIVE_FILES {
        let active = active_path(config, local, name);
        let saved = previous.join(name);
        if inventory.iter().any(|item| item == name) && !saved.exists() {
            continue;
        }
        if active.is_dir() {
            fs::remove_dir_all(&active).map_err(|e| e.to_string())?;
        } else if active.exists() {
            fs::remove_file(&active).map_err(|e| e.to_string())?;
        }
        move_existing(&saved, &active)?;
    }
    Ok(())
}

pub(crate) fn apply_at(config: &Path, local: &Path) -> Result<(), String> {
    let pending = config.join("import-pending");
    if !pending.exists() {
        return Ok(());
    }
    let previous = config.join("restore-previous");
    fs::create_dir_all(local).map_err(|e| e.to_string())?;
    if pending.join("applying").exists() {
        rollback(config, local, &previous, &pending)?;
        fs::remove_dir_all(&pending).map_err(|e| e.to_string())?;
        log::warn!("Interrupted import rolled back before opening the database");
        return Ok(());
    }
    if !pending.join("ready").exists() || !pending.join("database.sqlite").is_file() {
        return Err("Incomplete pending import; original data was not changed".to_string());
    }
    if previous.exists() {
        fs::remove_dir_all(&previous).map_err(|e| e.to_string())?;
    }
    fs::create_dir_all(&previous).map_err(|e| e.to_string())?;
    let inventory: Vec<&str> = ACTIVE_FILES
        .iter()
        .copied()
        .filter(|name| active_path(config, local, name).exists())
        .collect();
    let data = serde_json::to_vec(&inventory).map_err(|e| e.to_string())?;
    write_sync(&pending.join("previous.json"), &data)?;
    write_sync(&pending.join("applying"), b"applying")?;
    let result = (|| {
        for name in ACTIVE_FILES {
            move_existing(&active_path(config, local, name), &previous.join(name))?;
        }
        move_existing(
            &pending.join("database.sqlite"),
            &config.join("memories.db"),
        )?;
        move_existing(&pending.join("attachments"), &local.join("attachments"))?;
        Ok::<(), String>(())
    })();
    if let Err(error) = result {
        rollback(config, local, &previous, &pending)?;
        fs::remove_dir_all(&pending).map_err(|e| e.to_string())?;
        return Err(format!(
            "Import failed and original data was restored: {error}"
        ));
    }
    let applied = config.join("import-applied");
    if applied.exists() {
        fs::remove_dir_all(&applied).map_err(|e| e.to_string())?;
    }
    fs::rename(&pending, &applied).map_err(|e| e.to_string())?;
    if let Err(error) = fs::remove_dir_all(&applied) {
        log::warn!("Could not remove finished import marker: {error}");
    }
    log::info!("Imported archive on startup; previous data retained in restore-previous");
    Ok(())
}

pub fn apply_pending(app: &AppHandle) -> Result<(), String> {
    apply_at(&config_dir(app)?, &local_dir(app)?)
}

pub fn pending_exists(app: &AppHandle) -> Result<bool, String> {
    Ok(pending_exists_at(&config_dir(app)?))
}

pub(crate) fn pending_exists_at(config: &Path) -> bool {
    config.join("import-pending").exists()
}

pub fn stage(app: &AppHandle, extracted: &Path) -> Result<(), String> {
    stage_at(&config_dir(app)?, extracted)
}

pub(crate) fn stage_at(config: &Path, extracted: &Path) -> Result<(), String> {
    fs::create_dir_all(config).map_err(|e| e.to_string())?;
    let pending = config.join("import-pending");
    if pending.exists() {
        return Err("A restore is already pending. Close and reopen the app first.".to_string());
    }
    write_sync(&extracted.join("ready"), b"ready")?;
    fs::rename(extracted, &pending).map_err(|e| format!("Could not stage import: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn successful_import_keeps_previous_data() {
        let root = tempfile::tempdir().unwrap();
        let config = root.path().join("config");
        let local = root.path().join("local");
        let pending = config.join("import-pending");
        fs::create_dir_all(&pending).unwrap();
        fs::create_dir_all(local.join("attachments")).unwrap();
        fs::write(config.join("memories.db"), b"before").unwrap();
        fs::write(local.join("attachments/old"), b"old").unwrap();
        fs::write(pending.join("database.sqlite"), b"after").unwrap();
        fs::write(pending.join("ready"), b"ready").unwrap();
        apply_at(&config, &local).unwrap();
        assert_eq!(fs::read(config.join("memories.db")).unwrap(), b"after");
        assert_eq!(
            fs::read(config.join("restore-previous/memories.db")).unwrap(),
            b"before"
        );
        assert_eq!(
            fs::read(config.join("restore-previous/attachments/old")).unwrap(),
            b"old"
        );
    }

    #[test]
    fn interrupted_import_keeps_files_not_yet_moved_and_restores_moved_files() {
        let root = tempfile::tempdir().unwrap();
        let config = root.path().join("config");
        let local = root.path().join("local");
        let pending = config.join("import-pending");
        let previous = config.join("restore-previous");
        fs::create_dir_all(&pending).unwrap();
        fs::create_dir_all(&previous).unwrap();
        fs::create_dir_all(local.join("attachments")).unwrap();
        fs::write(
            pending.join("previous.json"),
            b"[\"memories.db\",\"attachments\"]",
        )
        .unwrap();
        fs::write(pending.join("applying"), b"applying").unwrap();
        fs::write(previous.join("memories.db"), b"old database").unwrap();
        fs::write(config.join("memories.db"), b"new database").unwrap();
        fs::write(local.join("attachments/still-here"), b"old attachment").unwrap();
        apply_at(&config, &local).unwrap();
        assert_eq!(
            fs::read(config.join("memories.db")).unwrap(),
            b"old database"
        );
        assert_eq!(
            fs::read(local.join("attachments/still-here")).unwrap(),
            b"old attachment"
        );
    }
}
