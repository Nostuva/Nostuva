use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use super::commit::{begin_immediate, discard_staged, publish_staged, settle, store, Prepared};
use super::context::WriteContext;
use super::files::{verify_hash, PortableFile};
use super::profile::profile_adding;
use super::restore::{finish_restoring, restore_orphaned_holds, Heads};
use super::seal::{invalid, seal_version, Draft};
use super::{fresh_id, now_ms};
use crate::aggregate::{MemoryAggregateV1, Package, SpaceMembershipRecord, TagDescriptorV1};
use crate::tags::tag_key;
use crate::vault::{ObjectRef, ObjectRole, SealedProfile, UnlockedSpace};
use crate::vault_session::{
    thumbnail_of, MediaTable, ProjectedMemory, Session, SessionEpoch, SessionError, SessionResult,
    Sessions,
};

pub struct MemoryDraft {
    pub aggregate: MemoryAggregateV1,
    pub new_files: Vec<PortableFile>,
    pub tag_spellings: Vec<String>,
}

pub struct WriteOutcome {
    pub memory_ids: Vec<String>,
    pub session: Option<Arc<Session>>,
}

pub(super) struct Change {
    pub upserts: Vec<ProjectedMemory>,
    pub removed: Vec<String>,
    pub tags: Option<Vec<TagDescriptorV1>>,
}

impl Change {
    pub fn memories(upserts: Vec<ProjectedMemory>, removed: Vec<String>) -> Self {
        Self {
            upserts,
            removed,
            tags: None,
        }
    }
}

pub(super) struct OpenWrite {
    pub session: Arc<Session>,
    pub key: Arc<UnlockedSpace>,
    pub _serialized: tokio::sync::OwnedMutexGuard<()>,
}

pub(super) async fn open_write(
    sessions: &Sessions,
    space_id: &str,
    epoch: Option<SessionEpoch>,
) -> SessionResult<OpenWrite> {
    let first = sessions.get(space_id, epoch)?;
    let serialized = first.serialize_writes().await;
    let session = sessions.get(space_id, epoch)?;
    session.ensure_open()?;
    let key = session.key();
    Ok(OpenWrite {
        session,
        key,
        _serialized: serialized,
    })
}

pub async fn save_memory(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    space_id: &str,
    epoch: Option<SessionEpoch>,
    draft: MemoryDraft,
) -> SessionResult<WriteOutcome> {
    let open = open_write(sessions, space_id, epoch).await?;
    save_opened(ctx, sessions, space_id, &open, draft).await
}

pub(super) async fn save_opened(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    space_id: &str,
    open: &OpenWrite,
    mut draft: MemoryDraft,
) -> SessionResult<WriteOutcome> {
    let memory_id = draft.aggregate.memory.id.clone();
    let existing = open
        .session
        .projection
        .get(&memory_id)
        .ok_or(SessionError::NotFound("memory"))?;
    refuse_conflicted(&open.session.projection, &[memory_id.clone()])?;
    let lineage = &existing.lineage;
    crate::pdf_annotations::preserve_layers(&existing.aggregate, &mut draft.aggregate);
    super::link_capture::forget_details_of_an_old_address(existing, &mut draft.aggregate)?;
    let spellings = SpellingRequest::of(&draft);
    let prepared_draft = editable_draft(space_id, &open.session, Some(existing), draft)?;
    let mut sealed = seal_version(ctx, &open.key, prepared_draft, Some(lineage)).await?;
    let tags = spellings
        .record(ctx, &open.key, &mut sealed.prepared, None)
        .await?;
    write_and_advance(ctx, sessions, &open.session, sealed.prepared, |media| {
        media.extend(sealed.media);
        Change {
            upserts: vec![sealed.projected],
            removed: Vec::new(),
            tags,
        }
    })
    .await
    .map(|session| WriteOutcome {
        memory_ids: vec![memory_id],
        session,
    })
}

