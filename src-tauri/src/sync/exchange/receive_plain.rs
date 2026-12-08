use std::collections::HashSet;

use sqlx::{Connection, SqliteConnection};
use tokio::io::{AsyncRead, AsyncWrite};

use super::ancestry::{self, BatchProof};
use super::context::{FaultPoint, PeerIdentity, SyncContext};
use super::durability::{require_full_synchronous, restore_synchronous};
use super::files::resolve_inside;
use super::partial::ResumePoint;
use super::puller::{ManifestCursor, Pull};
use super::references;
use super::transfer::{receive_blob, Sink};
use crate::aggregate::{
    apply_memory_aggregate, apply_space_descriptor, apply_tag_descriptor, AggregateError,
    FileRecord, MemoryAggregateV1, Package, SpaceDescriptorV1, TagDescriptorV1, MAX_ENCODED_BYTES,
};
use crate::storage_paths::{attachment_relpath, thumbnail_relpath};
use crate::sync::capture::{ReceiveTransaction, ResourceKind, ResourceRef};
use crate::sync::protocol::{
    AckEntry, BlobKey, Frame, ManifestEntry, ManifestScope, ProtocolError, WireVersion,
    MAX_NEED_ITEMS,
};
use crate::sync::versions::{
    accept_remote, commit_resource, load_header, load_payload, local_head, record_peer_holds,
    settle_tombstones_on, Causality, Received, VersionBundle, VersionHeader,
};
use crate::vault_locks::is_sealed_resource;

const MAX_BATCH_PAYLOAD_BYTES: u64 = 32 * 1024 * 1024;
const MAX_BATCH_VERSIONS: usize = 64;

pub struct Offered {
    pub wire: WireVersion,
    pub header: VersionHeader,
    pub payload_len: u64,
}

pub enum Decoded {
    Tombstone,
    Memory(Box<MemoryAggregateV1>),
    Space(Box<SpaceDescriptorV1>),
    Tag(TagDescriptorV1),
}

pub struct Prepared {
    pub bundle: VersionBundle,
    pub decoded: Decoded,
}

impl Prepared {
    pub fn resource(&self) -> &ResourceRef {
        &self.bundle.header.resource
    }

    pub fn version_id(&self) -> &str {
        &self.bundle.header.version_id
    }

    fn validate(&self) -> Result<(), String> {
        let header = &self.bundle.header;
        header.validate().map_err(|error| error.to_string())?;
        if header.content_hash.as_deref()
            != self
                .bundle
                .payload
                .as_deref()
                .map(crate::sync::versions::content_hash)
                .as_deref()
        {
            return Err("payload does not match its content hash".into());
        }
        let identity = match &self.decoded {
            Decoded::Tombstone if header.tombstone => return Ok(()),
            Decoded::Memory(package) if header.resource.kind == ResourceKind::Memory => {
                &package.memory.id
            }
            Decoded::Space(package) if header.resource.kind == ResourceKind::Space => &package.id,
            Decoded::Tag(package) if header.resource.kind == ResourceKind::Tag => &package.tag_key,
            _ => return Err("payload kind does not match its header".into()),
        };
        if identity != &header.resource.id {
            return Err("payload describes a different resource".into());
        }
        Ok(())
    }

    pub fn files(&self) -> Vec<&FileRecord> {
        match &self.decoded {
            Decoded::Memory(aggregate) => aggregate.files.iter().collect(),
            Decoded::Space(descriptor) => descriptor.image.iter().collect(),
            Decoded::Tombstone | Decoded::Tag(_) => Vec::new(),
        }
    }
}

pub(crate) fn decode(header: &VersionHeader, payload: Option<&[u8]>) -> Result<Decoded, String> {
    let Some(bytes) = payload else {
        return Ok(Decoded::Tombstone);
    };
    let decoded = match header.resource.kind {
        ResourceKind::Memory => {
            MemoryAggregateV1::decode(bytes).map(|p| Decoded::Memory(Box::new(p)))
        }
        ResourceKind::Space => {
            SpaceDescriptorV1::decode(bytes).map(|p| Decoded::Space(Box::new(p)))
        }
        ResourceKind::Tag => TagDescriptorV1::decode(bytes).map(Decoded::Tag),
    };
    decoded.map_err(|e| e.to_string())
}

