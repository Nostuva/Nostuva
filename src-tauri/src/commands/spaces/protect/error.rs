use std::fmt;

use crate::aggregate::AggregateError;
use crate::vault::VaultError;

#[derive(Debug)]
pub enum ProtectError {
    UnknownSpace(String),
    Conflicts(Vec<super::ProtectionConflict>),
    Files(String),
    ChecksumMismatch { attachment_id: String },
    ChangedDuringProtection,
    HeldFileLocked,
    RestoreUnfinished,
    CheckpointIncomplete,
    Database(String),
    Vault(VaultError),
    Aggregate(AggregateError),
    Crypto(String),
}

impl fmt::Display for ProtectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Conflicts(conflicts) => write!(f, "Resolve conflicts in {} before protecting this space. Nothing was changed.", conflicts.iter().map(|item| item.title.as_str()).collect::<Vec<_>>().join(", ")),
            Self::UnknownSpace(id) => write!(f, "Space {id} does not exist"),
            Self::Files(message) => write!(f, "File operation failed: {message}"),
            Self::ChecksumMismatch { attachment_id } => write!(
                f,
                "Attachment {attachment_id} does not match its checksum; nothing was protected"
            ),
            Self::ChangedDuringProtection => write!(
                f,
                "The library changed while the space was being protected; nothing was changed, try again"
            ),
            Self::HeldFileLocked => write!(f, "{}", crate::vault_write::HELD_FILE_LOCKED_MESSAGE),
            Self::RestoreUnfinished => write!(
                f,
                "Some files of this space are still being restored. Finish with the old password first. Nothing was changed."
            ),
            Self::CheckpointIncomplete => write!(
                f,
                "The protection is committed but the write-ahead log could not be emptied yet; it finishes on the next start"
            ),
            Self::Database(message) => write!(f, "Database error: {message}"),
            Self::Vault(error) => write!(f, "Sealing failed: {error}"),
            Self::Aggregate(error) => write!(f, "Reading the space failed: {error}"),
            Self::Crypto(message) => write!(f, "Cryptography failed: {message}"),
        }
    }
}

impl std::error::Error for ProtectError {}

impl From<sqlx::Error> for ProtectError {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error.to_string())
    }
}

impl From<VaultError> for ProtectError {
    fn from(error: VaultError) -> Self {
        Self::Vault(error)
    }
}

impl From<AggregateError> for ProtectError {
    fn from(error: AggregateError) -> Self {
        Self::Aggregate(error)
    }
}

impl From<std::io::Error> for ProtectError {
    fn from(error: std::io::Error) -> Self {
        Self::Files(error.to_string())
    }
}

impl From<String> for ProtectError {
    fn from(message: String) -> Self {
        Self::Files(message)
    }
}

pub type ProtectResult<T> = Result<T, ProtectError>;

#[derive(Debug, serde::Serialize)]
pub struct ProtectFailure {
    pub message: String,
    pub conflicts: Vec<super::ProtectionConflict>,
}

impl From<String> for ProtectFailure {
    fn from(message: String) -> Self {
        Self {
            message,
            conflicts: Vec::new(),
        }
    }
}

impl From<ProtectError> for ProtectFailure {
    fn from(error: ProtectError) -> Self {
        let message = error.to_string();
        let conflicts = match error {
            ProtectError::Conflicts(conflicts) => conflicts,
            _ => Vec::new(),
        };
        Self { message, conflicts }
    }
}