pub async fn create_memory(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    space_id: &str,
    epoch: Option<SessionEpoch>,
    mut draft: MemoryDraft,
) -> SessionResult<WriteOutcome> {
    let open = open_write(sessions, space_id, epoch).await?;
    let memory_id = fresh_id();
    draft.aggregate.memory.id = memory_id.clone();
    let spellings = SpellingRequest::of(&draft);
    let prepared_draft = editable_draft(space_id, &open.session, None, draft)?;
    let mut sealed = seal_version(ctx, &open.key, prepared_draft, None).await?;
    let tags = spellings
        .record(ctx, &open.key, &mut sealed.prepared, Some(&memory_id))
        .await?;
    write_and_advance(ctx, sessions, &open.session, sealed.prepared, |media| {
        media.extend(sealed.media);
        Change {
            upserts: vec![sealed.projected],
            removed: Vec::new(),
            tags,
        }
    })
    .await
    .map(|session| WriteOutcome {
        memory_ids: vec![memory_id],
        session,
    })
}

pub(super) async fn write_and_advance(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    session: &Arc<Session>,
    prepared: Prepared,
    changes: impl FnOnce(&mut MediaTable) -> Change,
) -> SessionResult<Option<Arc<Session>>> {
    write_prepared(ctx, sessions, session, prepared, changes, None).await
}

pub(super) async fn write_and_advance_checked(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    session: &Arc<Session>,
    prepared: Prepared,
    changes: impl FnOnce(&mut MediaTable) -> Change,
    check: impl WriteGuard,
) -> SessionResult<Option<Arc<Session>>> {
    write_prepared(ctx, sessions, session, prepared, changes, Some(&check)).await
}

#[async_trait::async_trait]
pub(super) trait WriteGuard: Send + Sync {
    async fn check(&self, conn: &mut sqlx::SqliteConnection) -> SessionResult<()>;
}

#[async_trait::async_trait]
impl<F: Fn() -> SessionResult<()> + Send + Sync> WriteGuard for F {
    async fn check(&self, _: &mut sqlx::SqliteConnection) -> SessionResult<()> {
        self()
    }
}

type WriteCheck<'a> = Option<&'a dyn WriteGuard>;

async fn write_prepared(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    session: &Arc<Session>,
    prepared: Prepared,
    changes: impl FnOnce(&mut MediaTable) -> Change,
    check: WriteCheck<'_>,
) -> SessionResult<Option<Arc<Session>>> {
    let blob_ids = prepared
        .blob_ids()
        .inspect_err(|_| discard_staged(ctx.attachments(), &prepared.objects))?;
    let mut media = session.media_table().clone();
    let change = changes(&mut media);
    let heads = Heads::after(&session.projection, &change.upserts, &change.removed);
    if let Err(error) = commit_to_vault(ctx, session, &prepared, &heads, check).await {
        discard_staged(ctx.attachments(), &prepared.objects);
        return Err(error);
    }
    Ok(advance_with(sessions, session, &blob_ids, change, media))
}

pub(super) fn advance(
    sessions: &Sessions,
    session: &Arc<Session>,
    blob_ids: &[String],
    changes: impl FnOnce(&mut MediaTable) -> Change,
) -> Option<Arc<Session>> {
    let mut media = session.media_table().clone();
    let change = changes(&mut media);
    advance_with(sessions, session, blob_ids, change, media)
}

fn advance_with(
    sessions: &Sessions,
    session: &Arc<Session>,
    blob_ids: &[String],
    change: Change,
    media: MediaTable,
) -> Option<Arc<Session>> {
    let mut projection = session.projection.changed(change.upserts, &change.removed);
    projection.seen_blobs.extend(blob_ids.iter().cloned());
    if let Some(tags) = change.tags {
        projection.tags = tags;
    }
    let media = referenced_media(&projection, media);
    sessions.advance(session.successor(projection, media)).ok()
}

