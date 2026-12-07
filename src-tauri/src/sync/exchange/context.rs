use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sqlx::SqlitePool;

use super::disk::{DiskSpace, HostDisk, MIN_FREE_AFTER_TRANSFER};
use crate::sync::protocol::{DeviceProfile, Formats, ProtocolError};
use crate::sync::versions::DeviceId;
use crate::vault::{SealedMemory, SealedProfile, SpaceId, UnlockedSpace};

pub const DEFAULT_IDLE_TIMEOUT: Duration = Duration::from_secs(45);

pub enum OpenedBlob {
    Memory(Box<SealedMemory>),
    Profile(Box<SealedProfile>),
}

pub trait VaultSessions: Send + Sync {
    fn unlocked(&self, space: SpaceId) -> Option<Arc<UnlockedSpace>>;
    fn opened(&self, space: SpaceId, blob: OpenedBlob);
}

pub struct AllSpacesLocked;

impl VaultSessions for AllSpacesLocked {
    fn unlocked(&self, _space: SpaceId) -> Option<Arc<UnlockedSpace>> {
        None
    }

    fn opened(&self, _space: SpaceId, _blob: OpenedBlob) {}
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FaultPoint {
    ChunkReceived { total: u64 },
    FilesPublished,
    ProofPlanned,
    AncestryPageReceived,
    VersionsRequested,
    BeforeCommit,
    AfterCommit,
    AfterAck,
}

pub trait Faults: Send + Sync {
    fn reached(&self, point: FaultPoint) -> Result<(), ProtocolError>;
}

pub struct NoFaults;

impl Faults for NoFaults {
    fn reached(&self, _point: FaultPoint) -> Result<(), ProtocolError> {
        Ok(())
    }
}

pub trait PullObserver: Send + Sync {
    fn progress(&self, progress: PullProgress);

    fn roster_changed(&self) {}
}

pub struct NoObserver;

impl PullObserver for NoObserver {
    fn progress(&self, _progress: PullProgress) {}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PullProgress {
    pub done: u32,
    pub total: u32,
}

#[derive(Clone)]
pub struct SyncContext {
    pub pool: SqlitePool,
    pub device: DeviceId,
    pub attachments: PathBuf,
    pub vault: Arc<dyn VaultSessions>,
    pub faults: Arc<dyn Faults>,
    pub observer: Arc<dyn PullObserver>,
    pub profile: Option<DeviceProfile>,
    pub disk: Arc<dyn DiskSpace>,
    pub disk_reserve_bytes: u64,
    pub idle_timeout: Duration,
    pub formats: Formats,
    pub(super) proof_backoff: Arc<Mutex<super::ancestry::ProofBackoff>>,
}

impl SyncContext {
    pub fn new(pool: SqlitePool, device: DeviceId, attachments: PathBuf) -> Self {
        Self {
            pool,
            device,
            attachments,
            vault: Arc::new(AllSpacesLocked),
            faults: Arc::new(NoFaults),
            observer: Arc::new(NoObserver),
            profile: None,
            disk: Arc::new(HostDisk),
            disk_reserve_bytes: MIN_FREE_AFTER_TRANSFER,
            idle_timeout: DEFAULT_IDLE_TIMEOUT,
            formats: Formats::current(),
            proof_backoff: Arc::new(Mutex::new(super::ancestry::ProofBackoff::default())),
        }
    }

    pub fn with_vault(mut self, vault: Arc<dyn VaultSessions>) -> Self {
        self.vault = vault;
        self
    }

    pub fn with_faults(mut self, faults: Arc<dyn Faults>) -> Self {
        self.faults = faults;
        self
    }

    pub fn with_observer(mut self, observer: Arc<dyn PullObserver>) -> Self {
        self.observer = observer;
        self
    }

    pub fn with_profile(mut self, profile: DeviceProfile) -> Self {
        self.profile = Some(profile);
        self
    }

    pub fn with_disk(mut self, disk: Arc<dyn DiskSpace>, reserve_bytes: u64) -> Self {
        self.disk = disk;
        self.disk_reserve_bytes = reserve_bytes;
        self
    }

    pub fn with_formats(mut self, formats: Formats) -> Self {
        self.formats = formats;
        self
    }

    pub fn with_idle_timeout(mut self, idle_timeout: Duration) -> Self {
        self.idle_timeout = idle_timeout;
        self
    }
}

#[derive(Debug, Clone)]
pub struct PeerIdentity {
    pub device: DeviceId,
}
