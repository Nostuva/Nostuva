use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use serde_json::json;
use sqlx::SqlitePool;

use super::output;
use crate::sync::exchange::{OpenedBlob, VaultSessions};
use crate::sync::session_vaults::SessionVaults;
use crate::sync::versions::DeviceId;
use crate::vault::{get_descriptor, SpaceId, UnlockedSpace};
use crate::vault_conflicts::{list_protected, refresh_unlocked};
use crate::vault_session::{unlock_space, SessionError, SESSIONS};

pub struct PasswordSessions {
    pool: SqlitePool,
    password: String,
    production: SessionVaults,
    derived: Mutex<HashMap<SpaceId, Option<Arc<UnlockedSpace>>>>,
}

impl PasswordSessions {
    pub fn new(pool: SqlitePool, password: String) -> Self {
        Self {
            pool,
            password,
            production: SessionVaults::new(&SESSIONS),
            derived: Mutex::new(HashMap::new()),
        }
    }

    fn derive(&self, space: SpaceId) -> Option<Arc<UnlockedSpace>> {
        let pool = self.pool.clone();
        let descriptor = tokio::task::block_in_place(|| {
            tauri::async_runtime::block_on(async move {
                let mut conn = pool.acquire().await.ok()?;
                get_descriptor(&mut conn, space).await.ok().flatten()
            })
        })?;
        descriptor.unlock(&self.password).ok().map(Arc::new)
    }

    pub async fn open_sessions(&self) {
        let spaces: Vec<String> =
            sqlx::query_scalar("SELECT space_id FROM vault_spaces ORDER BY space_id")
                .fetch_all(&self.pool)
                .await
                .unwrap_or_default();
        for space in spaces {
            if SESSIONS.get(&space, None).is_ok() {
                continue;
            }
            match unlock_space(&SESSIONS, &self.pool, &space, &self.password).await {
                Ok(_) => output::event(json!({"event": "session-opened", "space": space})),
                Err(SessionError::WrongPassword) => {
                    output::event(json!({"event": "space-unlock-refused", "space": space}))
                }
                Err(_) => {}
            }
        }
    }

    pub async fn after_sync(&self, device: &DeviceId) {
        self.open_sessions().await;
        let refreshed = refresh_unlocked(&self.pool, device, &SESSIONS).await;
        let conflicts = match list_protected(&self.pool, &SESSIONS, device).await {
            Ok(entries) => entries.iter().filter(|entry| !entry.locked).count(),
            Err(_) => 0,
        };
        output::event(json!({
            "event": "protected-refreshed",
            "sessions": refreshed.ok(),
            "openProtectedConflicts": conflicts,
        }));
    }
}

impl VaultSessions for PasswordSessions {
    fn unlocked(&self, space: SpaceId) -> Option<Arc<UnlockedSpace>> {
        if let Some(key) = self.production.unlocked(space) {
            return Some(key);
        }
        if let Some(known) = self
            .derived
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(&space)
        {
            return known.clone();
        }
        let derived = self.derive(space);
        output::event(json!({
            "event": if derived.is_some() { "space-unlocked" } else { "space-unlock-refused" },
            "space": space.to_hex(),
        }));
        self.derived
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(space, derived.clone());
        derived
    }

    fn opened(&self, space: SpaceId, blob: OpenedBlob) {
        let kind = match blob {
            OpenedBlob::Memory(_) => "memory",
            OpenedBlob::Profile(_) => "profile",
        };
        output::event(json!({
            "event": "blob-opened",
            "space": space.to_hex(),
            "kind": kind,
            "viaEngineSession": self.production.unlocked(space).is_some(),
        }));
    }
}