pub(super) fn refuse_conflicted(
    projection: &crate::vault_session::Projection,
    memory_ids: &[String],
) -> SessionResult<()> {
    let conflicted = memory_ids.iter().any(|id| {
        projection
            .find_including_trashed(id)
            .is_some_and(|memory| memory.conflicted)
    });
    if conflicted {
        return Err(SessionError::Invalid(
            "Resolve this memory's sync conflict before changing it".into(),
        ));
    }
    Ok(())
}

pub(super) fn referenced_media(
    projection: &crate::vault_session::Projection,
    mut media: MediaTable,
) -> MediaTable {
    let mut kept: BTreeSet<&str> = projection
        .including_trashed()
        .flat_map(|memory| {
            memory
                .media_ids
                .values()
                .chain(memory.thumbnail_ids.values())
        })
        .map(String::as_str)
        .collect();
    if let Some(cover) = &projection.space.image_media_id {
        kept.insert(cover);
    }
    media.retain(|media_id, _| kept.contains(media_id.as_str()));
    media
}

async fn commit_to_vault(
    ctx: &WriteContext<'_>,
    session: &Session,
    prepared: &Prepared,
    heads: &Heads,
    check: WriteCheck<'_>,
) -> SessionResult<()> {
    let key = session.key();
    let mut conn = ctx.pool.acquire().await?;
    begin_immediate(&mut conn).await?;
    let outcome = async {
        session.ensure_open()?;
        if let Some(check) = check {
            check.check(&mut conn).await?;
            require_current_heads(&mut conn, session, None).await?;
        }
        store(&mut conn, prepared).await?;
        let placements = restore_orphaned_holds(&mut conn, ctx.attachments(), &key, heads).await?;
        let final_check = async {
            session.ensure_open()?;
            if let Some(check) = check {
                check.check(&mut conn).await?;
            }
            Ok(())
        }
        .await;
        if let Err(error) = final_check {
            super::restore::discard_staged_copies(ctx.attachments(), &placements);
            return Err(error);
        }
        Ok(placements)
    }
    .await;
    let placements = settle(&mut conn, outcome).await?;
    drop(conn);
    publish_staged(ctx.attachments(), &prepared.objects)?;
    finish_restoring(ctx.pool, ctx.attachments(), &placements).await;
    Ok(())
}

pub(super) async fn require_current_heads(
    conn: &mut sqlx::SqliteConnection,
    session: &Session,
    profile: Option<&SealedProfile>,
) -> SessionResult<()> {
    let key = session.key();
    let mut has_new_profile = false;
    for id in crate::vault::blob_ids(conn, key.space_id()).await? {
        if session.projection.seen_blobs.contains(&id.to_hex()) {
            continue;
        }
        if profile.is_none() {
            return Err(SessionError::Stale);
        }
        let bytes = crate::vault::get_blob(conn, id)
            .await?
            .ok_or(SessionError::Stale)?;
        if crate::vault::open_profile(&key, &bytes).is_err() {
            return Err(SessionError::Stale);
        }
        has_new_profile = true;
    }
    if let Some(profile) = profile.filter(|_| has_new_profile) {
        if crate::vault_session::latest_profile(conn, &key).await? != *profile {
            return Err(SessionError::Stale);
        }
    }
    let conflicts: Vec<String> =
        sqlx::query_scalar("SELECT conflict_id FROM vault_conflicts WHERE space_id = $1")
            .bind(session.space_id())
            .fetch_all(conn)
            .await?;
    if conflicts
        .iter()
        .any(|id| !session.projection.seen_conflicts.contains(id))
    {
        return Err(SessionError::Stale);
    }
    Ok(())
}

struct SpellingRequest {
    keys_in_use: BTreeSet<String>,
    spellings: Vec<String>,
}

impl SpellingRequest {
    fn of(draft: &MemoryDraft) -> Self {
        Self {
            keys_in_use: draft
                .aggregate
                .tags
                .iter()
                .map(|tag| tag.tag_key.clone())
                .collect(),
            spellings: draft.tag_spellings.clone(),
        }
    }

