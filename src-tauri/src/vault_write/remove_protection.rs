use std::collections::BTreeMap;

use sqlx::SqliteConnection;

use super::commit::{begin_immediate, settle, store, Prepared};
use super::context::WriteContext;
use super::files::{sealed_source, Original, PortableFile};
use super::fresh_id;
use super::header::require_lineage;
use super::move_out::{apply_copy, extract_as, Extracted, Sink};
use super::private_membership::prepare_profile;
use super::restore::{journal_orphaned_holds, Heads};
use super::restore_journal::{record_original, record_thumbnail, remaining, JournalTarget};
use super::save::{open_write, refuse_conflicted, require_current_heads, OpenWrite};
use super::seal::{invalid, seal_tombstone};
use crate::aggregate::{
    apply_outgoing_links, apply_space_descriptor, apply_tag_descriptor, AggregateError,
    MemoryAggregateV1, SpaceDescriptorV1, SpaceMembershipRecord,
};
use crate::commands::spaces::protect::{Fault, Stage};
use crate::sync::exchange::disk::{DiskSpace, HostDisk};
use crate::vault::{ObjectRole, SealedProfile};
use crate::vault_locks::{files_held_by, has_plain_reference};
use crate::vault_session::{latest_profile, Projection, SessionEpoch, SessionResult, Sessions};

const UNREADABLE: &str =
    "Part of this Space can't be read on this device, so its protection stays. Nothing was changed.";
const CONFLICTED: &str = "Resolve this Space's sync conflicts first. Nothing was changed.";
const HELD_FILE_STAYS: &str =
    "A file of this Space is still used outside it and couldn't be put back in the library. Nothing was changed.";

pub struct RemovedProtection {
    pub space_id: String,
    pub slug: String,
    pub renamed: BTreeMap<String, String>,
    pub pending: usize,
    pub finished: bool,
}

struct Plan {
    space_id: String,
    renamed: BTreeMap<String, String>,
    extracted: Vec<Extracted>,
    cover: Option<PortableFile>,
    prepared: Prepared,
}

pub async fn remove_protection(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    space_id: &str,
    epoch: SessionEpoch,
) -> SessionResult<RemovedProtection> {
    remove_protection_observed(ctx, sessions, space_id, epoch, &|_| {}).await
}

pub async fn remove_protection_observed(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    space_id: &str,
    epoch: SessionEpoch,
    fault: Fault<'_>,
) -> SessionResult<RemovedProtection> {
    remove_protection_on(ctx, sessions, space_id, epoch, fault, &HostDisk).await
}

pub async fn remove_protection_on(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    space_id: &str,
    epoch: SessionEpoch,
    fault: Fault<'_>,
    disk: &dyn DiskSpace,
) -> SessionResult<RemovedProtection> {
    super::restore_journal::require_supported_platform(std::env::consts::OS)?;
    let open = open_write(sessions, space_id, Some(epoch)).await?;
    let profile = {
        let mut conn = ctx.pool.acquire().await?;
        latest_profile(&mut conn, &open.key).await?
    };
    require_room_to_restore(ctx, disk, largest_to_restore(&open, &profile))?;
    let plan = plan(ctx, &open, &profile).await?;
    let slug = write_plain_space(ctx, &open, &profile, &plan, fault).await?;
    fault(Stage::Committed);
    let key = open.key.clone();
    let (pending, finished) = match super::salvage::salvage_retired_on(ctx, &key, disk, fault).await
    {
        Ok(drained) => (drained.remaining, drained.finished),
        Err(error) => {
            log::warn!(
                "[vault_write] restoring files stopped and resumes with the password: {error}"
            );
            (
                remaining(ctx, &key.space_id().to_hex()).await.unwrap_or(1),
                false,
            )
        }
    };
    close_retired(ctx, sessions, open, space_id, epoch).await;
    Ok(RemovedProtection {
        space_id: plan.space_id,
        slug,
        renamed: plan.renamed,
        pending,
        finished,
    })
}

