use super::{needs_display_copy, prepare, DisplayCopy};
use crate::storage_paths::display_relpath;
use image::DynamicImage;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

static BUILD_LOCK: Mutex<()> = Mutex::new(());

/// Waits for any display copy being written and holds further ones off while the guard lives.
pub fn hold_builds() -> std::sync::MutexGuard<'static, ()> {
    BUILD_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn failures() -> std::sync::MutexGuard<'static, HashSet<PathBuf>> {
    static FAILED: OnceLock<Mutex<HashSet<PathBuf>>> = OnceLock::new();
    FAILED
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

pub fn copy_path(original: &Path) -> Option<PathBuf> {
    let hash = original.file_stem()?.to_str()?;
    if hash.len() < 4 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let root = original.parent()?.parent()?.parent()?;
    Some(root.join(display_relpath(hash)))
}

pub fn write_copy(destination: &Path, copy: &DisplayCopy) -> Result<(), String> {
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create display directory: {e}"))?;
    }
    let temporary = destination.with_extension(format!("{}.tmp", uuid::Uuid::new_v4().simple()));
    fs::write(&temporary, &copy.jpeg).map_err(|e| format!("Failed to write display copy: {e}"))?;
    fs::rename(&temporary, destination).map_err(|error| {
        let _ = fs::remove_file(&temporary);
        format!("Failed to place display copy: {error}")
    })
}

fn build_copy(original: &Path, mime_type: &str) -> Result<(PathBuf, DisplayCopy), String> {
    let destination = copy_path(original)
        .ok_or_else(|| format!("{} is not a stored attachment", original.display()))?;
    let bytes =
        fs::read(original).map_err(|e| format!("Cannot read {}: {e}", original.display()))?;
    let (_, copy) = prepare(&bytes, mime_type)?;
    write_copy(&destination, &copy)?;
    Ok((destination, copy))
}

pub fn ensure_copy(original: &Path, mime_type: &str) -> Result<PathBuf, String> {
    let destination = copy_path(original)
        .ok_or_else(|| format!("{} is not a stored attachment", original.display()))?;
    if destination.is_file() {
        return Ok(destination);
    }
    let _serial = BUILD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if destination.is_file() {
        return Ok(destination);
    }
    if failures().contains(&destination) {
        return Err("an earlier attempt to decode this file failed".to_string());
    }
    let started = std::time::Instant::now();
    let (destination, copy) = match build_copy(original, mime_type) {
        Ok(built) => built,
        Err(error) => {
            failures().insert(destination);
            return Err(error);
        }
    };
    log::info!(
        "display copy {} {}x{} {}B in {} ms",
        destination.display(),
        copy.width,
        copy.height,
        copy.jpeg.len(),
        started.elapsed().as_millis()
    );
    Ok(destination)
}

pub fn open_for_analysis(path: &Path) -> Result<DynamicImage, String> {
    let mime_type = crate::commands::ingest::mime_type_from_extension(path);
    let source = if needs_display_copy(mime_type) {
        ensure_copy(path, mime_type)?
    } else {
        path.to_path_buf()
    };
    image::open(&source).map_err(|e| format!("Failed to open image: {e}"))
}