enum Outcome {
    Applied {
        received: Received,
        deleted_memory: bool,
    },
    KeptSealed,
    Deferred {
        race: bool,
        reason: &'static str,
    },
    Rejected(String),
}

impl<R, W> Pull<'_, R, W>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    pub(super) async fn pull_plain(&mut self) -> Result<(), ProtocolError> {
        let mut cursor = ManifestCursor::default();
        while !cursor.finished {
            let entries = self.next_page(ManifestScope::Plain, &mut cursor).await?;
            let offered = self.select_wanted(entries).await?;
            for batch in batches(offered) {
                self.receive_versions(batch).await?;
                if !self.stream_usable {
                    return Ok(());
                }
            }
        }
        Ok(())
    }

    async fn select_wanted(
        &mut self,
        entries: Vec<ManifestEntry>,
    ) -> Result<Vec<Offered>, ProtocolError> {
        let mut wanted = Vec::new();
        let mut held = Vec::new();
        let mut conn = self.ctx.pool.acquire().await?;
        for entry in entries {
            let ManifestEntry::Head {
                version,
                payload_len,
            } = entry
            else {
                return Err(ProtocolError::Malformed(
                    "a vault entry in the plain manifest".to_string(),
                ));
            };
            let header = match version.clone().into_header() {
                Ok(header) => header,
                Err(error) => {
                    self.report
                        .reject(format!("version {}", version.version_id), error);
                    continue;
                }
            };
            if header.tombstone == (payload_len > 0) || payload_len > MAX_ENCODED_BYTES as u64 {
                self.report.reject(
                    format!("version {}", header.version_id),
                    "payload length does not fit the version",
                );
                continue;
            }
            let known = load_header(&mut conn, &header.version_id)
                .await
                .map_err(|error| ProtocolError::Local(error.to_string()))?;
            if known
                .as_ref()
                .is_some_and(|known| !known.same_version_as(&header))
            {
                self.report.reject(
                    format!("version {}", header.version_id),
                    "known version has different metadata",
                );
                continue;
            }
            let local = local_head(&mut conn, &header.resource)
                .await
                .map_err(|error| ProtocolError::Local(error.to_string()))?;
            let needs_comparison = local.as_ref().is_none_or(|head| {
                matches!(
                    header.vector.compare(&head.vector),
                    Causality::Equal | Causality::Dominates
                ) && !head.satisfies_advertised(&header)
            });
            let needs_payload = known.is_some()
                && local
                    .as_ref()
                    .is_none_or(|head| header.vector.compare(&head.vector) != Causality::Dominated)
                && !header.tombstone
                && load_payload(&mut conn, &header.version_id)
                    .await
                    .map_err(|error| ProtocolError::Local(error.to_string()))?
                    .is_none();
            if known.is_some() && !needs_comparison && !needs_payload {
                held.push(header);
                continue;
            }
            if is_sealed_resource(&mut *conn, &header.resource).await? {
                self.report.kept_sealed += 1;
                continue;
            }
            if known.is_none()
                && local
                    .as_ref()
                    .is_some_and(|head| head.satisfies_advertised(&header))
            {
                self.report.behind += 1;
                continue;
            }
            wanted.push(Offered {
                wire: version,
                header,
                payload_len,
            });
        }
        drop(conn);
        self.note_already_held(held).await?;
        Ok(wanted)
    }

    async fn note_already_held(&mut self, held: Vec<VersionHeader>) -> Result<(), ProtocolError> {
        if held.is_empty() {
            return Ok(());
        }
        let mut tx = self.ctx.pool.begin_with("BEGIN IMMEDIATE").await?;
        for header in &held {
            record_peer_holds(&mut tx, &self.peer.device, header)
                .await
                .map_err(|e| ProtocolError::Local(e.to_string()))?;
        }
        tx.commit().await?;
        self.report.already_known += held.len() as u32;
        let acks = held
            .iter()
            .map(|header| AckEntry {
                key: BlobKey::Version(header.version_id.clone()),
                sha256: header.content_hash.clone(),
            })
            .collect();
        self.send_acks(acks).await
    }

    async fn receive_versions(&mut self, batch: Vec<Offered>) -> Result<(), ProtocolError> {
        super::provider::check_dashboard_compatibility(self.ctx, self.peer_dashboard_visibility)
            .await?;
        super::provider::check_automatic_spaces_compatibility(self.ctx, self.peer_automatic_spaces)
            .await?;
        let prepared = self.fetch_versions(batch).await?;
        let prepared = self.leave_sealed_resources(prepared).await?;
        let usable = self.fetch_files_for(prepared).await?;
        if usable.is_empty() {
            return Ok(());
        }
        self.ctx.faults.reached(FaultPoint::FilesPublished)?;
        self.receive_usable(usable, &mut BatchProof::new()).await
    }

    pub(super) async fn receive_usable(
        &mut self,
        usable: Vec<Prepared>,
        proof: &mut BatchProof,
    ) -> Result<(), ProtocolError> {
        let mut pending: Vec<usize> = (0..usable.len()).collect();
        let mut acks = Vec::new();
        for attempt in 0..=2 {
            for index in &pending {
                self.prepare_proof(proof, &usable[*index].bundle).await?;
            }
            self.ctx.faults.reached(FaultPoint::ProofPlanned)?;
            let items: Vec<_> = pending.iter().map(|index| &usable[*index]).collect();
            let outcomes = self.apply_batch(&items, proof).await?;
            self.ctx.faults.reached(FaultPoint::AfterCommit)?;
            let mut retry = Vec::new();
            for (index, outcome) in pending.into_iter().zip(outcomes) {
                let prepared = &usable[index];
                match outcome {
                    Outcome::Applied {
                        received,
                        deleted_memory,
                    } => {
                        self.tally(&received);
                        Self::queue_display_copies(prepared);
                        if deleted_memory {
                            self.report
                                .deleted_memories
                                .push(prepared.resource().id.clone());
                        }
                        acks.push(AckEntry {
                            key: BlobKey::Version(prepared.version_id().to_string()),
                            sha256: prepared.bundle.header.content_hash.clone(),
                        });
                    }
                    Outcome::KeptSealed => {
                        self.report.kept_sealed += 1;
                        self.remove_unreferenced_files(prepared).await;
                    }
                    Outcome::Deferred { race, reason } => {
                        log::info!(
                            "Sync deferred {}:{}: {} (attempt {})",
                            prepared.resource().kind.as_str(),
                            prepared.resource().id,
                            reason,
                            attempt + 1
                        );
                        if race && attempt < 2 {
                            retry.push(index);
                        } else {
                            self.report.reject(
                                format!("version {}", prepared.version_id()),
                                format!("{reason}; retry on the next sync"),
                            );
                        }
                    }
                    Outcome::Rejected(reason) => self
                        .report
                        .reject(format!("version {}", prepared.version_id()), reason),
                }
            }
            if retry.is_empty() {
                break;
            }
            pending = retry;
        }
        if self.stream_usable {
            self.send_acks(acks).await?;
            self.ctx.faults.reached(FaultPoint::AfterAck)?;
        }
        Ok(())
    }

    async fn leave_sealed_resources(
        &mut self,
        prepared: Vec<Prepared>,
    ) -> Result<Vec<Prepared>, ProtocolError> {
        let mut conn = self.ctx.pool.acquire().await?;
        let mut open = Vec::with_capacity(prepared.len());
        for item in prepared {
            if is_sealed_resource(&mut *conn, item.resource()).await? {
                self.report.kept_sealed += 1;
            } else {
                open.push(item);
            }
        }
        Ok(open)
    }

    async fn remove_unreferenced_files(&self, item: &Prepared) {
        for file in item.files() {
            let known: Result<Option<i64>, _> =
                sqlx::query_scalar("SELECT 1 FROM attachments WHERE content_hash = $1")
                    .bind(&file.content_hash)
                    .fetch_optional(&self.ctx.pool)
                    .await;
            if !matches!(known, Ok(None))
                || !matches!(
                    crate::sync::snapshots::holds::is_held(&self.ctx.pool, &file.content_hash).await,
                    Ok(false)
                )
            {
                continue;
            }
            for relpath in [
                attachment_relpath(&file.content_hash, &file.mime_type),
                thumbnail_relpath(&file.content_hash),
            ] {
                if let Ok(path) = resolve_inside(&self.ctx.attachments, &relpath) {
                    let _ = tokio::fs::remove_file(path).await;
                }
            }
            let root = self.ctx.attachments.clone();
            let hash = file.content_hash.clone();
            let _ = tokio::task::spawn_blocking(move || {
                crate::media::derived::discard(&root, &hash);
            })
            .await;
        }
    }

    /// Images arrive before their rows exist, so their copies are queued once the rows commit.
    fn queue_display_copies(item: &Prepared) {
        for file in item.files() {
            crate::media::derived::enqueue(crate::media::derived::Job {
                hash: file.content_hash.clone(),
                mime_type: file.mime_type.clone(),
                long_edge: crate::media::derived::long_edge(file.width, file.height),
            });
        }
    }

    fn tally(&mut self, received: &Received) {
        match received {
            Received::AlreadyKnown => self.report.already_known += 1,
            Received::RemoteIsBehind => self.report.behind += 1,
            Received::Inserted => self.report.inserted += 1,
            Received::FastForwarded => self.report.fast_forwarded += 1,
            Received::Converged { .. }
            | Received::Respelled { .. }
            | Received::AnalysisMerged { .. } => self.report.converged += 1,
            Received::Conflict { .. } => self.report.conflicts += 1,
        }
    }

    async fn fetch_versions(
        &mut self,
        batch: Vec<Offered>,
    ) -> Result<Vec<Prepared>, ProtocolError> {
        let ids: Vec<String> = batch.iter().map(|o| o.header.version_id.clone()).collect();
        self.report.requested_versions += ids.len() as u32;
        self.publish_progress();
        self.io
            .send(&Frame::NeedVersions { version_ids: ids })
            .await?;
        let mut prepared = Vec::new();
        for offered in batch {
            let id = offered.header.version_id.clone();
            match self.io.receive_frame().await? {
                Frame::VersionEnvelope {
                    version,
                    payload_len,
                } if version == offered.wire && payload_len == offered.payload_len => {}
                Frame::VersionUnavailable { version_id } if version_id == id => {
                    self.report.reject(
                        format!("version {id}"),
                        "the other device no longer has this version's content",
                    );
                    continue;
                }
                Frame::Fault { code, message } => {
                    return Err(ProtocolError::PeerFault { code, message })
                }
                _ => return Err(ProtocolError::Unexpected("the version that was asked for")),
            }
            let payload = if offered.payload_len > 0 {
                let mut bytes = Vec::with_capacity(offered.payload_len as usize);
                let received = receive_blob(
                    self.io,
                    &BlobKey::Version(id.clone()),
                    MAX_ENCODED_BYTES as u64,
                    Sink::Memory(&mut bytes),
                    ResumePoint::fresh(),
                    self.ctx.faults.as_ref(),
                    &mut self.chunks_seen,
                )
                .await?;
                if received.is_none() {
                    self.report
                        .reject(format!("version {id}"), "payload unavailable");
                    continue;
                }
                Some(bytes)
            } else {
                None
            };
            match decode(&offered.header, payload.as_deref()) {
                Ok(decoded) => {
                    let item = Prepared {
                        bundle: VersionBundle {
                            header: offered.header,
                            payload,
                        },
                        decoded,
                    };
                    match item.validate() {
                        Ok(()) => prepared.push(item),
                        Err(reason) => self.report.reject(format!("version {id}"), reason),
                    }
                }
                Err(reason) => self.report.reject(format!("version {id}"), reason),
            }
        }
        Ok(prepared)
    }

    async fn apply_batch(
        &mut self,
        prepared: &[&Prepared],
        proof: &BatchProof,
    ) -> Result<Vec<Outcome>, ProtocolError> {
        let resources: Vec<ResourceRef> = prepared.iter().map(|p| p.resource().clone()).collect();
        let mut conn = self.ctx.pool.acquire().await?;
        let previous = require_full_synchronous(&mut conn).await?;
        let mut rx = ReceiveTransaction::begin_immediate_on(&mut conn, &resources).await?;
        let mut outcomes = Vec::with_capacity(prepared.len());
        for item in prepared {
            outcomes.push(
                self.apply_in_savepoint(rx.connection(), item, proof)
                    .await?,
            );
            if matches!(item.decoded, Decoded::Memory(_)) {
                sqlx::query("INSERT OR IGNORE INTO automatic_space_pending_receives
                    SELECT id, ?1 FROM memories WHERE id = ?2
                    AND EXISTS (SELECT 1 FROM vault_format_requirements)
                    AND NOT EXISTS (SELECT 1 FROM app_meta,
                      json_each(CASE WHEN json_valid(app_meta.value) THEN app_meta.value ELSE '[]' END) removed
                      WHERE app_meta.key = 'sync_removed_devices' AND json_extract(removed.value, '$.devicePubHex') = ?1)")
                    .bind(self.peer.device.as_str()).bind(&item.resource().id)
                    .execute(rx.connection()).await?;
            }
        }
        settle_tombstones_on(rx.connection())
            .await
            .map_err(|e| ProtocolError::Local(e.to_string()))?;
        self.ctx.faults.reached(FaultPoint::BeforeCommit)?;
        rx.commit().await?;
        restore_synchronous(&mut conn, previous).await?;
        Ok(outcomes)
    }

    async fn apply_in_savepoint(
        &self,
        conn: &mut SqliteConnection,
        item: &Prepared,
        proof: &BatchProof,
    ) -> Result<Outcome, ProtocolError> {
        let mut savepoint = conn.begin().await?;
        match apply_one(&mut savepoint, self.ctx, self.peer, item, proof).await {
            Ok(outcome) => {
                savepoint.commit().await?;
                Ok(outcome)
            }
            Err(reason) => {
                savepoint.rollback().await?;
                Ok(Outcome::Rejected(reason))
            }
        }
    }
}

