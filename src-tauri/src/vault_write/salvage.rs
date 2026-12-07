use std::collections::BTreeMap;

use super::commit::{begin_immediate, settle, store, Prepared};
use super::context::WriteContext;
use super::move_out::{apply_copy, extract_version, Extracted, Sink};
use super::restore_journal::{drain_in_turn, restore_turn, Drained, Turn};
use super::seal::seal_tombstone;
use crate::aggregate::{MemoryAggregateV1, SpaceMembershipRecord};
use crate::commands::spaces::protect::{Fault, Stage};
use crate::sync::exchange::disk::{DiskSpace, HostDisk};
use crate::vault::{SealedMemory, SealedProfile, UnlockedSpace};
use crate::vault_conflicts::{heads, load_versions};
use crate::vault_session::{latest_profile, Lineage, SessionError, SessionResult};

pub struct Salvaged {
    pub moved: usize,
    pub space_id: Option<String>,
    pub waiting: usize,
}

const FENCE_ATTEMPTS: usize = 3;

pub async fn salvage_retired(
    ctx: &WriteContext<'_>,
    key: &std::sync::Arc<UnlockedSpace>,
) -> SessionResult<Salvaged> {
    let turn = restore_turn().await;
    let (salvaged, drained) = salvage_in_turn(&turn, ctx, key, &HostDisk, &|_| {}).await?;
    match drained {
        Ok(drained) => Ok(Salvaged {
            waiting: drained.survivors,
            ..salvaged
        }),
        Err(error) => {
            log::warn!("[vault_write] moved files resume with the password: {error}");
            Ok(salvaged)
        }
    }
}

pub(super) async fn salvage_retired_on(
    ctx: &WriteContext<'_>,
    key: &std::sync::Arc<UnlockedSpace>,
    disk: &dyn DiskSpace,
    fault: Fault<'_>,
) -> SessionResult<Drained> {
    let turn = restore_turn().await;
    let (_, drained) = salvage_in_turn(&turn, ctx, key, disk, fault).await?;
    drained
}

pub(super) async fn complete_deletion(
    ctx: &WriteContext<'_>,
    key: &std::sync::Arc<UnlockedSpace>,
    disk: &dyn DiskSpace,
) -> SessionResult<Drained> {
    super::restore_journal::require_supported_platform(std::env::consts::OS)?;
    let turn = restore_turn().await;
    deletion_in_turn(&turn, ctx, key, disk, &|_| {}).await
}

async fn deletion_in_turn(
    turn: &Turn,
    ctx: &WriteContext<'_>,
    key: &std::sync::Arc<UnlockedSpace>,
    disk: &dyn DiskSpace,
    fault: Fault<'_>,
) -> SessionResult<Drained> {
    let drained = drain_in_turn(turn, ctx, key, disk, fault).await?;
    fault(Stage::FilesPlaced);
    if drained.remaining > 0 {
        return Ok(drained);
    }
    let mut conn = ctx.pool.acquire().await?;
    let versions = load_versions(&mut conn, key)
        .await
        .map_err(|error| SessionError::Database(error.to_string()))?;
    drop(conn);
    let heads = live_heads(&versions);
    // Versions a device wrote after the delete wait for the recovery view, so nothing is fenced or collected while any is live.
    if !heads.is_empty() {
        return Ok(Drained {
            survivors: heads.len(),
            ..drained
        });
    }
    let vault_id = key.space_id().to_hex();
    if !fence_if_unchanged(ctx, key, &vault_id, &heads).await? {
        return Ok(drained);
    }
    let finished = super::restore_journal::finalize(ctx, key).await?;
    Ok(Drained {
        finished,
        ..drained
    })
}

pub struct SurvivorView {
    pub version_id: String,
    pub title: Option<String>,
    pub kind: String,
}

async fn deleted_profile(
    ctx: &WriteContext<'_>,
    key: &std::sync::Arc<UnlockedSpace>,
) -> SessionResult<SealedProfile> {
    let mut conn = ctx.pool.acquire().await?;
    let profile = latest_profile(&mut conn, key).await?;
    if !profile.retired || profile.retired_into.is_some() {
        return Err(SessionError::Invalid(
            "This space was not deleted on another device".into(),
        ));
    }
    Ok(profile)
}

