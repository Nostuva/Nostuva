use std::fmt;

use crate::aggregate::AggregateError;

#[derive(Debug)]
pub enum VersionError {
    Database(sqlx::Error),
    Aggregate(AggregateError),
    InvalidDeviceId(String),
    InvalidVersion(String),
    VersionIdReused { version_id: String },
    UnknownConflict { conflict_id: String },
    StaleConflict { conflict_id: String },
}

impl VersionError {
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::InvalidVersion(message.into())
    }
}

impl fmt::Display for VersionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Database(error) => write!(f, "database error: {error}"),
            Self::Aggregate(error) => write!(f, "{error}"),
            Self::InvalidDeviceId(id) => write!(f, "{id:?} is not a valid device id"),
            Self::InvalidVersion(message) => write!(f, "invalid version: {message}"),
            Self::VersionIdReused { version_id } => {
                write!(
                    f,
                    "version {version_id} arrived again with different metadata"
                )
            }
            Self::UnknownConflict { conflict_id } => {
                write!(f, "conflict {conflict_id} does not exist")
            }
            Self::StaleConflict { conflict_id } => {
                write!(f, "conflict {conflict_id} changed since it was shown")
            }
        }
    }
}

impl std::error::Error for VersionError {}

impl From<sqlx::Error> for VersionError {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}

impl From<AggregateError> for VersionError {
    fn from(error: AggregateError) -> Self {
        Self::Aggregate(error)
    }
}
