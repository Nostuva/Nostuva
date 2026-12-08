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

/// In a staged import: the files this device's safety copies hold, which move from the
/// replaced attachment folder into the imported one once it applies.
pub const CARRY_FILES: &str = "carry-files.json";

/// What the restore replaces: a safety copy's restore keeps the live attachment folder.
fn replaced(pending: &Path) -> Vec<&'static str> {
    let keep = pending.join(crate::sync::snapshots::KEEP_ATTACHMENTS).exists();
    ACTIVE_FILES
        .into_iter()
        .filter(|name| !(keep && *name == "attachments"))
        .collect()
}

fn carry_held_files(pending: &Path, from: &Path, to: &Path) {
    let Ok(data) = fs::read(pending.join(CARRY_FILES)) else {
        return;
    };
    let relpaths: Vec<String> = serde_json::from_slice(&data).unwrap_or_default();
    let mut lost = 0;
    for relpath in relpaths {
        let relative = Path::new(&relpath);
        if !relative
            .components()
            .all(|part| matches!(part, std::path::Component::Normal(_)))
        {
            continue;
        }
        let (source, target) = (from.join(relative), to.join(relative));
        if target.exists() || !source.is_file() {
            continue;
        }
        let moved = target
            .parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| fs::rename(&source, &target));
        if moved.is_err() {
            lost += 1;
        }
    }
    if lost > 0 {
        log::warn!("Import: {lost} files held by safety copies stayed in restore-previous");
    }
}

/// A safety copy's restore keeps the live attachment folder; the files the restored library
/// neither names nor holds move beside the replaced database, so what changed since the copy
/// is kept there instead of being swept as strays.
fn set_aside_unneeded(pending: &Path, attachments: &Path, aside: &Path) {
    let Ok(data) = fs::read(pending.join(crate::sync::snapshots::KEEP_ATTACHMENTS)) else {
        return;
    };
    let Ok(needed) = serde_json::from_slice::<std::collections::HashSet<String>>(&data) else {
        return;
    };
    let mut files = crate::sync::exchange::library_files(attachments);
    let objects = crate::vault_files::published_object_ids(attachments).unwrap_or_default();
    files.extend(
        objects
            .iter()
            .filter_map(|id| crate::vault_files::object_relpath(id).ok())
            .map(|relpath| attachments.join(relpath)),
    );
    let (mut moved, mut failed) = (0, 0);
    for file in files {
        let Ok(relative) = file.strip_prefix(attachments) else {
            continue;
        };
        let key = relative
            .to_str()
            .and_then(crate::sync::snapshots::holds::file_key);
        if key.is_none_or(|key| needed.contains(&key)) {
            continue;
        }
        match move_file(&file, &aside.join(relative)) {
            Ok(()) => moved += 1,
            Err(_) => failed += 1,
        }
    }
    log::info!("Restore set aside {moved} files the restored library doesn't use");
    if failed > 0 {
        log::warn!("Restore: {failed} files it doesn't use stayed in the attachment folder");
    }
}

fn move_file(from: &Path, to: &Path) -> std::io::Result<()> {
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::rename(from, to)
}

/// Puts back what an interrupted safety-copy restore had set aside.
fn put_back(aside: &Path, attachments: &Path) -> Result<(), String> {
    let mut stack = vec![aside.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let relative = path.strip_prefix(aside).map_err(|e| e.to_string())?;
            let target = attachments.join(relative);
            if !target.exists() {
                move_file(&path, &target).map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(())
}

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
    for name in replaced(pending) {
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
    if pending
        .join(crate::sync::snapshots::KEEP_ATTACHMENTS)
        .exists()
    {
        put_back(&previous.join("attachments"), &local.join("attachments"))?;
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
    let inventory: Vec<&str> = replaced(&pending)
        .into_iter()
        .filter(|name| active_path(config, local, name).exists())
        .collect();
    let data = serde_json::to_vec(&inventory).map_err(|e| e.to_string())?;
    write_sync(&pending.join("previous.json"), &data)?;
    write_sync(&pending.join("applying"), b"applying")?;
    let result = (|| {
        let names = replaced(&pending);
        for name in &names {
            move_existing(&active_path(config, local, name), &previous.join(name))?;
        }
        move_existing(
            &pending.join("database.sqlite"),
            &config.join("memories.db"),
        )?;
        if names.contains(&"attachments") {
            move_existing(&pending.join("attachments"), &local.join("attachments"))?;
        }
        Ok::<(), String>(())
    })();
    if let Err(error) = result {
        rollback(config, local, &previous, &pending)?;
        fs::remove_dir_all(&pending).map_err(|e| e.to_string())?;
        return Err(format!(
            "Import failed and original data was restored: {error}"
        ));
    }
    carry_held_files(
        &pending,
        &previous.join("attachments"),
        &local.join("attachments"),
    );
    set_aside_unneeded(
        &pending,
        &local.join("attachments"),
        &previous.join("attachments"),
    );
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

    #[test]
    fn a_safety_copy_restore_keeps_the_live_attachments_even_when_rolled_back() {
        let root = tempfile::tempdir().unwrap();
        let config = root.path().join("config");
        let local = root.path().join("local");
        let pending = config.join("import-pending");
        fs::create_dir_all(&pending).unwrap();
        fs::create_dir_all(local.join("attachments")).unwrap();
        fs::write(config.join("memories.db"), b"before").unwrap();
        fs::write(local.join("attachments/held"), b"held").unwrap();
        fs::write(pending.join("database.sqlite"), b"copy").unwrap();
        fs::write(pending.join(crate::sync::snapshots::KEEP_ATTACHMENTS), b"keep").unwrap();
        fs::write(pending.join("ready"), b"ready").unwrap();
        apply_at(&config, &local).unwrap();
        assert_eq!(fs::read(config.join("memories.db")).unwrap(), b"copy");
        assert_eq!(fs::read(local.join("attachments/held")).unwrap(), b"held");

        fs::create_dir_all(&pending).unwrap();
        fs::write(pending.join(crate::sync::snapshots::KEEP_ATTACHMENTS), b"keep").unwrap();
        fs::write(pending.join("previous.json"), b"[\"memories.db\"]").unwrap();
        fs::write(pending.join("applying"), b"applying").unwrap();
        apply_at(&config, &local).unwrap();
        assert_eq!(
            fs::read(local.join("attachments/held")).unwrap(),
            b"held",
            "a rollback never touches the attachment folder it didn't move"
        );
    }

    #[test]
    fn an_import_brings_the_files_safety_copies_hold() {
        let root = tempfile::tempdir().unwrap();
        let config = root.path().join("config");
        let local = root.path().join("local");
        let pending = config.join("import-pending");
        fs::create_dir_all(pending.join("attachments")).unwrap();
        fs::create_dir_all(local.join("attachments/ab")).unwrap();
        fs::write(local.join("attachments/ab/held.jpg"), b"held").unwrap();
        fs::write(local.join("attachments/ab/other.jpg"), b"other").unwrap();
        fs::write(pending.join("database.sqlite"), b"imported").unwrap();
        fs::write(pending.join(CARRY_FILES), b"[\"ab/held.jpg\"]").unwrap();
        fs::write(pending.join("ready"), b"ready").unwrap();
        apply_at(&config, &local).unwrap();
        assert_eq!(fs::read(local.join("attachments/ab/held.jpg")).unwrap(), b"held");
        assert!(!local.join("attachments/ab/other.jpg").exists());
        assert!(config.join("restore-previous/attachments/ab/other.jpg").exists());
    }
}