pub async fn deleted_survivors(
    ctx: &WriteContext<'_>,
    key: &std::sync::Arc<UnlockedSpace>,
) -> SessionResult<Vec<SurvivorView>> {
    deleted_profile(ctx, key).await?;
    let mut conn = ctx.pool.acquire().await?;
    let versions = load_versions(&mut conn, key)
        .await
        .map_err(|error| SessionError::Database(error.to_string()))?;
    Ok(surviving_heads(&versions)
        .iter()
        .flat_map(|memory| memory.live.iter())
        .map(|head| {
            let memory = &head.aggregate.as_ref().expect("a survivor is live").memory;
            SurvivorView {
                version_id: head.header.version_id.clone(),
                title: memory.title.clone(),
                kind: memory.kind.clone(),
            }
        })
        .collect())
}

pub async fn recover_deleted(
    ctx: &WriteContext<'_>,
    key: &std::sync::Arc<UnlockedSpace>,
    keep: bool,
    confirmed: &[String],
    disk: &dyn DiskSpace,
) -> SessionResult<Drained> {
    recover_deleted_observed(ctx, key, keep, confirmed, disk, &|_| {}).await
}

pub async fn recover_deleted_observed(
    ctx: &WriteContext<'_>,
    key: &std::sync::Arc<UnlockedSpace>,
    keep: bool,
    confirmed: &[String],
    disk: &dyn DiskSpace,
    fault: Fault<'_>,
) -> SessionResult<Drained> {
    super::restore_journal::require_supported_platform(std::env::consts::OS)?;
    let turn = restore_turn().await;
    let profile = deleted_profile(ctx, key).await?;
    let confirmed: std::collections::BTreeSet<String> = confirmed.iter().cloned().collect();
    if heads_now(ctx, key).await? != confirmed {
        return Err(changed_since_shown());
    }
    let vault_id = key.space_id().to_hex();
    if keep {
        let (_, fenced) = survivors(ctx, key, &profile, &vault_id, None).await?;
        fault(Stage::BeforeFence);
        commit_choice(ctx, key, &confirmed, Some(&fenced)).await?;
        fault(Stage::Committed);
        let after = drain_in_turn(&turn, ctx, key, disk, &|_| {}).await?;
        let finished = after.remaining == 0 && super::restore_journal::finalize(ctx, key).await?;
        return Ok(Drained { finished, ..after });
    }
    fault(Stage::BeforeFence);
    commit_choice(ctx, key, &confirmed, None).await?;
    fault(Stage::Committed);
    deletion_in_turn(&turn, ctx, key, disk, &|_| {}).await
}

fn changed_since_shown() -> SessionError {
    SessionError::Invalid(
        "These memories changed since you looked. Nothing was changed. Look again.".into(),
    )
}

async fn heads_now(
    ctx: &WriteContext<'_>,
    key: &std::sync::Arc<UnlockedSpace>,
) -> SessionResult<std::collections::BTreeSet<String>> {
    let mut conn = ctx.pool.acquire().await?;
    let versions = load_versions(&mut conn, key)
        .await
        .map_err(|error| SessionError::Database(error.to_string()))?;
    Ok(live_heads(&versions))
}

// The exact confirmed heads, the run, any plain copies with their journal, the tombstones and the fence commit together or not at all.
async fn commit_choice(
    ctx: &WriteContext<'_>,
    key: &std::sync::Arc<UnlockedSpace>,
    confirmed: &std::collections::BTreeSet<String>,
    kept: Option<&Fenced>,
) -> SessionResult<()> {
    let vault_id = key.space_id().to_hex();
    let target = super::restore_journal::JournalTarget {
        vault_space_id: &vault_id,
        plain_space_id: None,
    };
    let mut conn = ctx.pool.acquire().await?;
    begin_immediate(&mut conn).await?;
    let outcome = async {
        let versions = load_versions(&mut conn, key)
            .await
            .map_err(|error| SessionError::Database(error.to_string()))?;
        if &live_heads(&versions) != confirmed {
            return Err(changed_since_shown());
        }
        super::restore_journal::record_run(&mut conn, target).await?;
        let mut tombstones = Prepared::empty();
        let prepared = match kept {
            Some(fenced) => {
                for item in &fenced.extracted {
                    apply_copy(ctx, &mut conn, item, &mut Sink::Journal(target)).await?;
                }
                link_what_exists(&mut conn, &fenced.extracted).await?;
                &fenced.prepared
            }
            None => {
                for memory in surviving_heads(&versions) {
                    tombstones.blobs.push(seal_tombstone(
                        ctx,
                        key,
                        memory.memory_id,
                        &memory.lineage,
                    )?);
                }
                &tombstones
            }
        };
        store(&mut conn, prepared).await?;
        super::remove_protection::mark_retired(&mut conn, &vault_id).await
    }
    .await;
    settle(&mut conn, outcome).await
}

