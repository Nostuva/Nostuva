use std::path::Path;

use crate::sync::protocol::ProtocolError;

pub const MIN_FREE_AFTER_TRANSFER: u64 = 256 * 1024 * 1024;

pub trait DiskSpace: Send + Sync {
    fn available_bytes(&self, path: &Path) -> std::io::Result<u64>;
}

pub struct HostDisk;

impl DiskSpace for HostDisk {
    #[cfg(unix)]
    #[allow(clippy::useless_conversion)]
    fn available_bytes(&self, path: &Path) -> std::io::Result<u64> {
        use std::os::unix::ffi::OsStrExt;

        let existing = nearest_existing(path);
        let c_path = std::ffi::CString::new(existing.as_os_str().as_bytes())
            .map_err(|_| std::io::Error::from(std::io::ErrorKind::InvalidInput))?;
        let mut stats = std::mem::MaybeUninit::<libc::statvfs>::zeroed();
        let status = unsafe { libc::statvfs(c_path.as_ptr(), stats.as_mut_ptr()) };
        if status != 0 {
            return Err(std::io::Error::last_os_error());
        }
        // statvfs field widths differ per platform (u32 on macOS and 32-bit Android)
        let stats = unsafe { stats.assume_init() };
        Ok(u64::from(stats.f_bavail).saturating_mul(u64::from(stats.f_frsize)))
    }

    #[cfg(not(unix))]
    fn available_bytes(&self, _path: &Path) -> std::io::Result<u64> {
        Ok(u64::MAX)
    }
}

#[cfg(unix)]
fn nearest_existing(path: &Path) -> &Path {
    path.ancestors()
        .find(|candidate| candidate.exists())
        .unwrap_or_else(|| Path::new("/"))
}

pub fn require_room(
    disk: &dyn DiskSpace,
    folder: &Path,
    needed: u64,
    reserve: u64,
) -> Result<(), ProtocolError> {
    let available = disk.available_bytes(folder)?;
    let wanted = needed.saturating_add(reserve);
    if available >= wanted {
        return Ok(());
    }
    Err(ProtocolError::DiskFull(format!(
        "{needed} bytes are still to arrive and {reserve} bytes must stay free, but only {available} bytes are available"
    )))
}