fn batches(offered: Vec<Offered>) -> Vec<Vec<Offered>> {
    let mut batches: Vec<Vec<Offered>> = Vec::new();
    let mut bytes = 0u64;
    for item in offered {
        let fits = batches.last().is_some_and(|batch| {
            batch.len() < MAX_BATCH_VERSIONS.min(MAX_NEED_ITEMS)
                && bytes + item.payload_len <= MAX_BATCH_PAYLOAD_BYTES
        });
        if !fits {
            batches.push(Vec::new());
            bytes = 0;
        }
        bytes += item.payload_len;
        batches
            .last_mut()
            .expect("a batch was just pushed")
            .push(item);
    }
    batches
}

async fn apply_one(
    conn: &mut SqliteConnection,
    ctx: &SyncContext,
    peer: &PeerIdentity,
    item: &Prepared,
    proof: &BatchProof,
) -> Result<Outcome, String> {
    if is_sealed_resource(&mut *conn, item.resource())
        .await
        .map_err(|e| e.to_string())?
    {
        return Ok(Outcome::KeptSealed);
    }
    if proof.deferred.contains(item.resource()) {
        return Ok(Outcome::Deferred {
            race: false,
            reason: if proof.waiting.contains(item.resource()) {
                "ancestry proof is postponed with backoff"
            } else {
                "the shared ancestry memory budget was exhausted"
            },
        });
    }
    commit_resource(conn, &ctx.device, item.resource())
        .await
        .map_err(|error| error.to_string())?;
    if let Some(planned) = proof.planned_heads.get(item.resource()) {
        let current = local_head(conn, item.resource())
            .await
            .map_err(|error| error.to_string())?;
        let unchanged = match (planned, &current) {
            (Some(planned), Some(current)) => planned.same_version_as(current),
            (None, None) => true,
            _ => false,
        };
        if !unchanged {
            return Ok(Outcome::Deferred {
                race: true,
                reason: "local content kept changing while sync checked its history",
            });
        }
        let decision = ancestry::classify(conn, proof, &item.bundle)
            .await
            .map_err(|error| error.to_string())?;
        if matches!(
            &decision,
            crate::sync::versions::automatic::AutomaticDecision::Limited(
                crate::sync::versions::automatic::ProofLimit::Pool
            )
        ) && matches!(
            proof.memory_limit(item.resource()),
            crate::sync::versions::automatic::ProofLimit::Pool
        ) {
            return Ok(Outcome::Deferred {
                race: false,
                reason: "the shared ancestry memory budget was exhausted",
            });
        }
        if !proof.unavailable.contains(item.resource())
            && !ancestry::persist_decision(conn, proof, decision)
                .await
                .map_err(|error| error.to_string())?
        {
            return Ok(Outcome::Deferred {
                race: true,
                reason: "local content kept changing while sync checked its history",
            });
        }
    }
    let received = accept_remote(conn, &ctx.device, &peer.device, &item.bundle)
        .await
        .map_err(|e| e.to_string())?;
    let mut deleted_memory = false;
    if received.needs_apply() {
        deleted_memory = apply_decoded(conn, item).await?;
    }
    Ok(Outcome::Applied {
        received,
        deleted_memory,
    })
}

