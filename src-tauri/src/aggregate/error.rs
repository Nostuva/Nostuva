use std::fmt;

#[derive(Debug)]
pub enum AggregateError {
    UnsupportedFormat {
        found: u32,
        supported: u32,
    },
    WrongKind {
        found: String,
        expected: &'static str,
    },
    TooLarge {
        bytes: usize,
        limit: usize,
    },
    Malformed(String),
    NotCanonical,
    Invalid(String),
    ForeignKeysDisabled,
    SlugTaken {
        slug: String,
        local_space_id: String,
    },
    Database(sqlx::Error),
}

impl AggregateError {
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::Invalid(message.into())
    }
}

impl fmt::Display for AggregateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedFormat { found, supported } => {
                write!(
                    f,
                    "unsupported format {found}, this build reads {supported}"
                )
            }
            Self::WrongKind { found, expected } => {
                write!(f, "package kind {found:?}, expected {expected:?}")
            }
            Self::TooLarge { bytes, limit } => {
                write!(f, "package is {bytes} bytes, limit is {limit}")
            }
            Self::Malformed(message) => write!(f, "malformed package: {message}"),
            Self::NotCanonical => write!(f, "package is not in canonical form"),
            Self::Invalid(message) => write!(f, "invalid package: {message}"),
            Self::ForeignKeysDisabled => write!(f, "foreign key enforcement is off"),
            Self::SlugTaken {
                slug,
                local_space_id,
            } => {
                write!(f, "slug {slug:?} is used by local space {local_space_id}")
            }
            Self::Database(error) => write!(f, "database error: {error}"),
        }
    }
}

impl std::error::Error for AggregateError {}

impl From<sqlx::Error> for AggregateError {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}
