use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;

use serde::{de::DeserializeOwned, Serialize};

use super::model::ProfileError;

pub fn lock(directory: &Path) -> Result<File, ProfileError> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder
        .create(directory)
        .map_err(|_| ProfileError::Storage)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(directory, std::fs::Permissions::from_mode(0o700))
            .map_err(|_| ProfileError::Storage)?;
    }
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(directory.join("profile.lock"))
        .map_err(|_| ProfileError::Storage)?;
    file.try_lock().map_err(|error| match error {
        std::fs::TryLockError::WouldBlock => ProfileError::Busy,
        std::fs::TryLockError::Error(_) => ProfileError::Storage,
    })?;
    Ok(file)
}

pub fn read<T: DeserializeOwned>(path: &Path, limit: usize) -> Result<Option<T>, ProfileError> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(ProfileError::Quarantined),
    };
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| ProfileError::Quarantined)?;
    if bytes.len() > limit {
        return Err(ProfileError::Quarantined);
    }
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|_| ProfileError::Quarantined)
}

pub fn write<T: Serialize>(path: &Path, value: &T, limit: usize) -> Result<(), ProfileError> {
    let bytes = serde_json::to_vec(value).map_err(|_| ProfileError::Storage)?;
    if bytes.len() > limit {
        return Err(ProfileError::Limit);
    }
    let directory = path.parent().ok_or(ProfileError::Storage)?;
    let mut temporary =
        tempfile::NamedTempFile::new_in(directory).map_err(|_| ProfileError::Storage)?;
    temporary
        .write_all(&bytes)
        .map_err(|_| ProfileError::Storage)?;
    temporary
        .as_file()
        .sync_all()
        .map_err(|_| ProfileError::Storage)?;
    temporary.persist(path).map_err(|_| ProfileError::Storage)?;
    #[cfg(unix)]
    File::open(directory)
        .and_then(|file| file.sync_all())
        .map_err(|_| ProfileError::Storage)?;
    Ok(())
}
