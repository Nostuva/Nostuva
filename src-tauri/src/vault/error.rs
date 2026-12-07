use std::fmt;

#[derive(Debug)]
pub enum VaultError {
    UnsupportedFormat { found: u32, supported: u32 },
    KdfOutOfBounds(&'static str),
    PasswordLength,
    InvalidDescriptor(&'static str),
    WrongPassword,
    InvalidBlob(&'static str),
    InvalidObject(&'static str),
    InvalidHeader(String),
    InvalidGcList(&'static str),
    WrongSpace,
    TooLarge { bytes: u64, limit: u64 },
    AuthenticationFailed,
    ContentMismatch,
    Aggregate(crate::aggregate::AggregateError),
    Io(std::io::Error),
    DescriptorMismatch,
    BlobConflict,
    UnknownSpace,
    Database(sqlx::Error),
}

impl VaultError {
    pub fn header(message: impl Into<String>) -> Self {
        Self::InvalidHeader(message.into())
    }
}

impl fmt::Display for VaultError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedFormat { found, supported } => {
                write!(
                    f,
                    "unsupported vault format {found}, this build reads {supported}"
                )
            }
            Self::KdfOutOfBounds(what) => {
                write!(f, "key derivation parameter out of bounds: {what}")
            }
            Self::PasswordLength => write!(f, "password length is outside the accepted range"),
            Self::InvalidDescriptor(what) => write!(f, "invalid space descriptor: {what}"),
            Self::WrongPassword => write!(f, "wrong password or altered space descriptor"),
            Self::InvalidBlob(what) => write!(f, "invalid sealed blob: {what}"),
            Self::InvalidObject(what) => write!(f, "invalid sealed object: {what}"),
            Self::InvalidHeader(what) => write!(f, "invalid sealed header: {what}"),
            Self::InvalidGcList(what) => write!(f, "invalid garbage collection list: {what}"),
            Self::WrongSpace => write!(f, "the data belongs to a different space"),
            Self::TooLarge { bytes, limit } => {
                write!(f, "{bytes} bytes exceeds the limit of {limit}")
            }
            Self::AuthenticationFailed => {
                write!(f, "authentication failed: wrong key or altered data")
            }
            Self::ContentMismatch => {
                write!(f, "the file does not match its recorded checksum")
            }
            Self::Aggregate(error) => write!(f, "{error}"),
            Self::Io(error) => write!(f, "i/o error: {error}"),
            Self::DescriptorMismatch => {
                write!(f, "a different descriptor is already stored for this space")
            }
            Self::BlobConflict => write!(f, "a different blob is already stored under this id"),
            Self::UnknownSpace => write!(f, "no descriptor is stored for this space"),
            Self::Database(error) => write!(f, "database error: {error}"),
        }
    }
}

impl std::error::Error for VaultError {}

impl From<crate::aggregate::AggregateError> for VaultError {
    fn from(error: crate::aggregate::AggregateError) -> Self {
        Self::Aggregate(error)
    }
}

impl From<std::io::Error> for VaultError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<sqlx::Error> for VaultError {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}