pub(super) fn largest_to_restore(open: &OpenWrite, profile: &SealedProfile) -> u64 {
    let projection = &open.session.projection;
    let references: Vec<&crate::vault::ObjectRef> = projection
        .list()
        .chain(projection.trashed())
        .flat_map(|memory| memory.lineage.object_refs.iter())
        .chain(profile.object_refs.iter())
        .collect();
    let mut thumbnails: BTreeMap<&str, u64> = BTreeMap::new();
    for reference in references
        .iter()
        .filter(|r| r.role == ObjectRole::Thumbnail)
    {
        let size = thumbnails
            .entry(reference.content_hash.as_str())
            .or_default();
        *size = (*size).max(reference.plaintext_len);
    }
    references
        .iter()
        .filter(|r| r.role == ObjectRole::Original)
        .map(|r| {
            r.plaintext_len
                + thumbnails
                    .get(r.content_hash.as_str())
                    .copied()
                    .unwrap_or(0)
        })
        .max()
        .unwrap_or(0)
}

pub(super) fn require_room_to_restore(
    ctx: &WriteContext<'_>,
    disk: &dyn DiskSpace,
    needed: u64,
) -> SessionResult<()> {
    let wanted = needed.saturating_add(super::restore_journal::RESTORE_RESERVE);
    let available = match disk.available_bytes(ctx.attachments()) {
        Ok(available) => available,
        Err(error) => {
            log::warn!(
                "[vault_write] free space could not be read before restoring files: {error}"
            );
            return Ok(());
        }
    };
    if available >= wanted {
        return Ok(());
    }
    Err(invalid(format!(
        "There isn't enough free space on this device. This needs about {} free and {} is available. Free some space and try again. Nothing was changed.",
        super::restore_journal::readable_size(wanted),
        super::restore_journal::readable_size(available)
    )))
}

async fn plan(
    ctx: &WriteContext<'_>,
    open: &OpenWrite,
    profile: &SealedProfile,
) -> SessionResult<Plan> {
    let projection = &open.session.projection;
    if projection.unreadable_blobs > 0 {
        return Err(invalid(UNREADABLE));
    }
    let ids = every_memory_id(projection);
    refuse_conflicted(projection, &ids)?;
    let space_id = fresh_id();
    let vault_id = open.key.space_id().to_hex();
    let renamed: BTreeMap<String, String> = ids.iter().map(|id| (id.clone(), fresh_id())).collect();
    let mut extracted = Vec::with_capacity(ids.len());
    for id in &ids {
        let mut item = extract_as(ctx, open, id, &renamed[id], profile).await?;
        point_at_plain_space(&mut item.aggregate, &vault_id, &space_id, &renamed);
        extracted.push(item);
    }
    let prepared = retirement(ctx, open, profile, &ids, Some((&space_id, &renamed)))?;
    Ok(Plan {
        space_id,
        renamed,
        extracted,
        cover: cover_of(ctx, open, profile).await?,
        prepared,
    })
}

pub(super) async fn close_retired(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    open: OpenWrite,
    space_id: &str,
    epoch: SessionEpoch,
) {
    drop(open);
    if super::garbage::collect_garbage(ctx, sessions, space_id, Some(epoch))
        .await
        .is_err()
    {
        log::warn!("[vault_write] a retired protected space's old versions wait for collection");
    }
    sessions.release_if_current(space_id, Some(epoch));
}

pub(super) async fn refuse_split_memories(
    conn: &mut SqliteConnection,
    open: &OpenWrite,
) -> SessionResult<()> {
    let versions = crate::vault_conflicts::load_versions(conn, &open.key)
        .await
        .map_err(|error| crate::vault_session::SessionError::Database(error.to_string()))?;
    if versions
        .values()
        .any(|group| crate::vault_conflicts::heads(group).len() > 1)
    {
        return Err(invalid(CONFLICTED));
    }
    Ok(())
}

