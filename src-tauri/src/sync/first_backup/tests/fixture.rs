use std::fs;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use sqlx::SqlitePool;
use tempfile::TempDir;

use crate::sync::first_backup::coordinator::{self, FirstBackupContext, Outcome};
use crate::sync::first_backup::destination::{Destination, FileDestination};
use crate::sync::first_backup::error::FirstBackupError;
use crate::testing;

pub const PASSWORD: &str = "synthetic-first-sync-password";
const ATTACHMENT: &[u8] = b"synthetic attachment payload";

pub fn plenty_of_space(_: &Path) -> Option<u64> {
    Some(u64::MAX)
}

pub struct Library {
    _root: TempDir,
    pub pool: SqlitePool,
    pub db_path: PathBuf,
    pub attachments: PathBuf,
    pub config: PathBuf,
    pub work: PathBuf,
    pub saved: PathBuf,
}

impl Library {
    pub async fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let db_path = root.path().join("live.db");
        let pool = testing::migrated_pool_with_history(&db_path).await;
        let library = Self {
            attachments: root.path().join("attachments"),
            config: root.path().join("config"),
            work: root.path().join("cache/first-sync-backup"),
            saved: root.path().join("chosen/backup.nostuva"),
            db_path,
            pool,
            _root: root,
        };
        fs::create_dir_all(&library.attachments).unwrap();
        fs::create_dir_all(&library.config).unwrap();
        fs::create_dir_all(library.saved.parent().unwrap()).unwrap();
        library.add_memory_with_attachment().await;
        library
    }

    async fn add_memory_with_attachment(&self) {
        fs::write(self.attachments.join("photo.bin"), ATTACHMENT).unwrap();
        let hash = hex::encode(Sha256::digest(ATTACHMENT));
        self.execute("INSERT INTO memories (id, type, title) VALUES ('m1', 'note', 'Synthetic')")
            .await;
        sqlx::query(
            "INSERT INTO attachments (id, content_hash, mime_type, byte_size, storage_relpath)
             VALUES ('a1', ?, 'image/png', ?, 'photo.bin')",
        )
        .bind(hash)
        .bind(ATTACHMENT.len() as i64)
        .execute(&self.pool)
        .await
        .unwrap();
        self.execute(
            "INSERT INTO memory_attachments (memory_id, attachment_id) VALUES ('m1', 'a1')",
        )
        .await;
    }

    pub async fn execute(&self, sql: &str) {
        sqlx::query(sql).execute(&self.pool).await.unwrap();
    }

    pub fn context(&self) -> FirstBackupContext<'_> {
        self.context_with_space(plenty_of_space)
    }

    pub fn context_with_space(
        &self,
        available_bytes: fn(&Path) -> Option<u64>,
    ) -> FirstBackupContext<'_> {
        FirstBackupContext {
            pool: &self.pool,
            db_path: &self.db_path,
            attachments: &self.attachments,
            work: &self.work,
            config: &self.config,
            available_bytes,
        }
    }

    pub fn file_destination(&self) -> FileDestination {
        FileDestination::with_space_probe(self.saved.clone(), plenty_of_space)
    }

    pub async fn back_up(&self) -> Result<Outcome, FirstBackupError> {
        let destination = self.file_destination();
        coordinator::create(&self.context(), PASSWORD, || async move {
            Ok(Some(destination))
        })
        .await
    }

    pub fn start_pending_restore(&self) {
        fs::create_dir_all(self.config.join("import-pending")).unwrap();
    }
}

pub struct BreaksAfterWriting {
    pub inner: FileDestination,
    pub damage: Damage,
}

pub enum Damage {
    InterruptedCopy,
    TruncatedOnDisk,
}

impl Destination for BreaksAfterWriting {
    fn location(&self) -> String {
        self.inner.location()
    }

    fn write(&self, from: &Path) -> Result<(), FirstBackupError> {
        match self.damage {
            Damage::InterruptedCopy => {
                let half = fs::read(from).unwrap();
                let partial = format!("{}.partial", self.inner.location());
                fs::write(partial, &half[..half.len() / 2]).unwrap();
                Err(FirstBackupError::Destination(
                    "connection to the drive was lost".into(),
                ))
            }
            Damage::TruncatedOnDisk => {
                self.inner.write(from)?;
                let saved = fs::read(self.inner.location()).unwrap();
                fs::write(self.inner.location(), &saved[..saved.len() - 40]).unwrap();
                Ok(())
            }
        }
    }

    fn read_back(&self, to: &Path) -> Result<(), FirstBackupError> {
        self.inner.read_back(to)
    }

    fn discard(&self) -> bool {
        self.inner.discard()
    }
}

pub fn exists(path: &Path) -> bool {
    path.exists()
}
