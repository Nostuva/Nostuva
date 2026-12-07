use std::collections::BTreeMap;

use sha2::{Digest, Sha256};
use sqlx::SqliteConnection;
use std::io::{self, Write};
use std::sync::Arc;

use super::error::VersionError;
use super::history::{History, ProofOverlay, ProofReads};
use super::model::{VersionBundle, VersionHeader};
use super::vector::Causality;
use crate::aggregate::{MemoryAggregateV1, Package, TagOrigin};
use crate::media::SignalType;
use crate::sync::capture::ResourceKind;

pub(crate) const MAX_ANCESTORS: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AutomaticWinner {
    Local,
    Remote,
}

fn person_content(mut aggregate: MemoryAggregateV1) -> MemoryAggregateV1 {
    aggregate
        .signals
        .retain(|signal| SignalType::from_str(&signal.signal_type).is_none());
    aggregate.tags.retain(|tag| tag.added_by == TagOrigin::User);
    for tag in &mut aggregate.tags {
        if tag.confidence == Some(0.0) {
            tag.confidence = Some(0.0);
        }
    }
    for signal in &mut aggregate.signals {
        if signal.confidence == Some(0.0) {
            signal.confidence = Some(0.0);
        }
        for color in &mut signal.colors {
            if color.weight == 0.0 {
                color.weight = 0.0;
            }
        }
    }
    for layout in &mut aggregate.space_layouts {
        if layout.x == 0.0 {
            layout.x = 0.0;
        }
        if layout.y == 0.0 {
            layout.y = 0.0;
        }
    }
    aggregate
}

#[derive(Clone, Debug)]
pub(crate) struct MissingHeader {
    pub id: String,
    pub child: VersionHeader,
    pub walk: VersionHeader,
}

#[derive(Default)]
pub(crate) struct ProofNeeds {
    pub headers: Vec<MissingHeader>,
    pub bases: Vec<VersionHeader>,
    pub known_ids: std::collections::BTreeSet<String>,
    pub stop_ids: std::collections::BTreeSet<String>,
    visited_ids: std::collections::BTreeSet<String>,
}

#[derive(Clone, Copy)]
pub(crate) enum ProofLimit {
    Resource,
    Pool,
}

pub(crate) enum AutomaticDecision {
    Winner(AutomaticWinner, ProofReads),
    Need(ProofNeeds),
    Conflict,
    Limited(ProofLimit),
}

async fn ancestors(
    history: &mut History<'_>,
    head: &VersionHeader,
    other: &VersionHeader,
    needs: &mut ProofNeeds,
) -> Result<Option<BTreeMap<String, Arc<VersionHeader>>>, VersionError> {
    let mut pending: Vec<_> = head
        .parents
        .iter()
        .map(|id| (id.clone(), Arc::new(head.clone())))
        .collect();
    let mut found = BTreeMap::new();
    let mut seen = std::collections::BTreeSet::new();
    while let Some((id, child)) = pending.pop() {
        if !seen.insert(id.clone()) {
            continue;
        }
        needs.visited_ids.insert(id.clone());
        if needs.visited_ids.len() > MAX_ANCESTORS {
            return Ok(None);
        }
        let Some(header) = history.header(&id).await? else {
            needs.headers.push(MissingHeader {
                id,
                child: (*child).clone(),
                walk: head.clone(),
            });
            continue;
        };
        if header.resource != head.resource || !child.vector.compare(&header.vector).is_after() {
            return Ok(None);
        }
        let header = Arc::new(header);
        if !other.vector.covers(&header.vector) {
            pending.extend(
                header
                    .parents
                    .iter()
                    .map(|id| (id.clone(), Arc::clone(&header))),
            );
        }
        if other.vector.covers(&header.vector) {
            needs.stop_ids.insert(id.clone());
        }
        needs.known_ids.insert(id.clone());
        found.insert(id, header);
    }
    Ok(Some(found))
}

pub(crate) fn projection_reservation(bytes: usize) -> usize {
    bytes.saturating_mul(8).saturating_add(64 * 1024)
}

struct ProjectionHash(Sha256);

