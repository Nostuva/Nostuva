use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageError {
    Busy,
    Cancelled,
    CleanupUnconfirmed,
    Failed(String),
}

impl From<String> for PageError {
    fn from(value: String) -> Self {
        Self::Failed(value)
    }
}

impl From<&str> for PageError {
    fn from(value: &str) -> Self {
        Self::Failed(value.into())
    }
}

impl fmt::Display for PageError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Busy => formatter.write_str("Page address lookup is busy"),
            Self::Cancelled => formatter.write_str("Page fetch cancelled"),
            Self::CleanupUnconfirmed => formatter.write_str("Page cleanup could not be confirmed"),
            Self::Failed(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for PageError {}

impl From<crate::address::AddressError> for PageError {
    fn from(value: crate::address::AddressError) -> Self {
        match value {
            crate::address::AddressError::Busy => Self::Busy,
            other => Self::Failed(other.to_string()),
        }
    }
}

pub(crate) fn request_error(error: reqwest::Error, message: &str) -> PageError {
    let mut cause: Option<&(dyn std::error::Error + 'static)> = Some(&error);
    while let Some(current) = cause {
        if matches!(
            current.downcast_ref::<crate::address::AddressError>(),
            Some(crate::address::AddressError::Busy)
        ) {
            return PageError::Busy;
        }
        cause = current.source();
    }
    PageError::Failed(message.into())
}
