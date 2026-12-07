use std::collections::BTreeSet;
use std::sync::Arc;

use sqlx::SqliteConnection;

use super::borrow::{find_held_original, HeldLookup, HELD_FILE_LOCKED_MESSAGE};
use super::commit::{begin_immediate, discard_staged, settle, store, Prepared};
use super::context::WriteContext;
use super::files::{Original, PortableFile};
use super::library::{read_library_memory, LibraryMemory};
use super::private_membership::prepare_profile;
use super::save::{advance, open_write, Change, WriteOutcome};
use super::seal::{seal_version, Draft};
use crate::aggregate::{SpaceMembershipRecord, TagDescriptorV1};
use crate::commands::spaces::protect::commit::remove_loose_memories;
use crate::commands::spaces::protect::sealing::read_revisions;
use crate::commands::spaces::protect::{Fault, Stage};
use crate::vault::UnlockedSpace;
use crate::vault_session::{
    MediaTable, ProjectedMemory, SessionEpoch, SessionError, SessionResult, Sessions,
};

pub struct MovedIn {
    pub(crate) blob_ids: Vec<String>,
    pub projected: Vec<ProjectedMemory>,
    pub media: MediaTable,
    pub tags: Option<Vec<TagDescriptorV1>>,
    pub library_revisions: (i64, i64),
}

pub async fn move_in_with_key(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    key: &Arc<UnlockedSpace>,
    memory_ids: &[String],
) -> SessionResult<MovedIn> {
    move_in_checked(ctx, sessions, key, memory_ids, &|| true, &|_| {}).await
}

pub async fn move_in_with_session(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    space_id: &str,
    epoch: Option<SessionEpoch>,
    memory_ids: &[String],
) -> SessionResult<WriteOutcome> {
    let open = open_write(sessions, space_id, epoch).await?;
    let still_open = || open.session.is_open();
    let moved = move_in_checked(ctx, sessions, &open.key, memory_ids, &still_open, &|_| {}).await?;
    let ids = memory_ids.to_vec();
    let session = advance(sessions, &open.session, &moved.blob_ids, |media| {
        media.extend(moved.media);
        Change {
            upserts: moved.projected,
            removed: Vec::new(),
            tags: moved.tags,
        }
    });
    Ok(WriteOutcome {
        memory_ids: ids,
        session,
    })
}

pub async fn move_in_checked(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    key: &Arc<UnlockedSpace>,
    memory_ids: &[String],
    still_open: &(dyn Fn() -> bool + Sync),
    fault: Fault<'_>,
) -> SessionResult<MovedIn> {
    move_in_checked_mode(ctx, sessions, key, memory_ids, still_open, fault, None).await
}

async fn move_in_checked_mode(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    key: &Arc<UnlockedSpace>,
    memory_ids: &[String],
    still_open: &(dyn Fn() -> bool + Sync),
    fault: Fault<'_>,
    meaning: Option<&BTreeSet<String>>,
) -> SessionResult<MovedIn> {
    let unique: Vec<String> = memory_ids
        .iter()
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let mut prepared = Prepared::empty();
    let mut projected = Vec::new();
    let mut media = MediaTable::new();
    let mut attachment_ids = BTreeSet::new();
    let mut tag_keys = BTreeSet::new();
    let (revisions, tags) = {
        let mut conn = ctx.pool.acquire().await?;
        require_vault(&mut conn, key).await?;
        let revisions = read_revisions(&mut conn, "", &unique)
            .await
            .map_err(protect_failed)?;
        let mut profile = crate::vault_session::latest_profile(&mut conn, key).await?;
        let original_profile = profile.clone();
        let mut drafts = Vec::new();
        for memory_id in &unique {
            let library = read_library_memory(&mut conn, ctx.attachments(), memory_id).await?;
            attachment_ids.extend(library.attachment_ids.iter().cloned());
            tag_keys.extend(library.aggregate.tags.iter().map(|tag| tag.tag_key.clone()));
            super::profile::remember_member(
                &mut profile,
                &library.aggregate,
                meaning.map(|set| set.contains(memory_id)),
            );
            drafts.push(draft_of(&mut conn, ctx, sessions, key, library, meaning.is_some()).await?);
        }
        for draft in drafts {
            let sealed = seal_version(ctx, key, draft, None).await;
            let sealed = match sealed {
                Ok(sealed) => sealed,
                Err(error) => {
                    discard_staged(ctx.attachments(), &prepared.objects);
                    return Err(error);
                }
            };
            prepared.absorb(sealed.prepared);
            projected.push(sealed.projected);
            media.extend(sealed.media);
        }
        let mut descriptors = Vec::new();
        for tag_key in &tag_keys {
            if let Some(tag) = crate::aggregate::read_tag_descriptor(&mut conn, tag_key).await? {
                descriptors.push(tag);
            }
        }
        super::profile::merge_tags(&mut profile, descriptors);
        let tags = if profile != original_profile {
            prepare_profile(
                key,
                ctx.device,
                &original_profile,
                &mut profile,
                &mut prepared,
            )?;
            Some(profile.tags)
        } else {
            None
        };
        (revisions, tags)
    };
    let blob_ids = prepared
        .blob_ids()
        .inspect_err(|_| discard_staged(ctx.attachments(), &prepared.objects))?;
    fault(Stage::ObjectsStaged);
    let committed = commit_move_in(
        ctx,
        &prepared,
        &unique,
        &revisions,
        &attachment_ids,
        &tag_keys,
        meaning.map(|_| key.as_ref()),
        still_open,
        fault,
    )
    .await;
    let library_revisions = match committed {
        Ok(revisions) => revisions,
        Err(error) => {
            discard_staged(ctx.attachments(), &prepared.objects);
            return Err(error);
        }
    };
    fault(Stage::Committed);
    crate::commands::spaces::protect::finish_after_commit(ctx.pool, ctx.dirs, fault)
        .await
        .map_err(protect_failed)?;
    Ok(MovedIn {
        blob_ids,
        projected,
        media,
        tags,
        library_revisions,
    })
}

