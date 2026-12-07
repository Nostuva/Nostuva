use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;

use sqlx::SqliteConnection;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::time::Instant;

use super::ancestry_provider::{HEADER_BYTES, HEADER_LIMIT, PAGE_HEADERS, PROOF_TIMEOUT};
use super::partial::ResumePoint;
use super::puller::Pull;
use super::transfer::{receive_blob, Sink};
use crate::aggregate::MAX_ENCODED_BYTES;
use crate::sync::capture::{ResourceKind, ResourceRef};
use crate::sync::protocol::{AncestorEntry, AncestryRequest, BlobKey, Frame, ProtocolError};
use crate::sync::versions::automatic::{
    self, AutomaticDecision, MissingHeader, ProofLimit, ProofNeeds,
};
use crate::sync::versions::history::{persist_proof, ProofOverlay};
use crate::sync::versions::{
    load_header, local_head, validate_bundle, Causality, VersionBundle, VersionHeader,
};

pub(super) const AUXILIARY_BYTES: usize = 32 * 1024 * 1024;
const WORKSPACE_BYTES: usize = 4 * 1024 * 1024;
const MAX_BASES: usize = 16;

struct RetryAfter {
    until: Instant,
    failures: u32,
}

#[derive(Default)]
pub(super) struct ProofBackoff {
    items: BTreeMap<(ResourceRef, String), RetryAfter>,
}

impl ProofBackoff {
    fn remaining(&self, bundle: &VersionBundle) -> Option<std::time::Duration> {
        self.items
            .get(&(
                bundle.header.resource.clone(),
                bundle.header.version_id.clone(),
            ))
            .and_then(|retry| retry.until.checked_duration_since(Instant::now()))
    }

    fn postpone(&mut self, bundle: &VersionBundle) -> std::time::Duration {
        let key = (
            bundle.header.resource.clone(),
            bundle.header.version_id.clone(),
        );
        if self.items.len() >= HEADER_LIMIT && !self.items.contains_key(&key) {
            if let Some(oldest) = self
                .items
                .iter()
                .min_by_key(|(_, retry)| retry.until)
                .map(|(key, _)| key.clone())
            {
                self.items.remove(&oldest);
            }
        }
        let failures = self
            .items
            .get(&key)
            .map_or(1, |retry| (retry.failures + 1).min(5));
        let delay = std::time::Duration::from_secs((30 * (1u64 << (failures - 1))).min(300));
        self.items.insert(
            key,
            RetryAfter {
                until: Instant::now() + delay,
                failures,
            },
        );
        delay
    }

    fn complete(&mut self, bundle: &VersionBundle) {
        self.items.remove(&(
            bundle.header.resource.clone(),
            bundle.header.version_id.clone(),
        ));
    }
}

#[derive(Default)]
struct ResourceBudget {
    ids: BTreeSet<String>,
    header_bytes: usize,
    bases: BTreeSet<String>,
    rounds: usize,
    auxiliary_bytes: usize,
}

pub(super) struct BatchProof {
    pub overlay: ProofOverlay,
    resources: BTreeMap<ResourceRef, ResourceBudget>,
    pub deadline: Instant,
    started: Instant,
    pub waiting: BTreeSet<ResourceRef>,
    pub planned_heads: BTreeMap<ResourceRef, Option<VersionHeader>>,
    pub unavailable: BTreeSet<ResourceRef>,
    pub deferred: BTreeSet<ResourceRef>,
    bytes: usize,
}

impl BatchProof {
    pub fn new() -> Self {
        Self {
            overlay: ProofOverlay::default(),
            planned_heads: BTreeMap::new(),
            unavailable: BTreeSet::new(),
            deferred: BTreeSet::new(),
            resources: BTreeMap::new(),
            deadline: Instant::now() + PROOF_TIMEOUT,
            started: Instant::now(),
            waiting: BTreeSet::new(),
            bytes: WORKSPACE_BYTES,
        }
    }

    pub fn available(&self) -> usize {
        AUXILIARY_BYTES.saturating_sub(self.bytes)
    }

