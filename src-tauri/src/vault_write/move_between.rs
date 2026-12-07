use super::commit::{begin_immediate, discard_staged, publish_staged, settle, store, Prepared};
use super::context::WriteContext;
use super::header::require_lineage;
use super::move_out::{extract, MoveOutcome};
use super::now_ms;
use super::private_membership::prepare_profile;
use super::restore::{finish_restoring, restore_orphaned_holds, Heads, Placement};
use super::save::{advance, open_write, require_current_heads, Change, OpenWrite};
use super::seal::{invalid, seal_tombstone, seal_version, Draft};
use crate::aggregate::SpaceMembershipRecord;
use crate::vault_locks::repoint_holds;
use crate::vault_session::{MediaTable, Session, SessionEpoch, SessionResult, Sessions};

pub async fn move_between_spaces(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    from_space: &str,
    from_epoch: Option<SessionEpoch>,
    to_space: &str,
    to_epoch: Option<SessionEpoch>,
    memory_ids: &[String],
) -> SessionResult<MoveOutcome> {
    move_between_registries(
        ctx,
        (sessions, from_space, from_epoch),
        (sessions, to_space, to_epoch),
        memory_ids,
    )
    .await
}

pub async fn move_to_locked_space(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    from_space: &str,
    from_epoch: SessionEpoch,
    key: std::sync::Arc<crate::vault::UnlockedSpace>,
    memory_ids: &[String],
) -> SessionResult<MoveOutcome> {
    let to_space = key.space_id().to_hex();
    if let Ok(target) = sessions.get(&to_space, None) {
        return move_between_spaces(
            ctx,
            sessions,
            from_space,
            Some(from_epoch),
            &to_space,
            Some(target.epoch),
            memory_ids,
        )
        .await;
    }

    let temporary = Sessions::default();
    let (projection, media) = {
        let mut conn = ctx.pool.acquire().await?;
        crate::vault_session::load_sealed(&mut conn, &key).await?
    };
    let target = temporary.install(Session::new(
        key,
        crate::vault_session::Projection::build(projection),
        media,
    ));
    let result = move_between_registries(
        ctx,
        (sessions, from_space, Some(from_epoch)),
        (&temporary, &to_space, Some(target.epoch)),
        memory_ids,
    )
    .await;
    temporary.release_all();
    result
}

type Endpoint<'a> = (&'a Sessions, &'a str, Option<SessionEpoch>);

async fn move_between_registries(
    ctx: &WriteContext<'_>,
    from: Endpoint<'_>,
    to: Endpoint<'_>,
    memory_ids: &[String],
) -> SessionResult<MoveOutcome> {
    let (source_sessions, from_space, _) = from;
    let (target_sessions, to_space, _) = to;
    if from_space == to_space {
        return Err(invalid("the memory is already in that space"));
    }
    let source_first = from_space < to_space;
    let (first, second) = if source_first { (from, to) } else { (to, from) };
    let locked_first = open_write(first.0, first.1, first.2).await?;
    let locked_second = open_write(second.0, second.1, second.2).await?;
    let (source, target) = if source_first {
        (&locked_first, &locked_second)
    } else {
        (&locked_second, &locked_first)
    };

    super::save::refuse_conflicted(&source.session.projection, memory_ids)?;
    let memory_ids = memory_ids
        .iter()
        .cloned()
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    for id in &memory_ids {
        require_lineage(source.session.projection.get(id))?;
    }

    let source_profile = {
        let mut conn = ctx.pool.acquire().await?;
        crate::vault_session::latest_profile(&mut conn, &source.key).await?
    };
    let mut sealed_target = Prepared::empty();
    let mut projected = Vec::new();
    let mut media = MediaTable::new();
    let mut tombstones = Prepared::empty();
    let mut tag_descriptors = Vec::new();
    let mut private_copies = Vec::new();
    let mut moved = Vec::new();
    let mut moved_hashes = Vec::new();
    for memory_id in &memory_ids {
        let item = extract(ctx, source, memory_id, &source_profile)
            .await
            .inspect_err(|_| discard_staged(ctx.attachments(), &sealed_target.objects))?;
        moved_hashes.extend(
            item.files
                .iter()
                .map(|file| file.record.content_hash.clone()),
        );
        let lineage = require_lineage(source.session.projection.get(memory_id))?;
        tombstones
            .blobs
            .push(seal_tombstone(ctx, &source.key, memory_id, lineage)?);
        let mut aggregate = item.aggregate;
        private_copies.push(aggregate.clone());
        aggregate.space_removals.clear();
        aggregate.space_memberships = vec![SpaceMembershipRecord {
            space_id: to_space.to_string(),
            position: None,
            added_at: now_ms(),
        }];
        moved.push((item.old_id, aggregate.memory.id.clone()));
        let version = seal_version(
            ctx,
            &target.key,
            Draft {
                aggregate,
                new_files: item.files,
                kept_refs: Vec::new(),
            },
            None,
        )
        .await;
        let version = match version {
            Ok(version) => version,
            Err(error) => {
                discard_staged(ctx.attachments(), &sealed_target.objects);
                return Err(error);
            }
        };
        sealed_target.absorb(version.prepared);
        projected.push(version.projected);
        media.extend(version.media);
        tag_descriptors.extend(item.tags);
    }

    let source_heads = Heads::after(&source.session.projection, &[], &memory_ids);
    let committed = commit_both(
        ctx,
        Handover {
            source,
            target,
            source_profile: &source_profile,
            moved_hashes: &moved_hashes,
            source_heads: &source_heads,
            private_copies: &private_copies,
        },
        &mut sealed_target,
        &tombstones,
        tag_descriptors,
    )
    .await;
    let Committed {
        tags,
        placements,
        source_blob_ids,
        target_blob_ids,
    } = match committed {
        Ok(committed) => committed,
        Err(error) => {
            discard_staged(ctx.attachments(), &sealed_target.objects);
            return Err(error);
        }
    };
    publish_staged(ctx.attachments(), &sealed_target.objects)?;
    finish_restoring(ctx.pool, ctx.attachments(), &placements).await;

    let removed = memory_ids;
    advance(source_sessions, &source.session, &source_blob_ids, |_| {
        Change::memories(Vec::new(), removed)
    });
    advance(
        target_sessions,
        &target.session,
        &target_blob_ids,
        |table| {
            table.extend(media);
            Change {
                upserts: projected,
                removed: Vec::new(),
                tags,
            }
        },
    );
    Ok(MoveOutcome { moved })
}

