use std::fmt;

use crate::aggregate::AggregateError;
use crate::sync::versions::VersionError;
use crate::vault::VaultError;
use crate::vault_session::SessionError;

#[derive(Debug)]
pub enum ResolutionError {
    Version(VersionError),
    Aggregate(AggregateError),
    Session(SessionError),
    Vault(VaultError),
    Database(String),
    UnknownConflict(String),
    ContentUnavailable(&'static str),
    FilesUnavailable { missing: usize },
    CannotCopy(&'static str),
    Invalid(String),
}

pub type ResolutionResult<T> = Result<T, ResolutionError>;

impl fmt::Display for ResolutionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Version(error) => write!(f, "{error}"),
            Self::Aggregate(error) => write!(f, "{error}"),
            Self::Session(error) => write!(f, "{error}"),
            Self::Vault(error) => write!(f, "{error}"),
            Self::Database(message) => write!(f, "database error: {message}"),
            Self::UnknownConflict(id) => write!(f, "conflict {id} does not exist"),
            Self::ContentUnavailable(which) => {
                write!(f, "the {which} version's content is no longer stored")
            }
            Self::FilesUnavailable { missing } => write!(
                f,
                "{missing} file(s) of this version have not arrived on this device yet"
            ),
            Self::CannotCopy(what) => write!(f, "{what} cannot be kept as two copies"),
            Self::Invalid(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for ResolutionError {}

impl From<VersionError> for ResolutionError {
    fn from(error: VersionError) -> Self {
        Self::Version(error)
    }
}

impl From<AggregateError> for ResolutionError {
    fn from(error: AggregateError) -> Self {
        Self::Aggregate(error)
    }
}

impl From<SessionError> for ResolutionError {
    fn from(error: SessionError) -> Self {
        Self::Session(error)
    }
}

impl From<VaultError> for ResolutionError {
    fn from(error: VaultError) -> Self {
        Self::Vault(error)
    }
}

impl From<sqlx::Error> for ResolutionError {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error.to_string())
    }
}
