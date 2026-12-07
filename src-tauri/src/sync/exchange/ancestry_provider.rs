use std::collections::{BTreeSet, VecDeque};
use std::time::{Duration, Instant};

use super::context::SyncContext;
use crate::sync::capture::{ResourceKind, ResourceRef};
use crate::sync::protocol::{AncestorEntry, AncestryRequest, Frame, ProtocolError, WireVersion};
use crate::sync::versions::{is_version_id, load_header, new_version_id};
use crate::vault_locks::is_sealed_resource;

pub(super) const PAGE_HEADERS: usize = 64;
pub(super) const HEADER_LIMIT: usize = 1024;
pub(super) const HEADER_BYTES: usize = 8 * 1024 * 1024;
pub(super) const PROOF_TIMEOUT: Duration = Duration::from_secs(30);
const PAGE_BYTES: usize = 256 * 1024;

pub(super) struct AncestryCursor {
    request: AncestryRequest,
    token: String,
    pending: VecDeque<String>,
    seen: BTreeSet<String>,
    stops: BTreeSet<String>,
    bytes: usize,
    started: Instant,
}

impl AncestryCursor {
    pub fn start(request: AncestryRequest) -> Result<Self, ProtocolError> {
        if request.continuation.is_some()
            || request.resource_id.is_empty()
            || request.resource_id.len() > 256
            || request.roots.is_empty()
            || request.roots.len() > PAGE_HEADERS
            || request.known_ids.len() > HEADER_LIMIT
            || request
                .roots
                .iter()
                .chain(&request.known_ids)
                .any(|id| !is_version_id(id))
            || request.roots.iter().collect::<BTreeSet<_>>().len() != request.roots.len()
            || request.known_ids.iter().collect::<BTreeSet<_>>().len() != request.known_ids.len()
        {
            return Err(ProtocolError::Malformed(
                "invalid ancestry roots or frontier".into(),
            ));
        }
        Ok(Self {
            pending: request.roots.clone().into(),
            stops: request.known_ids.iter().cloned().collect(),
            request,
            token: new_version_id(),
            seen: BTreeSet::new(),
            bytes: 0,
            started: Instant::now(),
        })
    }

    pub fn remaining(&self) -> Duration {
        PROOF_TIMEOUT.saturating_sub(self.started.elapsed())
    }

    pub fn matches(&self, request: &AncestryRequest) -> bool {
        request.continuation.as_ref() == Some(&self.token)
            && request.resource_id == self.request.resource_id
            && request.roots == self.request.roots
            && request.known_ids == self.request.known_ids
    }

    pub fn cancel(&self, token: &str) -> Result<(), ProtocolError> {
        if token != self.token {
            return Err(ProtocolError::Malformed("ancestry cursor mismatch".into()));
        }
        Ok(())
    }

    pub async fn page(&mut self, ctx: &SyncContext) -> Result<Frame, ProtocolError> {
        if self.started.elapsed() >= PROOF_TIMEOUT {
            return Err(ProtocolError::Timeout);
        }
        let resource = ResourceRef::new(ResourceKind::Memory, &self.request.resource_id);
        let mut conn = ctx.pool.acquire().await?;
        if ancestry_unavailable(&mut conn, &resource).await? {
            return Err(ProtocolError::Malformed(
                "protected ancestry is not available".into(),
            ));
        }
        let mut entries = Vec::new();
        let mut bytes = 0;
        let mut limited = false;
        while entries.len() < PAGE_HEADERS {
            let Some(id) = self.pending.pop_front() else {
                break;
            };
            if self.stops.contains(&id) || self.seen.contains(&id) {
                continue;
            }
            if self.seen.len() == HEADER_LIMIT {
                limited = true;
                break;
            }
            let header = load_header(&mut conn, &id)
                .await
                .map_err(|e| ProtocolError::Local(e.to_string()))?;
            let entry = if let Some(header) = &header {
                if header.resource != resource
                    || ancestry_unavailable(&mut conn, &header.resource).await?
                {
                    return Err(ProtocolError::Malformed(
                        "cross-resource or protected ancestor".into(),
                    ));
                }
                header
                    .validate()
                    .map_err(|e| ProtocolError::Local(e.to_string()))?;
                AncestorEntry::Header {
                    version: WireVersion::from_header(header),
                }
            } else {
                AncestorEntry::Unavailable {
                    version_id: id.clone(),
                }
            };
            let size = serde_json::to_vec(&entry)
                .map_err(|e| ProtocolError::Local(e.to_string()))?
                .len();
            if self.bytes + size > HEADER_BYTES {
                limited = true;
                break;
            }
            if bytes + size > PAGE_BYTES {
                self.pending.push_front(id);
                break;
            }
            self.seen.insert(id);
            self.bytes += size;
            bytes += size;
            if let Some(header) = header {
                self.pending.extend(header.parents);
            }
            entries.push(entry);
        }
        if limited {
            self.pending.clear();
        }
        while self
            .pending
            .front()
            .is_some_and(|id| self.stops.contains(id) || self.seen.contains(id))
        {
            self.pending.pop_front();
        }
        self.token = new_version_id();
        Ok(Frame::AncestryPage {
            entries,
            continuation: (!self.pending.is_empty()).then(|| self.token.clone()),
            limited,
        })
    }
}

async fn ancestry_unavailable(
    conn: &mut sqlx::SqliteConnection,
    resource: &ResourceRef,
) -> Result<bool, ProtocolError> {
    if is_sealed_resource(&mut *conn, resource).await? {
        return Ok(true);
    }
    Ok(sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM automatic_space_pending_receives WHERE memory_id = ?)",
    )
    .bind(&resource.id)
    .fetch_one(conn)
    .await?)
}

pub(super) async fn page(
    ctx: &SyncContext,
    cursor: &mut Option<AncestryCursor>,
    request: AncestryRequest,
) -> Result<Frame, ProtocolError> {
    if request.continuation.is_some() {
        if cursor
            .as_ref()
            .is_none_or(|cursor| !cursor.matches(&request))
        {
            return Err(ProtocolError::Malformed(
                "ancestry continuation mismatch or replay".into(),
            ));
        }
    } else {
        if cursor.is_some() {
            return Err(ProtocolError::Malformed(
                "an ancestry cursor is already active".into(),
            ));
        }
        *cursor = Some(AncestryCursor::start(request)?);
    }
    let result = cursor.as_mut().expect("cursor started").page(ctx).await?;
    if matches!(
        &result,
        Frame::AncestryPage {
            continuation: None,
            ..
        }
    ) {
        *cursor = None;
    }
    Ok(result)
}