    async fn record(
        self,
        ctx: &WriteContext<'_>,
        key: &UnlockedSpace,
        prepared: &mut Prepared,
        hand_added: Option<&str>,
    ) -> SessionResult<Option<Vec<TagDescriptorV1>>> {
        let mut by_key = BTreeMap::new();
        for spelling in self.spellings.iter().map(|spelling| spelling.trim()) {
            let key = tag_key(spelling);
            if !spelling.is_empty() && self.keys_in_use.contains(&key) {
                by_key.entry(key.clone()).or_insert(TagDescriptorV1 {
                    tag_key: key,
                    tag_name: spelling.to_string(),
                    color: None,
                    icon: None,
                    system_behavior: None,
                });
            }
        }
        if by_key.is_empty() && hand_added.is_none() {
            return Ok(None);
        }
        let mut conn = ctx.pool.acquire().await?;
        let update = profile_adding(
            &mut conn,
            key,
            ctx.device,
            by_key.into_values().collect(),
            hand_added,
        )
        .await?;
        Ok(update.map(|update| {
            if update.private_state_required {
                prepared.private_spaces.insert(key.space_id().to_hex());
            }
            prepared.blobs.push(update.blob);
            update.tags
        }))
    }
}

pub(super) fn editable_draft(
    space_id: &str,
    session: &Session,
    existing: Option<&ProjectedMemory>,
    draft: MemoryDraft,
) -> SessionResult<Draft> {
    let MemoryDraft {
        mut aggregate,
        new_files,
        tag_spellings: _,
    } = draft;
    let now = now_ms();
    place_in_space(space_id, session, existing, &mut aggregate, now);
    for file in &new_files {
        verify_hash(file)?;
    }
    let existing_refs: &[ObjectRef] =
        existing.map_or(&[][..], |memory| memory.lineage.object_refs.as_slice());
    let kept_refs = kept_references(existing_refs, &mut aggregate, &new_files)?;
    require_consistent_files(&aggregate)?;
    aggregate.validate()?;
    Ok(Draft {
        aggregate,
        new_files,
        kept_refs,
    })
}

fn place_in_space(
    space_id: &str,
    session: &Session,
    existing: Option<&ProjectedMemory>,
    aggregate: &mut MemoryAggregateV1,
    now: i64,
) {
    let memory = &mut aggregate.memory;
    memory.deleted_at = None;
    memory.updated_at = now;
    memory.created_at = match existing {
        Some(existing) => existing.aggregate.memory.created_at,
        None => now,
    };
    let previous = existing.and_then(|existing| {
        existing
            .aggregate
            .space_memberships
            .iter()
            .find(|membership| membership.space_id == space_id)
    });
    aggregate.space_memberships = vec![SpaceMembershipRecord {
        space_id: space_id.to_string(),
        position: previous
            .and_then(|membership| membership.position)
            .or_else(|| Some(next_position(space_id, session))),
        added_at: previous.map_or(now, |membership| membership.added_at),
    }];
    aggregate
        .space_layouts
        .retain(|layout| layout.space_id == space_id);
}

pub(super) fn next_position(space_id: &str, session: &Session) -> i64 {
    session
        .projection
        .list()
        .flat_map(|memory| &memory.aggregate.space_memberships)
        .filter(|membership| membership.space_id == space_id)
        .filter_map(|membership| membership.position)
        .max()
        .map_or(0, |highest| highest + 1)
}