pub(crate) async fn apply_decoded(
    conn: &mut SqliteConnection,
    item: &Prepared,
) -> Result<bool, String> {
    let resource = item.resource();
    match &item.decoded {
        Decoded::Tombstone => delete_resource(conn, resource).await,
        Decoded::Memory(aggregate) => {
            let previous_payload: Option<String> = if aggregate.memory.kind == "link" {
                sqlx::query_scalar("SELECT payload_json FROM memories WHERE id = $1")
                    .bind(&resource.id)
                    .fetch_optional(&mut *conn)
                    .await
                    .map_err(|error| error.to_string())?
                    .flatten()
            } else {
                None
            };
            let report = apply_memory_aggregate(conn, aggregate)
                .await
                .map_err(|e| e.to_string())?;
            if aggregate.memory.kind == "link" && aggregate.memory.deleted_at.is_none() {
                crate::links::store::received_capture(
                    conn,
                    &resource.id,
                    previous_payload.as_deref(),
                    aggregate.memory.payload_json.as_deref(),
                )
                .await?;
            } else if aggregate.memory.kind != "link" {
                // A peer promoted this link to its downloaded file; local link work is obsolete.
                sqlx::query("DELETE FROM link_capture_jobs WHERE memory_id = $1")
                    .bind(&resource.id)
                    .execute(&mut *conn)
                    .await
                    .map_err(|error| error.to_string())?;
            }
            references::record(conn, &resource.id, item.version_id(), &report)
                .await
                .map_err(|e| e.to_string())?;
            Ok(false)
        }
        Decoded::Space(descriptor) => {
            apply_space(conn, descriptor).await?;
            Ok(false)
        }
        Decoded::Tag(descriptor) => {
            apply_tag_descriptor(conn, descriptor)
                .await
                .map_err(|e| e.to_string())?;
            Ok(false)
        }
    }
}

