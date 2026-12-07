pub mod command;
pub(crate) mod commit;
mod error;
mod finish;
mod privacy;
pub(crate) mod sealing;
pub(crate) mod source;
#[cfg(test)]
pub(crate) mod tests;

use std::path::PathBuf;

use sqlx::SqlitePool;

pub use error::{ProtectError, ProtectFailure, ProtectResult};
pub use finish::recover;
pub use privacy::ProtectionConflict;

pub async fn finish_after_commit(
    pool: &SqlitePool,
    dirs: &Dirs,
    fault: Fault<'_>,
) -> ProtectResult<()> {
    finish::finish_pending(pool, dirs, fault).await
}

pub use sealing::StagedObject;

use crate::sync::versions::DeviceId;
use crate::vault::KdfParams;
use crate::vault_session::Sessions;
use sealing::{seal_space, SealSettings, SealedSpace};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    ObjectsStaged,
    BeforeCommit,
    Committed,
    FilesScrubbed,
    SearchIndexRebuilt,
    Vacuumed,
    FileWritten,
    FileRenamed,
    FilesPlaced,
    BeforeFence,
    RestoredFile,
}

pub type Fault<'a> = &'a (dyn Fn(Stage) + Send + Sync);

#[derive(Debug, Clone)]
pub struct Dirs {
    pub attachments: PathBuf,
    pub opened_copies: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct SpaceReport {
    pub vault_space_id: String,
    pub memories: usize,
    pub sealed_objects: usize,
    pub missing_files: usize,
    pub memory_ids: Vec<String>,
}

pub struct ProtectRequest {
    pub space_id: String,
    pub password: String,
    pub device: DeviceId,
    pub kdf: KdfParams,
}

pub async fn protect_space(
    pool: &SqlitePool,
    dirs: &Dirs,
    request: ProtectRequest,
) -> ProtectResult<SpaceReport> {
    protect_space_observed(pool, dirs, request, &|_| {}).await
}

pub async fn protect_space_observed(
    pool: &SqlitePool,
    dirs: &Dirs,
    request: ProtectRequest,
    fault: Fault<'_>,
) -> ProtectResult<SpaceReport> {
    run_protection(pool, dirs, request, &Sessions::default(), fault).await
}

pub async fn protect_space_borrowing(
    pool: &SqlitePool,
    dirs: &Dirs,
    request: ProtectRequest,
    sessions: &Sessions,
) -> ProtectResult<SpaceReport> {
    run_protection(pool, dirs, request, sessions, &|_| {}).await
}

async fn run_protection(
    pool: &SqlitePool,
    dirs: &Dirs,
    request: ProtectRequest,
    sessions: &Sessions,
    fault: Fault<'_>,
) -> ProtectResult<SpaceReport> {
    finish::recover_observed(pool, dirs, &|_| {}).await?;
    require_existing_space(pool, &request.space_id).await?;
    let text: String = sqlx::query_scalar("SELECT query_string FROM spaces WHERE id = ?")
        .bind(&request.space_id)
        .fetch_one(pool)
        .await?;
    let exact_matches = match crate::automatic_spaces::query::SavedQuery::read(&text) {
        Ok(saved) => crate::automatic_spaces::engine::matches(pool, &saved.query, None, None)
            .await
            .map_err(ProtectError::Database)?,
        Err(_) => Default::default(),
    };
    let settings = SealSettings {
        attachments_dir: &dirs.attachments,
        sessions,
        device: &request.device,
        kdf: request.kdf,
        now_ms: now_ms(),
        exact_matches,
    };
    let sealed = {
        let mut conn = pool.acquire().await?;
        seal_space(&mut conn, &request.space_id, &request.password, &settings).await
    };
    let sealed = match sealed {
        Ok(sealed) => sealed,
        Err(error) => {
            discard_staged_objects(pool, dirs).await;
            return Err(error);
        }
    };
    fault(Stage::ObjectsStaged);
    if let Err(error) = commit::commit_protection(pool, &sealed, fault).await {
        discard_staged_objects(pool, dirs).await;
        return Err(error);
    }
    fault(Stage::Committed);
    finish::finish_pending(pool, dirs, fault).await?;
    Ok(report_of(&sealed))
}

pub(crate) async fn require_existing_space(pool: &SqlitePool, space_id: &str) -> ProtectResult<()> {
    let exists: Option<i64> = sqlx::query_scalar("SELECT is_automatic FROM spaces WHERE id = $1")
        .bind(space_id)
        .fetch_optional(pool)
        .await?;
    match exists {
        Some(_) => Ok(()),
        None => Err(ProtectError::UnknownSpace(space_id.to_string())),
    }
}

async fn discard_staged_objects(pool: &SqlitePool, dirs: &Dirs) {
    let _ = finish::recover(pool, dirs).await;
}

fn report_of(space: &SealedSpace) -> SpaceReport {
    SpaceReport {
        vault_space_id: space.vault_space_id.to_hex(),
        memories: space.owned_memory_ids.len(),
        sealed_objects: space.objects.len(),
        missing_files: space.missing_files,
        memory_ids: space.owned_memory_ids.clone(),
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}