async fn draft_of(
    conn: &mut SqliteConnection,
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    key: &Arc<UnlockedSpace>,
    library: LibraryMemory,
    automatic: bool,
) -> SessionResult<Draft> {
    let LibraryMemory {
        mut aggregate,
        mut files,
        unsourced_hashes,
        ..
    } = library;
    let target = key.space_id().to_hex();
    aggregate.space_memberships = vec![SpaceMembershipRecord {
        space_id: target.clone(),
        position: None,
        added_at: if automatic {
            aggregate.memory.created_at
        } else {
            super::now_ms()
        },
    }];
    aggregate.space_layouts.clear();
    aggregate.space_removals.clear();
    let mut kept_refs = Vec::new();
    for hash in unsourced_hashes {
        let borrowed = match find_held_original(conn, sessions, &hash, Some(&target)).await? {
            HeldLookup::NotHeld => continue,
            HeldLookup::Locked => {
                return Err(SessionError::Invalid(HELD_FILE_LOCKED_MESSAGE.to_string()))
            }
            HeldLookup::Held(borrowed) => borrowed,
        };
        let Some(slot) = aggregate
            .files
            .iter_mut()
            .find(|file| file.content_hash == hash)
        else {
            continue;
        };
        slot.thumbnail = borrowed
            .has_thumbnail()
            .then(|| borrowed.record.thumbnail.clone())
            .flatten();
        if borrowed.vault_space_id == target {
            kept_refs.extend(borrowed.references());
            continue;
        }
        files.push(PortableFile {
            record: slot.clone(),
            original: Original::Source(borrowed.original_source(ctx.attachments())?),
            thumbnail: borrowed.thumbnail_bytes(ctx.attachments()).await?,
        });
    }
    Ok(Draft {
        aggregate,
        new_files: files,
        kept_refs,
    })
}

#[allow(clippy::too_many_arguments)]
async fn commit_move_in(
    ctx: &WriteContext<'_>,
    prepared: &Prepared,
    memory_ids: &[String],
    revisions: &[crate::commands::spaces::protect::sealing::Revision],
    attachment_ids: &BTreeSet<String>,
    tag_keys: &BTreeSet<String>,
    automatic_key: Option<&UnlockedSpace>,
    still_open: &(dyn Fn() -> bool + Sync),
    fault: Fault<'_>,
) -> SessionResult<(i64, i64)> {
    let mut conn = ctx.pool.acquire().await?;
    let secure_delete: i64 = sqlx::query_scalar("PRAGMA secure_delete")
        .fetch_one(&mut *conn)
        .await?;
    sqlx::query("PRAGMA secure_delete = ON")
        .execute(&mut *conn)
        .await?;
    begin_immediate(&mut conn).await?;
    let outcome = async {
        if !still_open() {
            return Err(SessionError::Stale);
        }
        if let Some(key) = automatic_key {
            let profile = crate::vault_session::latest_profile(&mut conn, key).await?;
            let state = profile.private_membership.unwrap_or_default();
            for id in memory_ids {
                let pending: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM automatic_space_pending_receives WHERE memory_id = ?)")
                    .bind(id).fetch_one(&mut *conn).await?;
                if pending || state.blocks(id) {
                    return Err(SessionError::Invalid("Membership changed while collecting; nothing was moved".into()));
                }
            }
        }
        let now = read_revisions(&mut conn, "", memory_ids)
            .await
            .map_err(protect_failed)?;
        if now != revisions {
            return Err(SessionError::Invalid(
                "The memory changed while it was being protected; nothing was moved, try again"
                    .to_string(),
            ));
        }
        let before: i64 = sqlx::query_scalar(
            "SELECT revision FROM automatic_space_library_clock WHERE singleton = 1",
        )
        .fetch_one(&mut *conn)
        .await?;
        store(&mut conn, prepared).await?;
        remove_loose_memories(&mut conn, memory_ids, attachment_ids, tag_keys)
            .await
            .map_err(protect_failed)?;
        fault(Stage::BeforeCommit);
        let after: i64 = sqlx::query_scalar(
            "SELECT revision FROM automatic_space_library_clock WHERE singleton = 1",
        )
        .fetch_one(&mut *conn)
        .await?;
        Ok((before, after))
    }
    .await;
    let settled = settle(&mut conn, outcome).await;
    sqlx::query(&format!("PRAGMA secure_delete = {secure_delete}"))
        .execute(&mut *conn)
        .await?;
    settled
}