struct Fenced {
    extracted: Vec<Extracted>,
    prepared: Prepared,
}

async fn salvage_in_turn(
    turn: &Turn,
    ctx: &WriteContext<'_>,
    key: &std::sync::Arc<UnlockedSpace>,
    disk: &dyn DiskSpace,
    fault: Fault<'_>,
) -> SessionResult<(Salvaged, SessionResult<Drained>)> {
    super::restore_journal::require_supported_platform(std::env::consts::OS)?;
    let vault_id = key.space_id().to_hex();
    let mut conn = ctx.pool.acquire().await?;
    let profile = latest_profile(&mut conn, key).await?;
    drop(conn);
    let Some(destination) = profile.retired_into.clone().filter(|_| profile.retired) else {
        if profile.retired {
            let none = Salvaged {
                moved: 0,
                space_id: None,
                waiting: 0,
            };
            return Ok((none, deletion_in_turn(turn, ctx, key, disk, fault).await));
        }
        let remaining = super::restore_journal::remaining(ctx, &vault_id).await?;
        return Ok((
            Salvaged {
                moved: 0,
                space_id: None,
                waiting: 0,
            },
            Ok(Drained {
                placed: 0,
                remaining,
                finished: false,
                survivors: 0,
            }),
        ));
    };
    let earlier = drain_in_turn(turn, ctx, key, disk, fault).await?;
    fault(Stage::FilesPlaced);
    let destination: Option<String> = sqlx::query_scalar("SELECT id FROM spaces WHERE id = $1")
        .bind(&destination)
        .fetch_optional(ctx.pool)
        .await?;
    salvage_into(turn, ctx, key, &profile, destination, earlier, disk, fault).await
}

#[allow(clippy::too_many_arguments)]
async fn salvage_into(
    turn: &Turn,
    ctx: &WriteContext<'_>,
    key: &std::sync::Arc<UnlockedSpace>,
    profile: &SealedProfile,
    destination: Option<String>,
    earlier: Drained,
    disk: &dyn DiskSpace,
    fault: Fault<'_>,
) -> SessionResult<(Salvaged, SessionResult<Drained>)> {
    let vault_id = key.space_id().to_hex();
    let fenced =
        behind_the_fence(ctx, key, profile, &vault_id, destination.as_deref(), fault).await?;
    let salvaged = Salvaged {
        moved: fenced.extracted.len(),
        space_id: destination.clone(),
        waiting: 0,
    };
    let drained = if fenced.extracted.is_empty() {
        Ok(earlier)
    } else {
        write_salvage(
            ctx,
            &fenced.extracted,
            &fenced.prepared,
            &vault_id,
            destination.as_deref(),
        )
        .await?;
        log::info!(
            "Moved {} memories written here before protection was removed elsewhere",
            fenced.extracted.len()
        );
        drain_in_turn(turn, ctx, key, disk, fault)
            .await
            .map(|after| Drained {
                placed: earlier.placed + after.placed,
                ..after
            })
    };
    let drained = match drained {
        Ok(after) if after.remaining == 0 => {
            let finished = super::restore_journal::finalize(ctx, key).await?;
            if !finished {
                log::warn!(
                    "[vault_write] a restored space finishes its clean-up with the password"
                );
            }
            Ok(Drained { finished, ..after })
        }
        other => other,
    };
    Ok((salvaged, drained))
}

async fn behind_the_fence(
    ctx: &WriteContext<'_>,
    key: &std::sync::Arc<UnlockedSpace>,
    profile: &SealedProfile,
    vault_id: &str,
    destination: Option<&str>,
    fault: Fault<'_>,
) -> SessionResult<Fenced> {
    for _ in 0..FENCE_ATTEMPTS {
        let (heads_before, fenced) = survivors(ctx, key, profile, vault_id, destination).await?;
        fault(Stage::BeforeFence);
        if fence_if_unchanged(ctx, key, vault_id, &heads_before).await? {
            return Ok(fenced);
        }
    }
    Err(SessionError::Invalid(
        "New versions of this space keep arriving. Try again in a moment. Nothing was lost.".into(),
    ))
}