fn kept_references(
    existing: &[ObjectRef],
    aggregate: &mut MemoryAggregateV1,
    new_files: &[PortableFile],
) -> SessionResult<Vec<ObjectRef>> {
    let new_hashes: BTreeSet<&str> = new_files
        .iter()
        .map(|file| file.record.content_hash.as_str())
        .collect();
    let wanted: BTreeSet<String> = aggregate
        .files
        .iter()
        .map(|file| file.content_hash.clone())
        .collect();
    for hash in &new_hashes {
        if !wanted.contains(*hash) {
            return Err(invalid("a new file is not part of the memory"));
        }
    }
    let originals: Vec<&ObjectRef> = existing
        .iter()
        .filter(|reference| reference.role == ObjectRole::Original)
        .collect();
    for hash in &wanted {
        let known = originals
            .iter()
            .any(|reference| &reference.content_hash == hash);
        if !known && !new_hashes.contains(hash.as_str()) {
            return Err(invalid("the memory names a file the space does not hold"));
        }
    }
    let nothing_removed = originals
        .iter()
        .all(|reference| wanted.contains(&reference.content_hash));
    let mut kept: Vec<ObjectRef> = originals
        .into_iter()
        .filter(|reference| wanted.contains(&reference.content_hash))
        .cloned()
        .collect();
    let snapshot = aggregate.clone();
    for file in &mut aggregate.files {
        if new_hashes.contains(file.content_hash.as_str()) {
            continue;
        }
        let linked = thumbnail_of(existing, &snapshot, file)
            .filter(|reference| nothing_removed || reference.content_hash == file.content_hash);
        match linked {
            Some(reference) => kept.push(reference.clone()),
            None => file.thumbnail = None,
        }
    }
    Ok(kept)
}

fn require_consistent_files(aggregate: &MemoryAggregateV1) -> SessionResult<()> {
    let hashes: BTreeSet<&str> = aggregate
        .files
        .iter()
        .map(|file| file.content_hash.as_str())
        .collect();
    let linked = aggregate
        .attachments
        .iter()
        .map(|link| link.content_hash.as_str())
        .chain(
            aggregate
                .voice
                .iter()
                .filter_map(|voice| voice.attachment_content_hash.as_deref()),
        );
    for hash in linked {
        if !hashes.contains(hash) {
            return Err(invalid("an attachment points at a file the memory lacks"));
        }
    }
    Ok(())
}

pub async fn save_pdf_layer(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    space_id: &str,
    epoch: Option<SessionEpoch>,
    memory_id: &str,
    original_hash: &str,
    expected: Option<&str>,
    bytes: Vec<u8>,
) -> SessionResult<String> {
    let bytes =
        crate::pdf_annotations::bind_layer(&bytes, original_hash, memory_id).map_err(invalid)?;
    let open = open_write(sessions, space_id, epoch).await?;
    let existing = open
        .session
        .projection
        .get(memory_id)
        .ok_or(SessionError::NotFound("memory"))?;
    if existing.conflicted {
        return Err(invalid(
            "Resolve this memory's sync conflict before saving PDF annotations",
        ));
    }
    let mut aggregate = existing.aggregate.clone();
    let record = crate::pdf_annotations::layer_file(&bytes);
    let hash = record.content_hash.clone();
    crate::pdf_annotations::update_aggregate(
        &mut aggregate,
        original_hash,
        expected,
        record.clone(),
    )
    .map_err(invalid)?;
    if expected == Some(hash.as_str()) {
        return Ok(hash);
    }
    let new_files = if existing
        .aggregate
        .files
        .iter()
        .any(|file| file.content_hash == hash)
    {
        Vec::new()
    } else {
        vec![PortableFile {
            record,
            original: super::files::Original::Source(crate::vault_stream::OriginalSource::Memory(
                Arc::new(zeroize::Zeroizing::new(bytes)),
            )),
            thumbnail: None,
        }]
    };
    let draft = MemoryDraft {
        aggregate,
        new_files,
        tag_spellings: Vec::new(),
    };
    let prepared = editable_draft(space_id, &open.session, Some(existing), draft)?;
    let sealed = seal_version(ctx, &open.key, prepared, Some(&existing.lineage)).await?;
    write_and_advance(ctx, sessions, &open.session, sealed.prepared, |media| {
        media.extend(sealed.media);
        Change::memories(vec![sealed.projected], Vec::new())
    })
    .await?;
    Ok(hash)
}
