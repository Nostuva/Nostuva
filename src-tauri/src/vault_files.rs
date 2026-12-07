use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

const OBJECT_ID_HEX_LEN: usize = 32;
const VAULT_DIR: &str = "vault";
const OBJECTS_DIR: &str = "objects";
const STAGING_DIR: &str = "staging";
const RESTORE_DIR: &str = "restore";
const RESTORE_THUMBS_DIR: &str = "restore-thumbs";
const UPLOADS_DIR: &str = "uploads";

fn is_object_id(text: &str) -> bool {
    text.len() == OBJECT_ID_HEX_LEN && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn require_object_id(object_id: &str) -> Result<(), String> {
    if is_object_id(object_id) {
        Ok(())
    } else {
        Err(format!("{object_id:?} is not a sealed object id"))
    }
}

pub fn object_relpath(object_id: &str) -> Result<String, String> {
    require_object_id(object_id)?;
    Ok(format!(
        "{VAULT_DIR}/{OBJECTS_DIR}/{}/{object_id}",
        &object_id[..2]
    ))
}

pub fn staged_path(attachments: &Path, object_id: &str) -> Result<PathBuf, String> {
    require_object_id(object_id)?;
    Ok(attachments
        .join(VAULT_DIR)
        .join(STAGING_DIR)
        .join(object_id))
}

pub fn upload_path(attachments: &Path, object_id: &str) -> Result<PathBuf, String> {
    require_object_id(object_id)?;
    Ok(attachments
        .join(VAULT_DIR)
        .join(UPLOADS_DIR)
        .join(object_id))
}

pub fn claim_upload(attachments: &Path, object_id: &str) -> Result<(), String> {
    let from = upload_path(attachments, object_id)?;
    let to = staged_path(attachments, object_id)?;
    let parent = to
        .parent()
        .ok_or_else(|| "sealed object path has no parent".to_string())?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    fs::rename(&from, &to).map_err(|e| e.to_string())?;
    sync_directory(parent).map_err(|e| e.to_string())
}

pub fn clear_uploads(attachments: &Path) {
    let _ = fs::remove_dir_all(attachments.join(VAULT_DIR).join(UPLOADS_DIR));
}

pub fn object_path(attachments: &Path, object_id: &str) -> Result<PathBuf, String> {
    Ok(attachments.join(object_relpath(object_id)?))
}

pub fn staging_dir(attachments: &Path) -> PathBuf {
    attachments.join(VAULT_DIR).join(STAGING_DIR)
}

#[cfg(any(test, feature = "sync-probe"))]
pub fn write_durably(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| "sealed object path has no parent".to_string())?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let mut file = File::create(path).map_err(|e| e.to_string())?;
    file.write_all(bytes).map_err(|e| e.to_string())?;
    file.sync_all().map_err(|e| e.to_string())?;
    sync_directory(parent).map_err(|e| e.to_string())
}

pub fn publish_staged(attachments: &Path, object_id: &str) -> Result<(), String> {
    let from = staged_path(attachments, object_id)?;
    let to = object_path(attachments, object_id)?;
    let parent = to
        .parent()
        .ok_or_else(|| "sealed object path has no parent".to_string())?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    fs::rename(&from, &to).map_err(|e| e.to_string())?;
    sync_directory(parent).map_err(|e| e.to_string())
}

pub fn staged_object_ids(attachments: &Path) -> Result<Vec<String>, String> {
    let dir = staging_dir(attachments);
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut ids = Vec::new();
    for entry in fs::read_dir(&dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if is_object_id(&name) {
            ids.push(name);
        } else {
            fs::remove_file(entry.path()).map_err(|e| e.to_string())?;
        }
    }
    Ok(ids)
}

