use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use super::disk;
use super::error::FirstBackupError;

pub trait Destination: Send {
    fn location(&self) -> String;
    fn write(&self, from: &Path) -> Result<(), FirstBackupError>;
    fn read_back(&self, to: &Path) -> Result<(), FirstBackupError>;
    /// Removes what the last `write` left. Returns whether the chosen location
    /// changed; when it did not, whatever it held before still stands.
    fn discard(&self) -> bool;
}

pub struct FileDestination {
    path: PathBuf,
    available_bytes: fn(&Path) -> Option<u64>,
    replaced: AtomicBool,
}

impl FileDestination {
    pub fn new(path: PathBuf) -> Self {
        Self::with_space_probe(path, disk::available_bytes)
    }

    pub fn with_space_probe(path: PathBuf, available_bytes: fn(&Path) -> Option<u64>) -> Self {
        Self {
            path,
            available_bytes,
            replaced: AtomicBool::new(false),
        }
    }

    fn partial_path(&self) -> PathBuf {
        let mut name = self.path.file_name().unwrap_or_default().to_os_string();
        name.push(".partial");
        self.path.with_file_name(name)
    }

    fn parent(&self) -> Result<&Path, FirstBackupError> {
        self.path
            .parent()
            .ok_or_else(|| FirstBackupError::Destination("the location has no folder".into()))
    }
}

pub(super) fn destination_failure(error: io::Error) -> FirstBackupError {
    FirstBackupError::Destination(error.to_string())
}

pub(super) fn write_failure(
    error: io::Error,
    required: u64,
    available: Option<u64>,
) -> FirstBackupError {
    if error.kind() == io::ErrorKind::StorageFull {
        return FirstBackupError::LowDisk {
            required,
            available,
        };
    }
    destination_failure(error)
}

fn copy_durably(from: &Path, to: &Path) -> io::Result<()> {
    fs::copy(from, to)?;
    // Windows flushes only through a handle that may write the file.
    OpenOptions::new().write(true).open(to)?.sync_all()
}

impl Destination for FileDestination {
    fn location(&self) -> String {
        self.path.to_string_lossy().into_owned()
    }

    fn write(&self, from: &Path) -> Result<(), FirstBackupError> {
        self.replaced.store(false, Ordering::SeqCst);
        let parent = self.parent()?;
        let size = fs::metadata(from).map_err(destination_failure)?.len();
        disk::ensure_room((self.available_bytes)(parent), size)?;
        let partial = self.partial_path();
        let failure = |error| write_failure(error, size, (self.available_bytes)(parent));
        let _ = fs::remove_file(&partial);
        let staged = copy_durably(from, &partial).and_then(|()| fs::rename(&partial, &self.path));
        if let Err(error) = staged {
            let _ = fs::remove_file(&partial);
            return Err(failure(error));
        }
        self.replaced.store(true, Ordering::SeqCst);
        crate::vault_files::sync_parent(&self.path).map_err(failure)
    }

    fn read_back(&self, to: &Path) -> Result<(), FirstBackupError> {
        fs::copy(&self.path, to)
            .map(drop)
            .map_err(destination_failure)
    }

    fn discard(&self) -> bool {
        let _ = fs::remove_file(self.partial_path());
        let replaced = self.replaced.load(Ordering::SeqCst);
        if replaced {
            let _ = fs::remove_file(&self.path);
        }
        replaced
    }
}
