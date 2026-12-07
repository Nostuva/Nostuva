use std::fmt;

use super::gate::Blocker;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FirstBackupError {
    PasswordRequired,
    Blocked(Blocker),
    SyncRunning,
    LowDisk {
        required: u64,
        available: Option<u64>,
    },
    Archive(String),
    Destination(String),
    WrongPassword,
    Verification(String),
    Marker(String),
}

impl fmt::Display for FirstBackupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PasswordRequired => f.write_str("Choose a password for the backup."),
            Self::Blocked(blocker) => write!(f, "{blocker}"),
            Self::SyncRunning => f.write_str("Stop sync before creating a new backup."),
            Self::LowDisk {
                required,
                available: Some(available),
            } => write!(
                f,
                "Not enough free space for the backup: about {} MB needed, {} MB available.",
                required.div_ceil(1_000_000),
                available / 1_000_000
            ),
            Self::LowDisk {
                required,
                available: None,
            } => write!(
                f,
                "Not enough free space for the backup: about {} MB needed.",
                required.div_ceil(1_000_000)
            ),
            Self::Archive(reason) => write!(f, "Could not build the backup: {reason}"),
            Self::Destination(reason) => write!(f, "Could not save the backup: {reason}"),
            Self::WrongPassword => f.write_str("That password does not open the backup."),
            Self::Verification(reason) => {
                write!(f, "The saved backup did not pass verification: {reason}")
            }
            Self::Marker(reason) => f.write_str(reason),
        }
    }
}

impl std::error::Error for FirstBackupError {}

impl From<FirstBackupError> for String {
    fn from(error: FirstBackupError) -> Self {
        error.to_string()
    }
}