async fn fence_if_unchanged(
    ctx: &WriteContext<'_>,
    key: &std::sync::Arc<UnlockedSpace>,
    vault_id: &str,
    heads_before: &std::collections::BTreeSet<String>,
) -> SessionResult<bool> {
    let mut conn = ctx.pool.acquire().await?;
    begin_immediate(&mut conn).await?;
    let outcome = async {
        let versions = load_versions(&mut conn, key)
            .await
            .map_err(|error| SessionError::Database(error.to_string()))?;
        if &live_heads(&versions) != heads_before {
            return Ok(false);
        }
        super::remove_protection::mark_retired(&mut conn, vault_id).await?;
        Ok::<bool, SessionError>(true)
    }
    .await;
    settle(&mut conn, outcome).await
}

fn live_heads(
    versions: &BTreeMap<String, Vec<SealedMemory>>,
) -> std::collections::BTreeSet<String> {
    surviving_heads(versions)
        .iter()
        .flat_map(|memory| memory.live.iter())
        .map(|head| head.header.version_id.clone())
        .collect()
}

async fn survivors(
    ctx: &WriteContext<'_>,
    key: &std::sync::Arc<UnlockedSpace>,
    profile: &SealedProfile,
    vault_id: &str,
    destination: Option<&str>,
) -> SessionResult<(std::collections::BTreeSet<String>, Fenced)> {
    let mut conn = ctx.pool.acquire().await?;
    let versions = load_versions(&mut conn, key)
        .await
        .map_err(|error| SessionError::Database(error.to_string()))?;
    drop(conn);
    let survivors = surviving_heads(&versions);
    let heads = live_heads(&versions);
    let mut renamed: BTreeMap<String, String> = profile.retired_renamed.clone();
    renamed.extend(survivors.iter().map(|memory| {
        (
            memory.memory_id.to_string(),
            salvage_id(vault_id, &memory.live[0].header.version_id, 0),
        )
    }));
    let mut prepared = Prepared::empty();
    let mut extracted = Vec::new();
    for memory in &survivors {
        for head in &memory.live {
            let aggregate = head.aggregate.as_ref().expect("a survivor is live");
            let version_id = &head.header.version_id;
            let new_id = salvage_id(vault_id, version_id, 0);
            let mut counter = 0u32;
            let mut child_ids = || {
                counter += 1;
                salvage_id(vault_id, version_id, counter)
            };
            let mut item = extract_version(
                ctx,
                key,
                aggregate,
                &head.header.object_refs,
                &profile.tags,
                &new_id,
                &mut child_ids,
                profile,
            )
            .await?;
            place_in(&mut item.aggregate, vault_id, destination, &renamed);
            extracted.push(item);
        }
        prepared
            .blobs
            .push(seal_tombstone(ctx, key, memory.memory_id, &memory.lineage)?);
    }
    Ok((
        heads,
        Fenced {
            extracted,
            prepared,
        },
    ))
}

struct Survivor<'a> {
    memory_id: &'a str,
    live: Vec<&'a SealedMemory>,
    lineage: Lineage,
}

fn salvage_id(vault_id: &str, version_id: &str, counter: u32) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(format!(
        "nostuva-salvage\0{vault_id}\0{version_id}\0{counter}"
    ));
    hex::encode(&digest[..16])
}

fn surviving_heads(versions: &BTreeMap<String, Vec<SealedMemory>>) -> Vec<Survivor<'_>> {
    versions
        .iter()
        .filter_map(|(memory_id, group)| {
            let heads = heads(group);
            let mut live: Vec<&SealedMemory> = heads
                .iter()
                .copied()
                .filter(|head| !head.header.tombstone && head.aggregate.is_some())
                .collect();
            if live.is_empty() {
                return None;
            }
            live.sort_by(|a, b| {
                (b.header.memory_updated_at, &b.header.version_id)
                    .cmp(&(a.header.memory_updated_at, &a.header.version_id))
            });
            let lineage = Lineage {
                versions: heads
                    .iter()
                    .map(|head| (head.header.version_id.clone(), head.header.vector.clone()))
                    .collect(),
                object_refs: Vec::new(),
            };
            Some(Survivor {
                memory_id: memory_id.as_str(),
                live,
                lineage,
            })
        })
        .collect()
}