async fn require_vault(conn: &mut SqliteConnection, key: &UnlockedSpace) -> SessionResult<()> {
    let known: Option<i64> = sqlx::query_scalar("SELECT 1 FROM vault_spaces WHERE space_id = $1")
        .bind(key.space_id().to_hex())
        .fetch_optional(&mut *conn)
        .await?;
    known.map(|_| ()).ok_or(SessionError::UnknownSpace)
}

fn protect_failed(error: impl std::fmt::Display) -> SessionError {
    SessionError::Protect(error.to_string())
}

pub struct AutomaticMoved {
    pub memory_ids: Vec<String>,
    pub library_revision: i64,
}

pub(crate) async fn move_in_automatic_at(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    space_id: &str,
    epoch: Option<SessionEpoch>,
    memory_ids: &[String],
    meaning: &BTreeSet<String>,
    revision: i64,
) -> SessionResult<AutomaticMoved> {
    collect_automatic(
        ctx,
        sessions,
        space_id,
        epoch,
        memory_ids,
        meaning,
        revision,
        &|_| {},
    )
    .await
}

#[cfg(test)]
pub(crate) async fn move_in_automatic_observed(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    space_id: &str,
    epoch: Option<SessionEpoch>,
    memory_ids: &[String],
    meaning: &BTreeSet<String>,
    fault: Fault<'_>,
) -> SessionResult<AutomaticMoved> {
    let revision = crate::automatic_spaces::protected::library_revision(ctx.pool).await?;
    collect_automatic(
        ctx, sessions, space_id, epoch, memory_ids, meaning, revision, fault,
    )
    .await
}

async fn collect_automatic(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    space_id: &str,
    epoch: Option<SessionEpoch>,
    memory_ids: &[String],
    meaning: &BTreeSet<String>,
    revision: i64,
    fault: Fault<'_>,
) -> SessionResult<AutomaticMoved> {
    let open = open_write(sessions, space_id, epoch).await?;
    let ids = {
        let mut conn = ctx.pool.acquire().await?;
        let profile = crate::vault_session::latest_profile(&mut conn, &open.key).await?;
        let state = profile.private_membership.unwrap_or_default();
        let pending: BTreeSet<String> =
            sqlx::query_scalar("SELECT DISTINCT memory_id FROM automatic_space_pending_receives")
                .fetch_all(&mut *conn)
                .await?
                .into_iter()
                .collect();
        memory_ids
            .iter()
            .filter(|id| !state.blocks(id) && !pending.contains(*id))
            .cloned()
            .collect::<Vec<_>>()
    };
    let still_open = || open.session.is_open();
    let mut joined = Vec::new();
    let mut seen = revision;
    let mut changed_during_check = false;
    let mut batches: Vec<Vec<String>> = ids.chunks(32).map(|chunk| chunk.to_vec()).rev().collect();
    while let Some(batch) = batches.pop() {
        match move_in_checked_mode(
            ctx,
            sessions,
            &open.key,
            &batch,
            &still_open,
            fault,
            Some(meaning),
        )
        .await
        {
            Ok(moved) => {
                changed_during_check |= seen != moved.library_revisions.0;
                seen = moved.library_revisions.1;
                let current = sessions.get(space_id, epoch)?;
                advance(sessions, &current, &moved.blob_ids, |media| {
                    media.extend(moved.media);
                    Change {
                        upserts: moved.projected,
                        removed: Vec::new(),
                        tags: moved.tags,
                    }
                });
                joined.extend(batch);
            }
            Err(error @ (SessionError::Stale | SessionError::Locked)) => return Err(error),
            Err(_) if batch.len() > 1 => {
                batches.extend(batch.into_iter().rev().map(|id| vec![id]));
            }
            Err(error) => log::warn!(
                "[protected automatic space] stage=move-in candidate_skipped error={error}"
            ),
        }
    }
    Ok(AutomaticMoved {
        memory_ids: joined,
        library_revision: if changed_during_check { revision } else { seen },
    })
}