pub fn published_object_ids(attachments: &Path) -> Result<Vec<String>, String> {
    let root = attachments.join(VAULT_DIR).join(OBJECTS_DIR);
    if !root.is_dir() {
        return Ok(Vec::new());
    }
    let mut ids = Vec::new();
    for bucket in fs::read_dir(&root).map_err(|e| e.to_string())? {
        let bucket = bucket.map_err(|e| e.to_string())?.path();
        if !bucket.is_dir() {
            continue;
        }
        for entry in fs::read_dir(&bucket).map_err(|e| e.to_string())? {
            let name = entry
                .map_err(|e| e.to_string())?
                .file_name()
                .to_string_lossy()
                .into_owned();
            if is_object_id(&name) {
                ids.push(name);
            }
        }
    }
    Ok(ids)
}

pub fn remove_file_and_empty_parents(root: &Path, relpath: &str) -> Result<(), String> {
    let full = root.join(relpath);
    match fs::remove_file(&full) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("could not remove {}: {e}", full.display())),
    }
    let mut parent = full.parent();
    while let Some(dir) = parent {
        if dir == root || fs::remove_dir(dir).is_err() {
            break;
        }
        parent = dir.parent();
    }
    Ok(())
}

pub fn create_for_writing(path: &Path) -> std::io::Result<File> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    File::create(path)
}

pub fn sync_parent(path: &Path) -> std::io::Result<()> {
    match path.parent() {
        Some(parent) => sync_directory(parent),
        None => Ok(()),
    }
}

#[cfg(unix)]
fn sync_directory(dir: &Path) -> std::io::Result<()> {
    File::open(dir)?.sync_all()
}

#[cfg(not(unix))]
fn sync_directory(_dir: &Path) -> std::io::Result<()> {
    Ok(())
}

fn is_plain_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

pub fn restore_dir(attachments: &Path) -> PathBuf {
    attachments.join(VAULT_DIR).join(RESTORE_DIR)
}

pub fn restore_path(attachments: &Path, attachment_id: &str) -> Result<PathBuf, String> {
    if !is_plain_name(attachment_id) {
        return Err(format!("{attachment_id:?} is not a plain attachment id"));
    }
    Ok(restore_dir(attachments).join(attachment_id))
}

pub fn restore_thumb_path(attachments: &Path, attachment_id: &str) -> Result<PathBuf, String> {
    if !is_plain_name(attachment_id) {
        return Err(format!("{attachment_id:?} is not a plain attachment id"));
    }
    Ok(attachments
        .join(VAULT_DIR)
        .join(RESTORE_THUMBS_DIR)
        .join(attachment_id))
}

pub fn restore_candidates(attachments: &Path) -> Result<Vec<String>, String> {
    candidates_in(restore_dir(attachments))
}

pub fn restore_thumb_candidates(attachments: &Path) -> Result<Vec<String>, String> {
    candidates_in(attachments.join(VAULT_DIR).join(RESTORE_THUMBS_DIR))
}

pub fn place_restored_thumb(
    attachments: &Path,
    attachment_id: &str,
    relpath: &str,
) -> Result<(), String> {
    move_into_library(
        restore_thumb_path(attachments, attachment_id)?,
        attachments,
        relpath,
    )
}

fn candidates_in(dir: PathBuf) -> Result<Vec<String>, String> {
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut names = Vec::new();
    for entry in fs::read_dir(&dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if is_plain_name(&name) {
            names.push(name);
        } else {
            fs::remove_file(entry.path()).map_err(|e| e.to_string())?;
        }
    }
    Ok(names)
}

pub fn place_restored(
    attachments: &Path,
    attachment_id: &str,
    relpath: &str,
) -> Result<(), String> {
    move_into_library(
        restore_path(attachments, attachment_id)?,
        attachments,
        relpath,
    )
}

fn move_into_library(from: PathBuf, attachments: &Path, relpath: &str) -> Result<(), String> {
    let to = attachments.join(relpath);
    let parent = to
        .parent()
        .ok_or_else(|| "attachment path has no parent".to_string())?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    fs::rename(&from, &to).map_err(|e| e.to_string())?;
    sync_directory(parent).map_err(|e| e.to_string())
}