pub(super) async fn mark_retired(conn: &mut SqliteConnection, space_id: &str) -> SessionResult<()> {
    sqlx::query("INSERT OR IGNORE INTO vault_retired (space_id) VALUES ($1)")
        .bind(space_id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

pub(super) fn every_memory_id(projection: &Projection) -> Vec<String> {
    projection
        .list()
        .chain(projection.trashed())
        .map(|memory| memory.aggregate.memory.id.clone())
        .collect()
}

pub(super) fn retirement(
    ctx: &WriteContext<'_>,
    open: &OpenWrite,
    profile: &SealedProfile,
    ids: &[String],
    conversion: Option<(&str, &BTreeMap<String, String>)>,
) -> SessionResult<Prepared> {
    let mut prepared = Prepared::empty();
    for id in ids {
        let lineage = require_lineage(open.session.projection.find_including_trashed(id))?;
        prepared
            .blobs
            .push(seal_tombstone(ctx, &open.key, id, lineage)?);
    }
    let mut retired = profile.clone();
    retired.retired = true;
    if let Some((space_id, renamed)) = conversion {
        retired.retired_into = Some(space_id.to_string());
        retired.retired_renamed = renamed.clone();
    }
    retired.space.image = None;
    retired.object_refs.clear();
    prepare_profile(&open.key, ctx.device, profile, &mut retired, &mut prepared)?;
    Ok(prepared)
}

pub(super) async fn let_go_of_held_files(
    ctx: &WriteContext<'_>,
    conn: &mut SqliteConnection,
    open: &OpenWrite,
    target: JournalTarget<'_>,
) -> SessionResult<()> {
    let departing = Heads::of(&open.session.projection);
    journal_orphaned_holds(conn, ctx.attachments(), &open.key, &departing, target).await?;
    let vault_id = open.key.space_id().to_hex();
    for held in files_held_by(&mut *conn, &vault_id).await? {
        if has_plain_reference(&mut *conn, &held.attachment_id).await? {
            return Err(invalid(HELD_FILE_STAYS));
        }
        sqlx::query(
            "DELETE FROM held_attachments WHERE attachment_id = $1 AND vault_space_id = $2",
        )
        .bind(&held.attachment_id)
        .bind(&vault_id)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

fn point_at_plain_space(
    aggregate: &mut MemoryAggregateV1,
    vault_id: &str,
    space_id: &str,
    renamed: &BTreeMap<String, String>,
) {
    for row in &mut aggregate.space_memberships {
        if row.space_id == vault_id {
            row.space_id = space_id.to_string();
        }
    }
    if !aggregate
        .space_memberships
        .iter()
        .any(|row| row.space_id == space_id)
    {
        aggregate.space_memberships.push(SpaceMembershipRecord {
            space_id: space_id.to_string(),
            position: None,
            added_at: aggregate.memory.created_at,
        });
    }
    for row in &mut aggregate.space_layouts {
        if row.space_id == vault_id {
            row.space_id = space_id.to_string();
        }
    }
    for link in &mut aggregate.outgoing_links {
        if let Some(target) = renamed.get(&link.target_memory_id) {
            link.target_memory_id = target.clone();
        }
    }
}

async fn cover_of(
    ctx: &WriteContext<'_>,
    open: &OpenWrite,
    profile: &SealedProfile,
) -> SessionResult<Option<PortableFile>> {
    let Some(record) = &profile.space.image else {
        return Ok(None);
    };
    let Some(reference) = profile.object_refs.iter().find(|reference| {
        reference.role == ObjectRole::Original && reference.content_hash == record.content_hash
    }) else {
        return Err(invalid(UNREADABLE));
    };
    let original = sealed_source(ctx.attachments(), &open.key, reference)?;
    let thumbnail = match profile.object_refs.iter().find(|reference| {
        reference.role == ObjectRole::Thumbnail && reference.content_hash == record.content_hash
    }) {
        Some(reference) => Some(
            super::files::open_sealed_thumbnail(ctx.attachments(), &open.key, reference).await?,
        ),
        None => None,
    };
    let mut record = record.clone();
    if thumbnail.is_none() {
        record.thumbnail = None;
    }
    Ok(Some(PortableFile {
        record,
        original: Original::Source(original),
        thumbnail,
    }))
}

fn plain_descriptor(profile: &SealedProfile, plan: &Plan) -> SpaceDescriptorV1 {
    let mut descriptor = profile.space.clone();
    descriptor.id = plan.space_id.clone();
    descriptor.image = plan.cover.as_ref().map(|cover| cover.record.clone());
    descriptor.updated_at = super::now_ms().max(descriptor.updated_at);
    descriptor
}

async fn write_plain_space(
    ctx: &WriteContext<'_>,
    open: &OpenWrite,
    profile: &SealedProfile,
    plan: &Plan,
    fault: Fault<'_>,
) -> SessionResult<String> {
    let vault_id = open.key.space_id().to_hex();
    let target = JournalTarget {
        vault_space_id: &vault_id,
        plain_space_id: Some(&plan.space_id),
    };
    let mut conn = ctx.pool.acquire().await?;
    begin_immediate(&mut conn).await?;
    let outcome = async {
        open.session.ensure_open()?;
        require_current_heads(&mut conn, &open.session, Some(profile)).await?;
        refuse_split_memories(&mut conn, open).await?;
        for tag in &profile.tags {
            apply_tag_descriptor(&mut conn, tag).await?;
        }
        super::restore_journal::record_run(&mut conn, target).await?;
        let slug = add_space(ctx, &mut conn, profile, plan, target).await?;
        refuse_unknown_places(&mut conn, &plan.extracted, &plan.space_id).await?;
        for item in &plan.extracted {
            apply_copy(ctx, &mut conn, item, &mut Sink::Journal(target)).await?;
        }
        link_copies(&mut conn, &plan.extracted).await?;
        keep_automatic_removals(&mut conn, profile, &plan.space_id).await?;
        let_go_of_held_files(ctx, &mut conn, open, target).await?;
        store(&mut conn, &plan.prepared).await?;
        fault(Stage::BeforeCommit);
        open.session.ensure_open()?;
        Ok(slug)
    }
    .await;
    settle(&mut conn, outcome).await
}

async fn add_space(
    ctx: &WriteContext<'_>,
    conn: &mut SqliteConnection,
    profile: &SealedProfile,
    plan: &Plan,
    target: JournalTarget<'_>,
) -> SessionResult<String> {
    let mut descriptor = plain_descriptor(profile, plan);
    let base = descriptor.slug.clone();
    let mut attempt = 1;
    let report = loop {
        match apply_space_descriptor(conn, &descriptor).await {
            Err(AggregateError::SlugTaken { .. }) if attempt < 100 => {
                attempt += 1;
                descriptor.slug = format!("{base}-{attempt}");
            }
            other => break other?,
        }
    };
    if let Some(cover) = &plan.cover {
        let hash = cover.record.content_hash.as_str();
        let of_role = |role: ObjectRole| {
            profile
                .object_refs
                .iter()
                .find(|reference| reference.role == role && reference.content_hash == hash)
        };
        if report
            .missing_file_hashes
            .iter()
            .any(|missing| missing == hash)
        {
            let original = of_role(ObjectRole::Original).ok_or_else(|| invalid(UNREADABLE))?;
            record_original(conn, target, original).await?;
        }
        if let (Some(thumbnail), Some(record)) =
            (of_role(ObjectRole::Thumbnail), &cover.record.thumbnail)
        {
            record_thumbnail(ctx, conn, target, thumbnail, hash, record).await?;
        }
    }
    Ok(descriptor.slug)
}

async fn refuse_unknown_places(
    conn: &mut SqliteConnection,
    extracted: &[Extracted],
    space_id: &str,
) -> SessionResult<()> {
    for item in extracted {
        let named = item
            .aggregate
            .space_layouts
            .iter()
            .map(|row| &row.space_id)
            .chain(
                item.aggregate
                    .space_memberships
                    .iter()
                    .map(|row| &row.space_id),
            )
            .filter(|id| id.as_str() != space_id);
        for other in named {
            let exists: bool =
                sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM spaces WHERE id = $1)")
                    .bind(other)
                    .fetch_one(&mut *conn)
                    .await?;
            if !exists {
                return Err(invalid("A memory in this Space names a Space this device doesn't have. Nothing was changed."));
            }
        }
    }
    Ok(())
}

pub(super) async fn link_copies(
    conn: &mut SqliteConnection,
    extracted: &[Extracted],
) -> SessionResult<()> {
    for item in extracted {
        if item.aggregate.outgoing_links.is_empty() {
            continue;
        }
        let report = apply_outgoing_links(
            conn,
            &item.aggregate.memory.id,
            &item.aggregate.outgoing_links,
        )
        .await?;
        if !report.unresolved_link_targets.is_empty() {
            return Err(invalid("A link in this Space points at a memory this device doesn't have. Nothing was changed."));
        }
    }
    Ok(())
}

async fn keep_automatic_removals(
    conn: &mut SqliteConnection,
    profile: &SealedProfile,
    space_id: &str,
) -> SessionResult<()> {
    let Some(state) = &profile.private_membership else {
        return Ok(());
    };
    for memory_id in state.removed.iter().filter(|id| state.blocks(id)) {
        sqlx::query(
            "INSERT OR IGNORE INTO space_memory_removals (space_id, memory_id)
             SELECT $1, id FROM memories WHERE id = $2",
        )
        .bind(space_id)
        .bind(memory_id)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}