    pub(super) fn memory_limit(&self, resource: &ResourceRef) -> ProofLimit {
        let own = self
            .resources
            .get(resource)
            .map_or(0, |budget| budget.auxiliary_bytes);
        if self.bytes.saturating_sub(WORKSPACE_BYTES + own) == 0 {
            ProofLimit::Resource
        } else {
            ProofLimit::Pool
        }
    }

    fn exhausted(&mut self, resource: &ResourceRef) {
        match self.memory_limit(resource) {
            ProofLimit::Resource => {
                self.unavailable.insert(resource.clone());
            }
            ProofLimit::Pool => {
                self.deferred.insert(resource.clone());
            }
        }
    }

    fn add_header(&mut self, header: VersionHeader) -> Result<bool, ProtocolError> {
        if let Some(known) = self.overlay.headers.get(&header.version_id) {
            if !known.same_version_as(&header) {
                return Err(malformed("ancestor metadata changed"));
            }
            return Ok(true);
        }
        let encoded = serde_json::to_vec(&crate::sync::protocol::WireVersion::from_header(&header))
            .map_err(|e| ProtocolError::Local(e.to_string()))?
            .len();
        let cost = encoded.saturating_mul(8);
        let resource = self.resources.entry(header.resource.clone()).or_default();
        if resource.ids.len() == HEADER_LIMIT || resource.header_bytes + encoded > HEADER_BYTES {
            return Ok(false);
        }
        if self.bytes + cost > AUXILIARY_BYTES {
            self.exhausted(&header.resource);
            return Ok(false);
        }
        resource.ids.insert(header.version_id.clone());
        resource.header_bytes += encoded;
        resource.auxiliary_bytes += cost;
        self.bytes += cost;
        self.overlay
            .headers
            .insert(header.version_id.clone(), header);
        Ok(true)
    }
}

pub(super) fn malformed(message: &str) -> ProtocolError {
    ProtocolError::Malformed(message.into())
}

pub(super) async fn classify(
    conn: &mut SqliteConnection,
    proof: &BatchProof,
    bundle: &VersionBundle,
) -> Result<AutomaticDecision, ProtocolError> {
    let Some(head) = local_head(conn, &bundle.header.resource)
        .await
        .map_err(local_error)?
    else {
        return Ok(AutomaticDecision::Conflict);
    };
    if head.vector.compare(&bundle.header.vector) != Causality::Concurrent
        || head.content_hash == bundle.header.content_hash
    {
        return Ok(AutomaticDecision::Conflict);
    }
    let decision = automatic::plan(conn, &proof.overlay, &head, bundle, proof.available())
        .await
        .map_err(local_error)?;
    Ok(match decision {
        AutomaticDecision::Limited(ProofLimit::Pool)
            if matches!(
                proof.memory_limit(&bundle.header.resource),
                ProofLimit::Resource
            ) =>
        {
            AutomaticDecision::Limited(ProofLimit::Resource)
        }
        other => other,
    })
}

pub(super) async fn persist_decision(
    conn: &mut SqliteConnection,
    proof: &BatchProof,
    decision: AutomaticDecision,
) -> Result<bool, ProtocolError> {
    match decision {
        AutomaticDecision::Need(_) => Ok(false),
        AutomaticDecision::Winner(_, used) => {
            persist_proof(conn, &proof.overlay, &used)
                .await
                .map_err(local_error)?;
            Ok(true)
        }
        AutomaticDecision::Conflict | AutomaticDecision::Limited(ProofLimit::Resource) => Ok(true),
        AutomaticDecision::Limited(ProofLimit::Pool) => Ok(false),
    }
}

fn local_error(error: impl ToString) -> ProtocolError {
    ProtocolError::Local(error.to_string())
}

type Edge = (Arc<VersionHeader>, Arc<VersionHeader>);

pub(super) struct PageValidator {
    pending: VecDeque<String>,
    seen: BTreeSet<String>,
    stops: BTreeSet<String>,
    edges: BTreeMap<String, Vec<Edge>>,
    resource: ResourceRef,
}