fn place_in(
    aggregate: &mut MemoryAggregateV1,
    vault_id: &str,
    destination: Option<&str>,
    renamed: &BTreeMap<String, String>,
) {
    aggregate
        .space_memberships
        .retain(|row| row.space_id != vault_id);
    match destination {
        Some(space_id) => {
            for row in &mut aggregate.space_layouts {
                if row.space_id == vault_id {
                    row.space_id = space_id.to_string();
                }
            }
            aggregate.space_memberships.push(SpaceMembershipRecord {
                space_id: space_id.to_string(),
                position: None,
                added_at: aggregate.memory.created_at,
            });
        }
        None => aggregate
            .space_layouts
            .retain(|row| row.space_id != vault_id),
    }
    aggregate
        .outgoing_links
        .retain(|link| renamed.contains_key(&link.target_memory_id));
    for link in &mut aggregate.outgoing_links {
        link.target_memory_id = renamed[&link.target_memory_id].clone();
    }
}

async fn link_what_exists(
    conn: &mut sqlx::SqliteConnection,
    extracted: &[Extracted],
) -> SessionResult<()> {
    for item in extracted {
        let source = &item.aggregate.memory.id;
        let mut present = Vec::new();
        for link in &item.aggregate.outgoing_links {
            let arrived: bool =
                sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM memories WHERE id = $1)")
                    .bind(&link.target_memory_id)
                    .fetch_one(&mut *conn)
                    .await?;
            if arrived {
                present.push(link.clone());
                continue;
            }
            sqlx::query(
                "INSERT OR REPLACE INTO vault_pending_links
                   (id, source_memory_id, target_memory_id, link_type, label, created_at, updated_at, deleted_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
            )
            .bind(&link.id)
            .bind(source)
            .bind(&link.target_memory_id)
            .bind(&link.link_type)
            .bind(&link.label)
            .bind(link.created_at)
            .bind(link.updated_at)
            .bind(link.deleted_at)
            .execute(&mut *conn)
            .await?;
        }
        crate::aggregate::apply_outgoing_links(conn, source, &present).await?;
    }
    Ok(())
}

pub async fn settle_pending_links(conn: &mut sqlx::SqliteConnection) -> Result<u64, sqlx::Error> {
    let placed = sqlx::query(
        "INSERT OR IGNORE INTO memory_links
           (id, source_memory_id, target_memory_id, link_type, label, created_at, updated_at, deleted_at)
         SELECT p.id, p.source_memory_id, p.target_memory_id, p.link_type, p.label, p.created_at, p.updated_at, p.deleted_at
         FROM vault_pending_links p
         WHERE EXISTS (SELECT 1 FROM memories m WHERE m.id = p.source_memory_id)
           AND EXISTS (SELECT 1 FROM memories m WHERE m.id = p.target_memory_id)",
    )
    .execute(&mut *conn)
    .await?
    .rows_affected();
    sqlx::query(
        "DELETE FROM vault_pending_links WHERE
           NOT EXISTS (SELECT 1 FROM memories m WHERE m.id = vault_pending_links.source_memory_id)
           OR EXISTS (SELECT 1 FROM memories m WHERE m.id = vault_pending_links.target_memory_id)",
    )
    .execute(&mut *conn)
    .await?;
    Ok(placed)
}

async fn write_salvage(
    ctx: &WriteContext<'_>,
    extracted: &[Extracted],
    prepared: &Prepared,
    vault_id: &str,
    destination: Option<&str>,
) -> SessionResult<()> {
    let target = super::restore_journal::JournalTarget {
        vault_space_id: vault_id,
        plain_space_id: destination,
    };
    let mut conn = ctx.pool.acquire().await?;
    begin_immediate(&mut conn).await?;
    let outcome = async {
        for item in extracted {
            apply_copy(ctx, &mut conn, item, &mut Sink::Journal(target)).await?;
        }
        link_what_exists(&mut conn, extracted).await?;
        store(&mut conn, prepared).await
    }
    .await;
    settle(&mut conn, outcome).await
}
