use std::path::Path;

use sqlx::SqlitePool;

use super::heads::{heads, load_versions};
use super::list::open_entry;
use super::record::{open_record, row_by_id};
use crate::sync::resolution::{
    summarize, BranchMeta, BranchPreview, ConflictPreview, ResolutionError, ResolutionResult,
};
use crate::sync::versions::DeviceId;
use crate::vault::SealedMemory;
use crate::vault_files;
use crate::vault_session::{SessionEpoch, Sessions};

pub async fn preview_protected(
    pool: &SqlitePool,
    attachments: &Path,
    sessions: &Sessions,
    local: &DeviceId,
    space_id: &str,
    epoch: Option<SessionEpoch>,
    conflict_id: &str,
) -> ResolutionResult<ConflictPreview> {
    let session = sessions.get(space_id, epoch)?;
    session.ensure_open()?;
    let key = session.key();
    let mut conn = pool.acquire().await?;
    let row = row_by_id(&mut conn, conflict_id)
        .await?
        .filter(|row| row.space_id == space_id)
        .ok_or_else(|| ResolutionError::UnknownConflict(conflict_id.to_string()))?;
    let record = open_record(&key, &row.bytes)?;
    let versions = load_versions(&mut conn, &key).await?;
    let group = versions
        .get(&record.memory_id)
        .ok_or(ResolutionError::ContentUnavailable("local"))?;
    let current = heads(group);
    let find = |id: &str| current.iter().copied().find(|h| h.header.version_id == id);
    let mine =
        find(&record.local_version_id).ok_or(ResolutionError::ContentUnavailable("local"))?;
    let theirs =
        find(&record.remote_version_id).ok_or(ResolutionError::ContentUnavailable("remote"))?;
    let entry = open_entry(&mut conn, local, space_id, &record).await;
    Ok(ConflictPreview {
        mine: branch_preview(attachments, entry.mine.clone(), mine),
        theirs: branch_preview(attachments, entry.theirs.clone(), theirs),
        entry,
    })
}

fn branch_preview(
    attachments: &Path,
    meta: Option<BranchMeta>,
    version: &SealedMemory,
) -> BranchPreview {
    let missing_files = version
        .header
        .object_refs
        .iter()
        .filter(|reference| {
            vault_files::object_path(attachments, &reference.object_id.to_hex())
                .map_or(true, |path| !path.is_file())
        })
        .count();
    BranchPreview {
        meta: meta.expect("an open entry carries both branches"),
        summary: version.aggregate.as_ref().map(summarize),
        missing_files,
    }
}