impl Write for ProjectionHash {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.update(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(crate) fn projection(bytes: &[u8]) -> Result<[u8; 32], VersionError> {
    let mut hash = ProjectionHash(Sha256::new());
    serde_json::to_writer(
        &mut hash,
        &person_content(MemoryAggregateV1::decode(bytes)?),
    )
    .map_err(|error| VersionError::invalid(error.to_string()))?;
    Ok(hash.0.finalize().into())
}

pub(crate) async fn plan(
    conn: &mut SqliteConnection,
    overlay: &ProofOverlay,
    head: &VersionHeader,
    incoming: &VersionBundle,
    scratch_available: usize,
) -> Result<AutomaticDecision, VersionError> {
    let mut history = History::new(conn, overlay);
    if head.resource.kind != ResourceKind::Memory {
        return Ok(AutomaticDecision::Conflict);
    }
    let Some(remote_bytes) = &incoming.payload else {
        return Ok(AutomaticDecision::Conflict);
    };
    let Some(local_bytes) = history.payload(head).await? else {
        return Ok(AutomaticDecision::Conflict);
    };
    let local = projection(&local_bytes)?;
    let remote = projection(remote_bytes)?;
    if local == remote {
        let winner = if head.content_hash <= incoming.header.content_hash {
            AutomaticWinner::Local
        } else {
            AutomaticWinner::Remote
        };
        return Ok(AutomaticDecision::Winner(winner, history.used));
    }
    if head.vector == incoming.header.vector {
        return Ok(AutomaticDecision::Conflict);
    }
    let mut needs = ProofNeeds::default();
    let Some(local_ancestors) = ancestors(&mut history, head, &incoming.header, &mut needs).await?
    else {
        return Ok(AutomaticDecision::Limited(ProofLimit::Resource));
    };
    let Some(remote_ancestors) =
        ancestors(&mut history, &incoming.header, head, &mut needs).await?
    else {
        return Ok(AutomaticDecision::Limited(ProofLimit::Resource));
    };
    if !needs.headers.is_empty() {
        needs.known_ids.insert(head.version_id.clone());
        needs.known_ids.insert(incoming.header.version_id.clone());
        needs.known_ids.extend(
            needs
                .headers
                .iter()
                .map(|need| need.child.version_id.clone()),
        );
        return Ok(AutomaticDecision::Need(needs));
    }
    let mut hashes = BTreeMap::new();
    for ancestor in local_ancestors.values().chain(remote_ancestors.values()) {
        let vector = ancestor.vector.to_json();
        if hashes
            .get(&vector)
            .is_some_and(|hash| hash != &ancestor.content_hash)
        {
            return Ok(AutomaticDecision::Conflict);
        }
        hashes.insert(vector, ancestor.content_hash.clone());
    }
    let key = |header: &VersionHeader| (header.vector.to_json(), header.content_hash.clone());
    let local_keys: BTreeMap<_, _> = local_ancestors
        .values()
        .map(|header| (key(header), header))
        .collect();
    let remote_keys: BTreeMap<_, _> = remote_ancestors
        .values()
        .map(|header| (key(header), header))
        .collect();
    if local_ancestors.values().any(|header| {
        incoming.header.vector.covers(&header.vector) && !remote_keys.contains_key(&key(header))
    }) || remote_ancestors
        .values()
        .any(|header| head.vector.covers(&header.vector) && !local_keys.contains_key(&key(header)))
    {
        return Ok(AutomaticDecision::Conflict);
    }
    let mut common = BTreeMap::new();
    for ancestor in local_ancestors.values() {
        if remote_keys.contains_key(&key(ancestor)) {
            common.entry(key(ancestor)).or_insert(ancestor);
        }
    }
    let bases: Vec<_> = common
        .values()
        .filter(|candidate| {
            !common
                .values()
                .any(|other| other.vector.compare(&candidate.vector) == Causality::Dominates)
        })
        .collect();
    if bases.is_empty() {
        return Ok(AutomaticDecision::Conflict);
    }
    let mut local_unchanged = true;
    let mut remote_unchanged = true;
    for base in bases {
        if base.tombstone {
            return Ok(AutomaticDecision::Conflict);
        }
        let Some(bytes) = history.payload(base).await? else {
            needs.bases.push((***base).clone());
            continue;
        };
        if history.is_proof_payload(base) && projection_reservation(bytes.len()) > scratch_available
        {
            return Ok(AutomaticDecision::Limited(ProofLimit::Pool));
        }
        let ancestor = projection(&bytes)?;
        local_unchanged &= local == ancestor;
        remote_unchanged &= remote == ancestor;
    }
    if !needs.bases.is_empty() {
        return Ok(AutomaticDecision::Need(needs));
    }
    Ok(match (local_unchanged, remote_unchanged) {
        (true, false) => AutomaticDecision::Winner(AutomaticWinner::Remote, history.used),
        (false, true) => AutomaticDecision::Winner(AutomaticWinner::Local, history.used),
        _ => AutomaticDecision::Conflict,
    })
}

pub(super) async fn winner(
    conn: &mut SqliteConnection,
    head: &VersionHeader,
    incoming: &VersionBundle,
) -> Result<Option<AutomaticWinner>, VersionError> {
    Ok(
        match plan(conn, &ProofOverlay::default(), head, incoming, usize::MAX).await? {
            AutomaticDecision::Winner(winner, _) => Some(winner),
            _ => None,
        },
    )
}
