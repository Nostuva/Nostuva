use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use sqlx::Row;
use tauri::{AppHandle, Manager};

use crate::commands::ingest::get_attachment_info;
use crate::db;

pub(crate) const OPEN_CACHE_DIR: &str = "opened-attachments";
const OPENED_COPY_LIFETIME: Duration = Duration::from_secs(24 * 60 * 60);

const WINDOWS_RESERVED_STEMS: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

fn windows_safe_name(name: &OsStr) -> OsString {
    let replaced: String = name
        .to_string_lossy()
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = replaced.trim_end_matches(['.', ' ']);
    let stem = trimmed.split('.').next().unwrap_or_default();
    let reserved = WINDOWS_RESERVED_STEMS
        .iter()
        .any(|reserved| reserved.eq_ignore_ascii_case(stem));
    if trimmed.is_empty() || reserved {
        OsString::from(format!("_{trimmed}"))
    } else {
        OsString::from(trimmed)
    }
}

pub(super) fn openable_name(name: &OsStr) -> OsString {
    if cfg!(windows) {
        windows_safe_name(name)
    } else {
        name.to_os_string()
    }
}

fn open_copy_path(
    cache_dir: &Path,
    attachment_id: &str,
    original_name: Option<&str>,
    stored_path: &Path,
) -> PathBuf {
    let stored_name = stored_path.file_name().unwrap_or_default();
    let name = original_name
        .and_then(|name| Path::new(name).file_name())
        .filter(|name| !name.is_empty())
        .unwrap_or(stored_name);

    let mut target = cache_dir.join(attachment_id).join(openable_name(name));
    if target.extension().is_none() {
        if let Some(extension) = stored_path.extension() {
            target.set_extension(extension);
        }
    }
    target
}

fn prune_opened_copies(cache_dir: &Path, keep: &Path) {
    let Ok(entries) = fs::read_dir(cache_dir) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.path() == keep {
            continue;
        }
        let expired = entry
            .metadata()
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|modified| SystemTime::now().duration_since(modified).ok())
            .is_some_and(|age| age > OPENED_COPY_LIFETIME);
        if expired {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

pub(crate) async fn original_name(
    app: &AppHandle,
    attachment_id: &str,
) -> Result<Option<String>, String> {
    let pool = db::get_pool(app)?;
    let row = sqlx::query("SELECT original_name FROM attachments WHERE id = ?")
        .bind(attachment_id)
        .fetch_optional(&pool)
        .await
        .map_err(|e| format!("Failed to query attachment: {e}"))?;
    Ok(row.and_then(|row| row.get("original_name")))
}

fn checked_id(attachment_id: &str) -> Result<(), String> {
    if attachment_id.is_empty() || !attachment_id.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("Invalid attachment ID".to_string());
    }
    Ok(())
}

async fn opened_copy(app: &AppHandle, attachment_id: &str) -> Result<(PathBuf, String), String> {
    checked_id(attachment_id)?;
    let (stored_path, mime_type) = get_attachment_info(app, attachment_id).await?;
    let name = original_name(app, attachment_id).await?;
    let cache_dir = app
        .path()
        .app_cache_dir()
        .map_err(|e| format!("Failed to get cache dir: {e}"))?
        .join(OPEN_CACHE_DIR);
    let target = open_copy_path(&cache_dir, attachment_id, name.as_deref(), &stored_path);

    if let Some(parent) = target.parent() {
        prune_opened_copies(&cache_dir, parent);
        fs::create_dir_all(parent).map_err(|e| format!("Failed to prepare opened copy: {e}"))?;
    }
    let mime = super::media_details::file_mime(&target, &mime_type);
    let clean = super::media_details::clean_copies(app)?;
    let output = target.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        if clean && (mime.starts_with("image/") || mime.starts_with("video/")) {
            let bytes = super::media_details::read_original(&stored_path)?;
            let bytes = crate::media::location::clean(bytes, &mime)?;
            fs::write(output, bytes)
                .map_err(|error| format!("Failed to copy attachment: {error}"))?;
        } else {
            fs::copy(stored_path, output)
                .map_err(|error| format!("Failed to copy attachment: {error}"))?;
        }
        Ok(())
    })
    .await
    .map_err(|error| error.to_string())??;
    Ok((target, mime_type))
}

#[tauri::command]
pub async fn attachments_open(app: AppHandle, attachment_id: String) -> Result<(), String> {
    let (target, mime_type) = opened_copy(&app, &attachment_id).await?;
    log::info!("opening attachment={attachment_id} mime={mime_type}");
    #[cfg(target_os = "ios")]
    {
        let _ = mime_type;
        super::share::apple_share(&app, &target).await
    }
    #[cfg(not(target_os = "ios"))]
    open_with_default_app(&target, &mime_type)
}

#[tauri::command]
pub async fn attachments_reveal(app: AppHandle, attachment_id: String) -> Result<(), String> {
    let (target, _) = opened_copy(&app, &attachment_id).await?;
    log::info!("revealing attachment={attachment_id}");
    reveal(&target)
}

