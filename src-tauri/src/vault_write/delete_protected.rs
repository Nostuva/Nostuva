use super::commit::{begin_immediate, settle, store};
use super::context::WriteContext;
use super::remove_protection::{
    close_retired, every_memory_id, let_go_of_held_files, refuse_split_memories, retirement,
};
use super::restore_journal::{record_run, require_supported_platform, JournalTarget};
use super::save::{open_write, require_current_heads};
use super::seal::invalid;
use crate::commands::spaces::protect::{Fault, Stage};
use crate::sync::exchange::disk::DiskSpace;
use crate::vault_session::{latest_profile, SessionEpoch, SessionResult, Sessions};

pub async fn delete_protected_space(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    space_id: &str,
    epoch: SessionEpoch,
    confirmation: &str,
    disk: &dyn DiskSpace,
) -> SessionResult<usize> {
    delete_protected_space_observed(ctx, sessions, space_id, epoch, confirmation, disk, &|_| {})
        .await
}

pub async fn delete_protected_space_observed(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    space_id: &str,
    epoch: SessionEpoch,
    confirmation: &str,
    disk: &dyn DiskSpace,
    fault: Fault<'_>,
) -> SessionResult<usize> {
    require_supported_platform(std::env::consts::OS)?;
    let open = open_write(sessions, space_id, Some(epoch)).await?;
    let profile = {
        let mut conn = ctx.pool.acquire().await?;
        latest_profile(&mut conn, &open.key).await?
    };
    let ids = every_memory_id(&open.session.projection);
    if confirmation_of(&open.session.projection) != confirmation {
        return Err(invalid(
            "This space changed since you confirmed. Nothing was deleted. Look again.",
        ));
    }
    let prepared = retirement(ctx, &open, &profile, &ids, None)?;
    let vault_id = open.key.space_id().to_hex();
    let target = JournalTarget {
        vault_space_id: &vault_id,
        plain_space_id: None,
    };
    let mut conn = ctx.pool.acquire().await?;
    begin_immediate(&mut conn).await?;
    let outcome = async {
        open.session.ensure_open()?;
        require_current_heads(&mut conn, &open.session, Some(&profile)).await?;
        refuse_split_memories(&mut conn, &open).await?;
        record_run(&mut conn, target).await?;
        let_go_of_held_files(ctx, &mut conn, &open, target).await?;
        super::restore_journal::require_room_for_run(&mut conn, ctx.attachments(), disk, &vault_id)
            .await?;
        store(&mut conn, &prepared).await?;
        fault(Stage::BeforeCommit);
        open.session.ensure_open()
    }
    .await;
    settle(&mut conn, outcome).await?;
    drop(conn);
    fault(Stage::Committed);
    let key = open.key.clone();
    if let Err(error) = super::salvage::complete_deletion(ctx, &key, disk).await {
        log::warn!("[vault_write] a deleted space finishes with the password: {error}");
    }
    close_retired(ctx, sessions, open, space_id, epoch).await;
    Ok(ids.len())
}

pub fn confirmation_of(projection: &crate::vault_session::Projection) -> String {
    use sha2::{Digest, Sha256};
    let mut lines: Vec<String> = projection
        .list()
        .chain(projection.trashed())
        .map(|memory| {
            let mut versions: Vec<&str> = memory
                .lineage
                .versions
                .iter()
                .map(|(version, _)| version.as_str())
                .collect();
            versions.sort();
            let trashed = memory
                .aggregate
                .memory
                .deleted_at
                .map_or_else(|| "-".to_string(), |at| at.to_string());
            format!(
                "{}\t{}\t{trashed}",
                memory.aggregate.memory.id,
                versions.join(",")
            )
        })
        .collect();
    lines.sort();
    hex::encode(Sha256::digest(lines.join("\n")))
}
