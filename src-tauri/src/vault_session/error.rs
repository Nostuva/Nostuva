use std::fmt;

use crate::vault::VaultError;

#[derive(Debug)]
pub enum SessionError {
    WrongPassword,
    UnknownSpace,
    Locked,
    Stale,
    NotFound(&'static str),
    Vault(VaultError),
    Database(String),
    Files(String),
    Protect(String),
    Invalid(String),
}

pub type SessionResult<T> = Result<T, SessionError>;

impl fmt::Display for SessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WrongPassword => write!(f, "Invalid password"),
            Self::UnknownSpace => write!(f, "This space does not exist"),
            Self::Locked => write!(f, "This space is locked"),
            Self::Stale => write!(f, "The space was locked again while this was running"),
            Self::NotFound(what) => write!(f, "{what} not found"),
            Self::Vault(error) => write!(f, "{error}"),
            Self::Database(message) => write!(f, "database error: {message}"),
            Self::Files(message) => write!(f, "file error: {message}"),
            Self::Protect(message) => write!(f, "{message}"),
            Self::Invalid(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for SessionError {}

impl From<VaultError> for SessionError {
    fn from(error: VaultError) -> Self {
        match error {
            VaultError::WrongPassword => Self::WrongPassword,
            VaultError::UnknownSpace => Self::UnknownSpace,
            other => Self::Vault(other),
        }
    }
}

impl From<sqlx::Error> for SessionError {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error.to_string())
    }
}

impl From<std::io::Error> for SessionError {
    fn from(error: std::io::Error) -> Self {
        Self::Files(error.to_string())
    }
}

impl From<crate::aggregate::AggregateError> for SessionError {
    fn from(error: crate::aggregate::AggregateError) -> Self {
        Self::Invalid(error.to_string())
    }
}