async fn apply_space(
    conn: &mut SqliteConnection,
    descriptor: &SpaceDescriptorV1,
) -> Result<(), String> {
    match apply_space_descriptor(conn, descriptor).await {
        Ok(_) => Ok(()),
        Err(AggregateError::SlugTaken { .. }) => {
            let mut renamed = descriptor.clone();
            let suffix: String = descriptor.id.chars().take(6).collect();
            renamed.slug = format!("{}-{suffix}", descriptor.slug);
            apply_space_descriptor(conn, &renamed)
                .await
                .map(|_| ())
                .map_err(|e| e.to_string())
        }
        Err(error) => Err(error.to_string()),
    }
}

pub(crate) async fn delete_resource(
    conn: &mut SqliteConnection,
    resource: &ResourceRef,
) -> Result<bool, String> {
    let (sql, is_memory) = match resource.kind {
        ResourceKind::Memory => ("DELETE FROM memories WHERE id = $1", true),
        ResourceKind::Space => ("DELETE FROM spaces WHERE id = $1", false),
        ResourceKind::Tag => ("DELETE FROM tag_meta WHERE tag_key = $1", false),
    };
    let deleted = sqlx::query(sql)
        .bind(&resource.id)
        .execute(&mut *conn)
        .await
        .map_err(|e| e.to_string())?;
    if is_memory {
        references::clear(conn, &resource.id)
            .await
            .map_err(|e| e.to_string())?;
    }
    Ok(is_memory && deleted.rows_affected() > 0)
}

pub fn distinct_hashes<'a>(files: impl Iterator<Item = &'a FileRecord>) -> Vec<&'a FileRecord> {
    let mut seen = HashSet::new();
    files
        .filter(|file| seen.insert(file.content_hash.clone()))
        .collect()
}
