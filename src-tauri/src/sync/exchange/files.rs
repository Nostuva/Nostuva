use std::path::{Component, Path, PathBuf};

use tokio::fs::{File, OpenOptions};
use tokio::io::{AsyncSeekExt, AsyncWriteExt};

use crate::sync::protocol::ProtocolError;

const SYNC_DIR: &str = "sync";
const PARTIAL_DIR: &str = "partial";
const WRITES_PER_SYNC: u32 = 16;

pub fn safe_join(root: &Path, relpath: &str) -> Result<PathBuf, ProtocolError> {
    let relative = Path::new(relpath);
    let plain = relative
        .components()
        .all(|component| matches!(component, Component::Normal(_)));
    if relpath.is_empty() || !plain {
        return Err(ProtocolError::Local(format!(
            "{relpath:?} is not a path inside the attachments folder"
        )));
    }
    Ok(root.join(relative))
}

pub fn resolve_inside(root: &Path, relpath: &str) -> Result<PathBuf, ProtocolError> {
    let path = safe_join(root, relpath)?;
    ensure_no_symlinks(root, &path)?;
    Ok(path)
}

pub fn ensure_no_symlinks(root: &Path, path: &Path) -> Result<(), ProtocolError> {
    let relative = path.strip_prefix(root).map_err(|_| {
        ProtocolError::Local(format!(
            "{} is outside the attachments folder",
            path.display()
        ))
    })?;
    let mut current = root.to_path_buf();
    for component in relative.components() {
        current.push(component);
        match std::fs::symlink_metadata(&current) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                return Err(ProtocolError::Local(format!(
                    "{} is a symbolic link, which sync does not follow",
                    current.display()
                )))
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error.into()),
        }
    }
    Ok(())
}

pub fn partial_dir(root: &Path) -> PathBuf {
    root.join(SYNC_DIR).join(PARTIAL_DIR)
}

fn writable_options() -> OpenOptions {
    let mut options = OpenOptions::new();
    options.write(true).create(true);
    #[cfg(unix)]
    options.custom_flags(libc::O_NOFOLLOW);
    options
}

pub async fn open_regular_for_reading(path: &Path) -> Result<File, ProtocolError> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    options.custom_flags(libc::O_NOFOLLOW);
    let file = options.open(path).await?;
    if !file.metadata().await?.is_file() {
        return Err(ProtocolError::Local(format!(
            "{} is not a regular file",
            path.display()
        )));
    }
    Ok(file)
}

pub struct StagedFile {
    path: PathBuf,
    file: File,
    writes_since_sync: u32,
}

impl StagedFile {
    pub async fn create(path: PathBuf) -> Result<Self, ProtocolError> {
        let mut staged = Self::open(path).await?;
        staged.reset().await?;
        Ok(staged)
    }

    pub async fn resume(path: PathBuf, keep_len: u64) -> Result<Self, ProtocolError> {
        let mut staged = Self::open(path).await?;
        staged.file.set_len(keep_len).await?;
        staged.file.seek(std::io::SeekFrom::Start(keep_len)).await?;
        Ok(staged)
    }

    async fn open(path: PathBuf) -> Result<Self, ProtocolError> {
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        let file = writable_options().open(&path).await?;
        Ok(Self {
            path,
            file,
            writes_since_sync: 0,
        })
    }

    pub async fn reset(&mut self) -> Result<(), ProtocolError> {
        self.file.set_len(0).await?;
        self.file.seek(std::io::SeekFrom::Start(0)).await?;
        self.writes_since_sync = 0;
        Ok(())
    }

    pub async fn write(&mut self, bytes: &[u8]) -> Result<(), ProtocolError> {
        self.file.write_all(bytes).await?;
        self.writes_since_sync += 1;
        if self.writes_since_sync >= WRITES_PER_SYNC {
            self.writes_since_sync = 0;
            self.file.flush().await?;
            self.file.sync_data().await?;
        }
        Ok(())
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub async fn make_durable(&mut self) -> Result<(), ProtocolError> {
        self.file.flush().await?;
        self.file.sync_all().await?;
        Ok(())
    }

    pub async fn settle_quietly(&mut self) {
        let _ = self.file.flush().await;
        let _ = self.file.sync_data().await;
    }
}

pub async fn publish(root: &Path, staged: &Path, destination: &Path) -> Result<(), ProtocolError> {
    ensure_no_symlinks(root, destination)?;
    let parent = destination
        .parent()
        .ok_or_else(|| ProtocolError::Local("destination has no folder".to_string()))?
        .to_path_buf();
    tokio::fs::create_dir_all(&parent).await?;
    ensure_no_symlinks(root, &parent)?;
    tokio::fs::rename(staged, destination).await?;
    sync_directory(&parent).await
}

#[cfg(unix)]
async fn sync_directory(dir: &Path) -> Result<(), ProtocolError> {
    let handle = File::open(dir).await?;
    handle.sync_all().await?;
    Ok(())
}

#[cfg(not(unix))]
async fn sync_directory(_dir: &Path) -> Result<(), ProtocolError> {
    Ok(())
}

pub async fn file_exists_with_len(path: &Path, expected_len: u64) -> bool {
    match tokio::fs::symlink_metadata(path).await {
        Ok(metadata) => metadata.is_file() && metadata.len() == expected_len,
        Err(_) => false,
    }
}
