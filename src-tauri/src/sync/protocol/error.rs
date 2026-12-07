use std::fmt;

#[derive(Debug)]
pub enum ProtocolError {
    Io(String),
    Timeout,
    FrameTooLarge(usize),
    Malformed(String),
    Unexpected(&'static str),
    Unsupported(String),
    SameDevice,
    PeerFault { code: String, message: String },
    Limit(String),
    DiskFull(String),
    Local(String),
}

impl fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(message) => write!(f, "sync stream failed: {message}"),
            Self::Timeout => f.write_str("the other device stopped answering"),
            Self::FrameTooLarge(len) => write!(f, "a sync frame of {len} bytes exceeds the limit"),
            Self::Malformed(message) => write!(f, "malformed sync frame: {message}"),
            Self::Unexpected(expected) => write!(f, "expected {expected} from the other device"),
            Self::Unsupported(message) => write!(f, "{message}"),
            Self::SameDevice => f.write_str(
                "the other device has the same device identity as this one, so versions could not be told apart",
            ),
            Self::PeerFault { code, message } => write!(f, "the other device reported {code}: {message}"),
            Self::Limit(message) => write!(f, "sync limit exceeded: {message}"),
            Self::DiskFull(message) => write!(f, "not enough free disk space: {message}"),
            Self::Local(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for ProtocolError {}

impl From<std::io::Error> for ProtocolError {
    fn from(error: std::io::Error) -> Self {
        if error.kind() == std::io::ErrorKind::StorageFull {
            return Self::DiskFull(error.to_string());
        }
        Self::Io(error.to_string())
    }
}

impl From<sqlx::Error> for ProtocolError {
    fn from(error: sqlx::Error) -> Self {
        Self::Local(format!("database error: {error}"))
    }
}