impl PageValidator {
    pub fn new(resource: ResourceRef, needs: &[MissingHeader], known: &[String]) -> Self {
        let mut pending = VecDeque::new();
        let mut edges = BTreeMap::<String, Vec<Edge>>::new();
        for need in needs {
            if !edges.contains_key(&need.id) {
                pending.push_back(need.id.clone());
            }
            edges
                .entry(need.id.clone())
                .or_default()
                .push((Arc::new(need.child.clone()), Arc::new(need.walk.clone())));
        }
        Self {
            pending,
            edges,
            seen: BTreeSet::new(),
            stops: known.iter().cloned().collect(),
            resource,
        }
    }

    fn next(&mut self) -> Option<String> {
        while let Some(id) = self.pending.pop_front() {
            if !self.stops.contains(&id) && !self.seen.contains(&id) {
                return Some(id);
            }
        }
        None
    }

    pub async fn accept(
        &mut self,
        conn: &mut SqliteConnection,
        proof: &mut BatchProof,
        entries: Vec<AncestorEntry>,
        continuation: bool,
        limited: bool,
    ) -> Result<bool, ProtocolError> {
        if entries.len() > PAGE_HEADERS {
            return Err(malformed("ancestry page too long"));
        }
        if continuation && entries.is_empty() {
            return Err(malformed("ancestry cursor made no progress"));
        }
        for entry in entries {
            let id = match &entry {
                AncestorEntry::Header { version } => &version.version_id,
                AncestorEntry::Unavailable { version_id } => version_id,
            };
            if self.next().as_ref() != Some(id) {
                return Err(malformed(
                    "ancestor disconnected, duplicated, stopped or out of BFS order",
                ));
            }
            self.seen.insert(id.clone());
            if let AncestorEntry::Header { version } = entry {
                let header = version
                    .into_header()
                    .map_err(|e| malformed(&e.to_string()))?;
                self.check_edges(&header)?;
                if let Some(known) = load_header(conn, &header.version_id)
                    .await
                    .map_err(local_error)?
                {
                    if !known.same_version_as(&header) {
                        return Err(malformed("known ancestor metadata mismatch"));
                    }
                }
                let walks: BTreeMap<_, _> = self
                    .edges
                    .get(&header.version_id)
                    .into_iter()
                    .flatten()
                    .map(|(_, walk)| (walk.version_id.clone(), Arc::clone(walk)))
                    .collect();
                let child = Arc::new(header.clone());
                for parent in &header.parents {
                    self.pending.push_back(parent.clone());
                    for walk in walks.values() {
                        self.edges
                            .entry(parent.clone())
                            .or_default()
                            .push((Arc::clone(&child), Arc::clone(walk)));
                    }
                    let known = if let Some(known) = proof.overlay.headers.get(parent) {
                        Some(known.clone())
                    } else {
                        load_header(conn, parent).await.map_err(local_error)?
                    };
                    if let Some(known) = known {
                        self.check_edges(&known)?;
                    }
                }
                if !proof.add_header(header)? {
                    return Ok(false);
                }
            }
        }
        let remaining = self.next();
        if let Some(id) = remaining {
            self.pending.push_front(id);
        }
        if !limited && continuation != !self.pending.is_empty() {
            return Err(malformed(
                "ancestry response omitted a required answer or invented a continuation",
            ));
        }
        Ok(true)
    }

    fn check_edges(&self, header: &VersionHeader) -> Result<(), ProtocolError> {
        if header.resource != self.resource {
            return Err(malformed("cross-resource ancestor"));
        }
        for (child, walk) in self.edges.get(&header.version_id).into_iter().flatten() {
            if !child.parents.contains(&header.version_id)
                || !child.vector.compare(&header.vector).is_after()
                || !walk.vector.covers(&header.vector)
            {
                return Err(malformed("ancestor exceeds its child or walk head"));
            }
        }
        Ok(())
    }
}