struct Handover<'a> {
    source: &'a OpenWrite,
    target: &'a OpenWrite,
    source_profile: &'a crate::vault::SealedProfile,
    moved_hashes: &'a [String],
    source_heads: &'a Heads,
    private_copies: &'a [crate::aggregate::MemoryAggregateV1],
}

struct Committed {
    tags: Option<Vec<crate::aggregate::TagDescriptorV1>>,
    placements: Vec<Placement>,
    source_blob_ids: Vec<String>,
    target_blob_ids: Vec<String>,
}

async fn commit_both(
    ctx: &WriteContext<'_>,
    handover: Handover<'_>,
    sealed_target: &mut Prepared,
    tombstones: &Prepared,
    descriptors: Vec<crate::aggregate::TagDescriptorV1>,
) -> SessionResult<Committed> {
    let Handover {
        source,
        target,
        source_profile,
        moved_hashes,
        source_heads,
        private_copies,
    } = handover;
    let mut conn = ctx.pool.acquire().await?;
    begin_immediate(&mut conn).await?;
    let outcome = async {
        source.session.ensure_open()?;
        target.session.ensure_open()?;
        require_current_heads(&mut conn, &source.session, Some(source_profile)).await?;
        let mut profile = crate::vault_session::latest_profile(&mut conn, &target.key).await?;
        let original = profile.clone();
        for aggregate in private_copies {
            super::profile::remember_member(&mut profile, aggregate, None);
        }
        super::profile::merge_tags(&mut profile, descriptors);
        let tags = if profile != original {
            prepare_profile(
                &target.key,
                ctx.device,
                &original,
                &mut profile,
                sealed_target,
            )?;
            Some(profile.tags)
        } else {
            None
        };
        let target_blob_ids = sealed_target.blob_ids()?;
        let source_blob_ids = tombstones.blob_ids()?;
        store(&mut conn, sealed_target).await?;
        store(&mut conn, tombstones).await?;
        repoint_holds(
            &mut conn,
            source.session.space_id(),
            target.session.space_id(),
            moved_hashes,
        )
        .await?;
        let placements =
            restore_orphaned_holds(&mut conn, ctx.attachments(), &source.key, source_heads).await?;
        let final_check = source
            .session
            .ensure_open()
            .and_then(|_| target.session.ensure_open());
        if let Err(error) = final_check {
            super::restore::discard_staged_copies(ctx.attachments(), &placements);
            return Err(error);
        }
        Ok(Committed {
            tags,
            placements,
            source_blob_ids,
            target_blob_ids,
        })
    }
    .await;
    settle(&mut conn, outcome).await
}
