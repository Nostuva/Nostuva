use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use once_cell::sync::Lazy;
use serde::Serialize;

use super::error::{SessionError, SessionResult};
use super::projection::{MediaTable, Projection};
use crate::vault::UnlockedSpace;
use crate::vault_stream::UploadBook;
use std::collections::HashMap;

static NEXT_EPOCH: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
pub struct SessionEpoch(pub u64);

impl SessionEpoch {
    fn next() -> Self {
        Self(NEXT_EPOCH.fetch_add(1, Ordering::Relaxed))
    }
}

pub struct Session {
    pub epoch: SessionEpoch,
    pub(crate) key: Arc<UnlockedSpace>,
    pub projection: Projection,
    pub(super) media: MediaTable,
    pub uploads: Arc<UploadBook>,
    open: Arc<AtomicBool>,
    closed: tokio::sync::watch::Sender<bool>,
    writes: Arc<tokio::sync::Mutex<()>>,
    automatic_check: Arc<tokio::sync::Mutex<Option<i64>>>,
}

impl Session {
    pub fn new(key: Arc<UnlockedSpace>, projection: Projection, media: MediaTable) -> Self {
        Self {
            epoch: SessionEpoch::next(),
            key,
            projection,
            media,
            uploads: Arc::new(UploadBook::default()),
            open: Arc::new(AtomicBool::new(true)),
            closed: tokio::sync::watch::Sender::new(false),
            writes: Arc::new(tokio::sync::Mutex::new(())),
            automatic_check: Arc::new(tokio::sync::Mutex::new(None)),
        }
    }

    pub fn successor(&self, projection: Projection, media: MediaTable) -> Self {
        Self {
            epoch: self.epoch,
            key: Arc::clone(&self.key),
            projection,
            media,
            uploads: Arc::clone(&self.uploads),
            open: Arc::clone(&self.open),
            closed: self.closed.clone(),
            writes: Arc::clone(&self.writes),
            automatic_check: Arc::clone(&self.automatic_check),
        }
    }

    pub fn media_table(&self) -> &MediaTable {
        &self.media
    }

    pub fn key(&self) -> Arc<UnlockedSpace> {
        Arc::clone(&self.key)
    }

    fn close(&self) {
        self.open.store(false, Ordering::SeqCst);
        self.closed.send_replace(true);
        self.uploads.abandon_all();
    }

    pub fn is_open(&self) -> bool {
        self.open.load(Ordering::SeqCst)
    }

    pub fn still_open(&self) -> impl Fn() -> bool + Send + Sync + 'static {
        let open = Arc::clone(&self.open);
        move || open.load(Ordering::SeqCst)
    }

    /// Resolves on relock without keeping the session (key and projection) alive.
    pub fn closed(&self) -> impl std::future::Future<Output = ()> + Send + 'static {
        let mut closed = self.closed.subscribe();
        async move {
            let _ = closed.wait_for(|closed| *closed).await;
        }
    }

    pub fn ensure_open(&self) -> SessionResult<()> {
        if self.is_open() {
            Ok(())
        } else {
            Err(SessionError::Stale)
        }
    }

    pub async fn automatic_check(&self) -> tokio::sync::OwnedMutexGuard<Option<i64>> {
        Arc::clone(&self.automatic_check).lock_owned().await
    }

    pub async fn serialize_writes(&self) -> tokio::sync::OwnedMutexGuard<()> {
        Arc::clone(&self.writes).lock_owned().await
    }

    pub fn space_id(&self) -> &str {
        &self.projection.space.id
    }

    pub fn media_id_for(&self, content_hash: &str, thumbnail: bool) -> Option<String> {
        self.projection.including_trashed().find_map(|memory| {
            let ids = if thumbnail {
                &memory.thumbnail_ids
            } else {
                &memory.media_ids
            };
            ids.get(content_hash).cloned()
        })
    }

    pub fn owns_media(&self, media_id: &str) -> bool {
        self.media.contains_key(media_id)
    }
}

#[derive(Default)]
pub struct Sessions {
    inner: Mutex<HashMap<String, Arc<Session>>>,
}

pub static SESSIONS: Lazy<Sessions> = Lazy::new(Sessions::default);

impl Sessions {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Arc<Session>>> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn install(&self, session: Session) -> Arc<Session> {
        let session = Arc::new(session);
        let replaced = self
            .lock()
            .insert(session.space_id().to_string(), Arc::clone(&session));
        if let Some(previous) = replaced {
            previous.close();
        }
        session
    }

    pub fn get(
        &self,
        space_id: &str,
        expected: Option<SessionEpoch>,
    ) -> SessionResult<Arc<Session>> {
        let session = self
            .lock()
            .get(space_id)
            .cloned()
            .ok_or(SessionError::Locked)?;
        match expected {
            Some(epoch) if epoch != session.epoch => Err(SessionError::Stale),
            _ => Ok(session),
        }
    }

    pub fn is_current(&self, space_id: &str, epoch: SessionEpoch) -> bool {
        self.lock()
            .get(space_id)
            .is_some_and(|session| session.epoch == epoch)
    }

    pub fn release(&self, space_id: &str) -> bool {
        self.release_if_current(space_id, None)
    }

    pub fn release_if_current(&self, space_id: &str, expected: Option<SessionEpoch>) -> bool {
        let removed = {
            let mut sessions = self.lock();
            if expected.is_some_and(|epoch| {
                sessions
                    .get(space_id)
                    .is_none_or(|session| session.epoch != epoch)
            }) {
                return false;
            }
            sessions.remove(space_id)
        };
        match removed {
            Some(session) => {
                session.close();
                crate::webview_history::forget_soon();
                true
            }
            None => false,
        }
    }

    pub fn release_all(&self) -> usize {
        let released: Vec<Arc<Session>> = self.lock().drain().map(|(_, session)| session).collect();
        for session in &released {
            session.close();
        }
        if !released.is_empty() {
            crate::webview_history::forget_soon();
        }
        released.len()
    }

    pub fn advance(&self, next: Session) -> SessionResult<Arc<Session>> {
        let mut sessions = self.lock();
        let space_id = next.space_id().to_string();
        let current = sessions.get(&space_id).ok_or(SessionError::Stale)?;
        if current.epoch != next.epoch || !current.is_open() {
            return Err(SessionError::Stale);
        }
        let next = Arc::new(next);
        sessions.insert(space_id, Arc::clone(&next));
        Ok(next)
    }

    pub fn all(&self) -> Vec<Arc<Session>> {
        let mut sessions: Vec<_> = self.lock().values().cloned().collect();
        sessions.sort_by_key(|session| session.epoch.0);
        sessions
    }

    pub fn session_for_media(&self, media_id: &str) -> Option<Arc<Session>> {
        self.lock()
            .values()
            .find(|session| session.owns_media(media_id))
            .cloned()
    }
}
