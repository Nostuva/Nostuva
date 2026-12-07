use std::sync::Arc;

use crate::sync::exchange::{OpenedBlob, VaultSessions};
use crate::vault::{SpaceId, UnlockedSpace};
use crate::vault_session::Sessions;

pub struct SessionVaults {
    sessions: &'static Sessions,
}

impl SessionVaults {
    pub fn new(sessions: &'static Sessions) -> Self {
        Self { sessions }
    }
}

impl VaultSessions for SessionVaults {
    fn unlocked(&self, space: SpaceId) -> Option<Arc<UnlockedSpace>> {
        let session = self.sessions.get(&space.to_hex(), None).ok()?;
        if !session.is_open() {
            return None;
        }
        Some(session.key())
    }

    fn opened(&self, _space: SpaceId, _blob: OpenedBlob) {}
}