#[tauri::command]
pub async fn attachments_copy_image(app: AppHandle, attachment_id: String) -> Result<(), String> {
    checked_id(&attachment_id)?;
    let (stored_path, _) = get_attachment_info(&app, &attachment_id).await?;
    let pixels = tauri::async_runtime::spawn_blocking(move || {
        crate::media::display::open_for_analysis(&stored_path).map(|image| image.to_rgba8())
    })
    .await
    .map_err(|e| format!("Failed to decode image: {e}"))??;
    let (width, height) = pixels.dimensions();
    write_clipboard_image(&app, pixels.into_raw(), width, height)
}

#[cfg(desktop)]
fn write_clipboard_image(
    app: &AppHandle,
    rgba: Vec<u8>,
    width: u32,
    height: u32,
) -> Result<(), String> {
    use tauri_plugin_clipboard_manager::ClipboardExt;
    app.clipboard()
        .write_image(&tauri::image::Image::new_owned(rgba, width, height))
        .map_err(|e| format!("Failed to copy image: {e}"))
}

#[cfg(not(desktop))]
fn write_clipboard_image(
    _app: &AppHandle,
    _rgba: Vec<u8>,
    _width: u32,
    _height: u32,
) -> Result<(), String> {
    Err("Copying images is not supported on this platform".to_string())
}

#[cfg(desktop)]
fn reveal(path: &Path) -> Result<(), String> {
    tauri_plugin_opener::reveal_item_in_dir(path).map_err(|e| format!("Failed to show file: {e}"))
}

#[cfg(not(desktop))]
fn reveal(_path: &Path) -> Result<(), String> {
    Err("Showing files is not supported on this platform".to_string())
}

#[cfg(desktop)]
fn open_with_default_app(path: &Path, _mime_type: &str) -> Result<(), String> {
    open::that_detached(path).map_err(|e| format!("Failed to open attachment: {e}"))
}

#[cfg(target_os = "android")]
fn open_with_default_app(path: &Path, mime_type: &str) -> Result<(), String> {
    crate::android_jni::open_file(path, mime_type)
}

#[cfg(not(any(desktop, target_os = "android", target_os = "ios")))]
fn open_with_default_app(_path: &Path, _mime_type: &str) -> Result<(), String> {
    Err("Opening attachments is not supported on this platform".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_keeps_the_original_name_inside_the_attachment_folder() {
        let target = open_copy_path(
            Path::new("/cache"),
            "ab12",
            Some("Quarterly report.pdf"),
            Path::new("/data/ab/cd/abcd.pdf"),
        );
        assert_eq!(target, Path::new("/cache/ab12/Quarterly report.pdf"));
    }

    #[test]
    fn copy_never_escapes_through_the_original_name() {
        let target = open_copy_path(
            Path::new("/cache"),
            "ab12",
            Some("../../etc/passwd"),
            Path::new("/data/ab/cd/abcd.bin"),
        );
        assert_eq!(target, Path::new("/cache/ab12/passwd.bin"));
    }

    #[test]
    fn windows_names_lose_forbidden_characters() {
        let safe = |name: &str| {
            windows_safe_name(OsStr::new(name))
                .to_string_lossy()
                .into_owned()
        };
        assert_eq!(safe("Screenshot 09:12?.png"), "Screenshot 09_12_.png");
        assert_eq!(safe("a<b>c|d*e\"f.txt"), "a_b_c_d_e_f.txt");
        assert_eq!(safe("report. "), "report");
        assert_eq!(safe("fine name.pdf"), "fine name.pdf");
    }

    #[test]
    fn windows_names_avoid_device_names() {
        let safe = |name: &str| {
            windows_safe_name(OsStr::new(name))
                .to_string_lossy()
                .into_owned()
        };
        assert_eq!(safe("con.txt"), "_con.txt");
        assert_eq!(safe("NUL"), "_NUL");
        assert_eq!(safe("Lpt3.tar.gz"), "_Lpt3.tar.gz");
        assert_eq!(safe("console.txt"), "console.txt");
        assert_eq!(safe("..."), "_");
    }

    #[test]
    fn copy_falls_back_to_the_stored_name() {
        let target = open_copy_path(
            Path::new("/cache"),
            "ab12",
            Some(".."),
            Path::new("/data/ab/cd/abcd.png"),
        );
        assert_eq!(target, Path::new("/cache/ab12/abcd.png"));
    }

    #[test]
    fn copies_older_than_a_day_are_removed_and_the_one_being_opened_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("old");
        let fresh = dir.path().join("fresh");
        let current = dir.path().join("current");
        for folder in [&old, &fresh, &current] {
            fs::create_dir_all(folder).unwrap();
            fs::write(folder.join("file.mkv"), b"x").unwrap();
        }
        let two_days_ago = SystemTime::now() - Duration::from_secs(2 * 24 * 60 * 60);
        for folder in [&old, &current] {
            fs::File::open(folder)
                .unwrap()
                .set_modified(two_days_ago)
                .unwrap();
        }

        prune_opened_copies(dir.path(), &current);

        assert!(!old.exists());
        assert!(fresh.exists());
        assert!(current.exists());
    }
}