impl<R, W> Pull<'_, R, W>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    async fn proof_snapshot(
        &mut self,
        proof: &mut BatchProof,
        bundle: &VersionBundle,
    ) -> Result<AutomaticDecision, ProtocolError> {
        let mut conn = self.ctx.pool.acquire().await?;
        if crate::vault_locks::is_sealed_resource(&mut *conn, &bundle.header.resource).await? {
            return Ok(AutomaticDecision::Conflict);
        }
        let head = local_head(&mut conn, &bundle.header.resource)
            .await
            .map_err(local_error)?;
        proof
            .planned_heads
            .insert(bundle.header.resource.clone(), head);
        classify(&mut conn, proof, bundle).await
    }

    fn defer_proof(&mut self, proof: &mut BatchProof, bundle: &VersionBundle, fresh: bool) {
        proof.deferred.insert(bundle.header.resource.clone());
        proof.waiting.insert(bundle.header.resource.clone());
        if fresh {
            let delay = self
                .ctx
                .proof_backoff
                .lock()
                .expect("ancestry backoff mutex")
                .postpone(bundle);
            log::info!(
                "Sync ancestry deferred {}:{} head {} after {:?}; retry in {:?}",
                bundle.header.resource.kind.as_str(),
                bundle.header.resource.id,
                bundle.header.version_id,
                proof.started.elapsed(),
                delay
            );
        }
    }

    pub(super) async fn prepare_proof(
        &mut self,
        proof: &mut BatchProof,
        bundle: &VersionBundle,
    ) -> Result<bool, ProtocolError> {
        if bundle.header.resource.kind != ResourceKind::Memory {
            return Ok(true);
        }
        if proof.deferred.contains(&bundle.header.resource) {
            return Ok(false);
        }
        let decision = self.proof_snapshot(proof, bundle).await?;
        if matches!(decision, AutomaticDecision::Limited(ProofLimit::Pool)) {
            proof.exhausted(&bundle.header.resource);
            return Ok(false);
        }
        if !matches!(decision, AutomaticDecision::Need(_)) {
            self.ctx
                .proof_backoff
                .lock()
                .expect("ancestry backoff mutex")
                .complete(bundle);
            return Ok(true);
        }
        let backed_off = self
            .ctx
            .proof_backoff
            .lock()
            .expect("ancestry backoff mutex")
            .remaining(bundle)
            .is_some();
        if backed_off {
            self.defer_proof(proof, bundle, false);
            return Ok(false);
        }
        if !self.stream_usable || Instant::now() >= proof.deadline {
            self.defer_proof(proof, bundle, true);
            return Ok(false);
        }
        let before = (
            self.report.ancestry_pages,
            self.report.ancestry_headers,
            self.report.ancestry_payloads,
        );
        match tokio::time::timeout_at(proof.deadline, self.plan_proof(proof, bundle)).await {
            Ok(Ok(result)) => {
                log::info!("Sync ancestry checked {}:{} in {:?}: {} pages, {} headers, {} base payloads, complete={}", bundle.header.resource.kind.as_str(), bundle.header.resource.id, proof.started.elapsed(), self.report.ancestry_pages - before.0, self.report.ancestry_headers - before.1, self.report.ancestry_payloads - before.2, result);
                if result {
                    self.ctx
                        .proof_backoff
                        .lock()
                        .expect("ancestry backoff mutex")
                        .complete(bundle);
                }
                Ok(result)
            }
            Err(_) | Ok(Err(ProtocolError::Timeout)) => {
                self.stream_usable = false;
                self.report.stream_interrupted = true;
                self.defer_proof(proof, bundle, true);
                log::warn!("Sync ancestry deadline for {}:{} after {:?}; closing the proof stream and committing only ready items", bundle.header.resource.kind.as_str(), bundle.header.resource.id, proof.started.elapsed());
                Ok(false)
            }
            Ok(Err(error)) => Err(error),
        }
    }

    async fn plan_proof(
        &mut self,
        proof: &mut BatchProof,
        bundle: &VersionBundle,
    ) -> Result<bool, ProtocolError> {
        if bundle.header.resource.kind != ResourceKind::Memory {
            return Ok(true);
        }
        if proof.deferred.contains(&bundle.header.resource) {
            return Ok(false);
        }
        proof.unavailable.remove(&bundle.header.resource);
        let mut previous = None;
        loop {
            if Instant::now() >= proof.deadline {
                return Err(ProtocolError::Timeout);
            }
            let decision = self.proof_snapshot(proof, bundle).await?;
            if matches!(decision, AutomaticDecision::Limited(ProofLimit::Pool)) {
                proof.exhausted(&bundle.header.resource);
                return Ok(false);
            }
            let AutomaticDecision::Need(needs) = decision else {
                return Ok(true);
            };
            let mut ids: BTreeSet<String> =
                needs.headers.iter().map(|need| need.id.clone()).collect();
            ids.extend(
                needs
                    .bases
                    .iter()
                    .map(|base| format!("payload:{}", base.version_id)),
            );
            let state = (
                ids,
                proof.overlay.headers.len(),
                proof.overlay.payloads.len(),
            );
            if previous.as_ref() == Some(&state) {
                proof.unavailable.insert(bundle.header.resource.clone());
                return Ok(false);
            }
            previous = Some(state);
            let available = self.fetch_proof(proof, bundle, needs).await?;
            if !available {
                if !proof.deferred.contains(&bundle.header.resource) {
                    proof.unavailable.insert(bundle.header.resource.clone());
                }
                return Ok(false);
            }
        }
    }

    async fn fetch_proof(
        &mut self,
        proof: &mut BatchProof,
        bundle: &VersionBundle,
        needs: ProofNeeds,
    ) -> Result<bool, ProtocolError> {
        if !needs.headers.is_empty() {
            for roots in needs.headers.chunks(PAGE_HEADERS) {
                if !self
                    .fetch_ancestor_pages(
                        proof,
                        &bundle.header.resource,
                        roots,
                        &needs.known_ids,
                        &needs.stop_ids,
                    )
                    .await?
                {
                    return Ok(false);
                }
            }
        }
        for base in needs.bases {
            if !self.fetch_base(proof, base).await? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    async fn fetch_ancestor_pages(
        &mut self,
        proof: &mut BatchProof,
        resource: &ResourceRef,
        roots: &[MissingHeader],
        frontier: &BTreeSet<String>,
        stops: &BTreeSet<String>,
    ) -> Result<bool, ProtocolError> {
        let mut conn = self.ctx.pool.acquire().await?;
        let mut known: Vec<String> = stops.iter().cloned().collect();
        known.extend(roots.iter().map(|root| root.child.version_id.clone()));
        known.extend(frontier.iter().cloned());
        known.extend(
            proof
                .overlay
                .headers
                .values()
                .filter(|header| &header.resource == resource)
                .map(|header| header.version_id.clone()),
        );
        let stored: Vec<String> = sqlx::query_scalar("SELECT version_id FROM sync_versions WHERE resource_kind = $1 AND resource_id = $2 ORDER BY version_id LIMIT 1024")
            .bind(resource.kind.as_str()).bind(&resource.id).fetch_all(&mut *conn).await?;
        known.extend(stored);
        let mut seen = BTreeSet::new();
        known.retain(|id| seen.insert(id.clone()));
        known.truncate(HEADER_LIMIT);
        let mut validator = PageValidator::new(resource.clone(), roots, &known);
        let mut query = AncestryRequest {
            resource_id: resource.id.clone(),
            roots: roots
                .iter()
                .map(|root| root.id.clone())
                .fold(Vec::new(), |mut ids, id| {
                    if !ids.contains(&id) {
                        ids.push(id);
                    }
                    ids
                }),
            known_ids: known,
            continuation: None,
        };
        loop {
            let budget = proof.resources.entry(resource.clone()).or_default();
            if budget.rounds == HEADER_LIMIT {
                if let Some(continuation) = query.continuation.take() {
                    self.cancel_ancestry(continuation).await?;
                }
                return Ok(false);
            }
            budget.rounds += 1;
            self.io.send(&Frame::NeedAncestry(query.clone())).await?;
            let (entries, next, limited) = match self.io.receive_frame().await? {
                Frame::AncestryPage {
                    entries,
                    continuation,
                    limited,
                } => (entries, continuation, limited),
                Frame::Fault { code, message } => {
                    return Err(ProtocolError::PeerFault { code, message })
                }
                _ => return Err(ProtocolError::Unexpected("an ancestry page")),
            };
            if next.as_ref().is_some_and(|token| {
                !crate::sync::versions::is_version_id(token)
                    || query.continuation.as_ref() == Some(token)
            }) || limited && next.is_some()
            {
                return Err(malformed("ancestry cursor did not advance"));
            }
            self.report.ancestry_pages += 1;
            self.report.ancestry_headers += entries
                .iter()
                .filter(|entry| matches!(entry, AncestorEntry::Header { .. }))
                .count() as u32;
            log::debug!(
                "Sync ancestry {} page {}: {} entries, limited={}",
                resource.id,
                budget.rounds,
                entries.len(),
                limited
            );
            let fits = validator
                .accept(&mut conn, proof, entries, next.is_some(), limited)
                .await?;
            self.ctx
                .faults
                .reached(super::context::FaultPoint::AncestryPageReceived)?;
            if !fits {
                if let Some(continuation) = next {
                    self.cancel_ancestry(continuation).await?;
                }
                return Ok(false);
            }
            if limited {
                return Ok(false);
            }
            match next {
                Some(token) => query.continuation = Some(token),
                None => return Ok(true),
            }
        }
    }

    async fn cancel_ancestry(&mut self, continuation: String) -> Result<(), ProtocolError> {
        self.io
            .send(&Frame::CancelAncestry { continuation })
            .await?;
        if !matches!(self.io.receive_frame().await?, Frame::AncestryCancelled) {
            return Err(ProtocolError::Unexpected("ancestry cancellation"));
        }
        Ok(())
    }

    async fn fetch_base(
        &mut self,
        proof: &mut BatchProof,
        base: VersionHeader,
    ) -> Result<bool, ProtocolError> {
        if proof.overlay.payloads.keys().any(|id| {
            proof.overlay.headers.get(id).is_some_and(|header| {
                header.resource == base.resource && header.content_hash == base.content_hash
            })
        }) {
            return Ok(true);
        }
        let resource = proof.resources.entry(base.resource.clone()).or_default();
        let hash = base.content_hash.clone().unwrap_or_default();
        if !resource.bases.contains(&hash) && resource.bases.len() == MAX_BASES {
            return Ok(false);
        }
        resource.bases.insert(hash);
        if !proof.add_header(base.clone())? {
            return Ok(false);
        }
        self.io
            .send(&Frame::NeedVersions {
                version_ids: vec![base.version_id.clone()],
            })
            .await?;
        let length = match self.io.receive_frame().await? {
            Frame::VersionEnvelope {
                version,
                payload_len,
            } if version
                .clone()
                .into_header()
                .is_ok_and(|header| header.same_version_as(&base)) =>
            {
                payload_len
            }
            Frame::VersionUnavailable { version_id } if version_id == base.version_id => {
                return Ok(false)
            }
            Frame::Fault { code, message } => {
                return Err(ProtocolError::PeerFault { code, message })
            }
            _ => return Err(malformed("base payload response does not match its header")),
        };
        if length == 0 || length > MAX_ENCODED_BYTES as u64 {
            return Err(malformed("invalid base payload length"));
        }
        let cost = length as usize;
        let fits =
            cost.saturating_add(automatic::projection_reservation(cost)) <= proof.available();
        if !fits {
            log::info!("Sync ancestry budget for {}:{}: base {} needs {} retained bytes plus {} decode bytes; available {}", base.resource.kind.as_str(), base.resource.id, base.version_id, cost, automatic::projection_reservation(cost), proof.available());
            proof.exhausted(&base.resource);
        }
        let mut bytes = if fits {
            Vec::with_capacity(cost)
        } else {
            Vec::new()
        };
        let sink = if fits {
            Sink::Memory(&mut bytes)
        } else {
            Sink::Discard
        };
        if receive_blob(
            self.io,
            &BlobKey::Version(base.version_id.clone()),
            length,
            sink,
            ResumePoint::fresh(),
            self.ctx.faults.as_ref(),
            &mut self.chunks_seen,
        )
        .await?
        .is_none()
            || !fits
        {
            return Ok(false);
        }
        let bundle = VersionBundle {
            header: base,
            payload: Some(bytes),
        };
        validate_bundle(&bundle).map_err(|e| malformed(&e.to_string()))?;
        proof
            .resources
            .entry(bundle.header.resource.clone())
            .or_default()
            .auxiliary_bytes += cost;
        proof.bytes += cost;
        self.report.ancestry_payloads += 1;
        proof.overlay.payloads.insert(
            bundle.header.version_id,
            Arc::from(bundle.payload.expect("validated payload")),
        );
        Ok(true)
    }
}

#[cfg(test)]
mod tests;
