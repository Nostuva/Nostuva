use std::path::Path;

use sqlx::SqlitePool;

use super::error::FirstBackupError;

const WORKING_COPIES: u64 = 4;
const HEADROOM_BYTES: u64 = 64 * 1024 * 1024;

#[cfg(unix)]
#[allow(clippy::unnecessary_cast)]
pub fn available_bytes(path: &Path) -> Option<u64> {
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
pub fn available_bytes(_path: &Path) -> Option<u64> {
    None
}

pub async fn library_bytes(pool: &SqlitePool) -> Result<u64, FirstBackupError> {
    let page_bytes: i64 = sqlx::query_scalar(
        "SELECT (SELECT page_count FROM pragma_page_count) * (SELECT page_size FROM pragma_page_size)",
    )
    .fetch_one(pool)
    .await
    .map_err(|e| FirstBackupError::Archive(e.to_string()))?;
    let file_bytes: i64 = sqlx::query_scalar(
        "SELECT COALESCE((SELECT SUM(byte_size) FROM attachments), 0)
              + COALESCE((SELECT SUM(byte_size) FROM attachment_thumbs), 0)
              + COALESCE((SELECT SUM(ciphertext_len) FROM vault_objects), 0)",
    )
    .fetch_one(pool)
    .await
    .map_err(|e| FirstBackupError::Archive(e.to_string()))?;
    Ok(page_bytes.max(0) as u64 + file_bytes.max(0) as u64)
}

pub fn working_space_needed(library_bytes: u64) -> u64 {
    library_bytes
        .saturating_mul(WORKING_COPIES)
        .saturating_add(HEADROOM_BYTES)
}

pub fn ensure_room(available: Option<u64>, required: u64) -> Result<(), FirstBackupError> {
    match available {
        Some(available) if available < required => Err(FirstBackupError::LowDisk {
            required,
            available: Some(available),
        }),
        _ => Ok(()),
    }
}
