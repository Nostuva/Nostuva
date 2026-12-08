use std::path::{Path, PathBuf};
use std::sync::Arc;

use sha2::{Digest, Sha256};
use sqlx::{Row, SqliteConnection};

use super::commit::begin_immediate;
use super::context::WriteContext;
use super::files::{open_sealed_thumbnail, sealed_source, write_plain_copy, Original};
use super::restore::{add_library_thumbnail, Placement};
use crate::aggregate::FileThumbnailRecord;
use crate::commands::ingest::is_thumbnail_supported;
use crate::commands::spaces::protect::{Fault, Stage};
use crate::sync::exchange::disk::{DiskSpace, MIN_FREE_AFTER_TRANSFER};
use crate::vault::{ObjectRef, ObjectRole, UnlockedSpace};
use crate::vault_files;
use crate::vault_session::{SessionError, SessionResult};

pub const RESTORE_RESERVE: u64 = MIN_FREE_AFTER_TRANSFER;

#[derive(Clone, Copy)]
pub(super) struct JournalTarget<'a> {
    pub vault_space_id: &'a str,
    pub plain_space_id: Option<&'a str>,
}

struct Entry {
    id: i64,
    attachment_id: String,
    content_hash: String,
    thumbnail: bool,
    reference: ObjectRef,
    relpath: String,
    mime_type: String,
    width: Option<i64>,
    height: Option<i64>,
}

pub struct Drained {
    pub placed: usize,
    pub remaining: usize,
    pub finished: bool,
    pub survivors: usize,
}

pub(super) async fn record_original(
    conn: &mut SqliteConnection,
    target: JournalTarget<'_>,
    reference: &ObjectRef,
) -> SessionResult<()> {
    let row: Option<(String, String, String)> = sqlx::query_as(
        "SELECT id, storage_relpath, mime_type FROM attachments WHERE content_hash = $1",
    )
    .bind(&reference.content_hash)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((attachment_id, relpath, mime_type)) = row else {
        return Err(SessionError::Invalid(
            "A file to put back has no library entry".into(),
        ));
    };
    insert(
        conn,
        target,
        &attachment_id,
        &reference.content_hash,
        reference,
        &relpath,
        &mime_type,
        None,
        None,
    )
    .await
}

pub(super) async fn record_thumbnail(
    ctx: &WriteContext<'_>,
    conn: &mut SqliteConnection,
    target: JournalTarget<'_>,
    reference: &ObjectRef,
    content_hash: &str,
    record: &FileThumbnailRecord,
) -> SessionResult<()> {
    let attachment_id: String =
        sqlx::query_scalar("SELECT id FROM attachments WHERE content_hash = $1")
            .bind(content_hash)
            .fetch_one(&mut *conn)
            .await?;
    let present: Option<String> = sqlx::query_scalar(
        "SELECT storage_relpath FROM attachment_thumbs WHERE attachment_id = $1",
    )
    .bind(&attachment_id)
    .fetch_optional(&mut *conn)
    .await?;
    if present.is_some_and(|relpath| ctx.attachments().join(relpath).is_file()) {
        return Ok(());
    }
    let relpath = crate::storage_paths::thumbnail_relpath(content_hash);
    insert(
        conn,
        target,
        &attachment_id,
        content_hash,
        reference,
        &relpath,
        &record.mime_type,
        record.width,
        record.height,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn insert(
    conn: &mut SqliteConnection,
    target: JournalTarget<'_>,
    attachment_id: &str,
    content_hash: &str,
    reference: &ObjectRef,
    relpath: &str,
    mime_type: &str,
    width: Option<i64>,
    height: Option<i64>,
) -> SessionResult<()> {
    let role = match reference.role {
        ObjectRole::Original => "original",
        ObjectRole::Thumbnail => "thumbnail",
    };
    let json = serde_json::to_string(reference)
        .map_err(|error| SessionError::Invalid(error.to_string()))?;
    record_run(conn, target).await?;
    sqlx::query(
        "INSERT INTO vault_restore_journal
           (vault_space_id, plain_space_id, attachment_id, content_hash, role, object_id,
            object_ref_json, relpath, mime_type, width, height)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
         ON CONFLICT (attachment_id, role) DO UPDATE SET
           vault_space_id = excluded.vault_space_id, plain_space_id = excluded.plain_space_id,
           content_hash = excluded.content_hash, object_id = excluded.object_id,
           object_ref_json = excluded.object_ref_json, relpath = excluded.relpath,
           mime_type = excluded.mime_type, width = excluded.width, height = excluded.height,
           placed = 0
         WHERE vault_restore_journal.placed != 0",
    )
    .bind(target.vault_space_id)
    .bind(target.plain_space_id)
    .bind(attachment_id)
    .bind(content_hash)
    .bind(role)
    .bind(reference.object_id.to_hex())
    .bind(json)
    .bind(relpath)
    .bind(mime_type)
    .bind(width)
    .bind(height)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

pub const NOT_ON_WINDOWS: &str =
    "Removing protection isn't available on Windows yet. Nothing was changed.";

pub fn require_supported_platform(os: &str) -> SessionResult<()> {
    // Windows has no free-space read or durable rename here yet, so no restore runs there.
    if os == "windows" {
        return Err(SessionError::Invalid(NOT_ON_WINDOWS.into()));
    }
    Ok(())
}

pub(super) async fn record_run(
    conn: &mut SqliteConnection,
    target: JournalTarget<'_>,
) -> SessionResult<()> {
    sqlx::query(
        "INSERT OR IGNORE INTO vault_restore_runs (vault_space_id, plain_space_id) VALUES ($1, $2)",
    )
    .bind(target.vault_space_id)
    .bind(target.plain_space_id)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

pub(super) async fn require_room_for_run(
    conn: &mut SqliteConnection,
    attachments: &Path,
    disk: &dyn DiskSpace,
    vault_id: &str,
) -> SessionResult<()> {
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT attachment_id, object_ref_json FROM vault_restore_journal
         WHERE vault_space_id = $1 AND placed = 0",
    )
    .bind(vault_id)
    .fetch_all(&mut *conn)
    .await?;
    let mut per_file: std::collections::BTreeMap<String, u64> = Default::default();
    for (attachment_id, json) in rows {
        let reference: ObjectRef = serde_json::from_str(&json)
            .map_err(|error| SessionError::Invalid(error.to_string()))?;
        *per_file.entry(attachment_id).or_default() += reference.plaintext_len;
    }
    match per_file.values().max() {
        Some(largest) => require_room(attachments, disk, *largest),
        None => Ok(()),
    }
}

pub fn require_room(attachments: &Path, disk: &dyn DiskSpace, needed: u64) -> SessionResult<()> {
    let wanted = needed.saturating_add(RESTORE_RESERVE);
    let available = match disk.available_bytes(attachments) {
        Ok(available) => available,
        Err(error) => {
            log::warn!(
                "[vault_write] free space could not be read before restoring a file: {error}"
            );
            return Ok(());
        }
    };
    if available >= wanted {
        return Ok(());
    }
    Err(SessionError::Invalid(format!(
        "There isn't enough free space on this device. This needs about {} free and {} is available. Free some space and try again. Nothing was lost.",
        readable_size(wanted),
        readable_size(available)
    )))
}

pub fn readable_size(bytes: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    let megabytes = bytes as f64 / MB;
    if megabytes >= 1024.0 {
        format!("{:.1} GB", megabytes / 1024.0)
    } else {
        format!("{} MB", megabytes.ceil() as u64)
    }
}

static RESTORE_TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub(super) type Turn = tokio::sync::MutexGuard<'static, ()>;

pub(super) async fn restore_turn() -> Turn {
    RESTORE_TURN.lock().await
}

pub async fn drain(
    ctx: &WriteContext<'_>,
    key: &Arc<UnlockedSpace>,
    disk: &dyn DiskSpace,
    fault: Fault<'_>,
) -> SessionResult<Drained> {
    let turn = restore_turn().await;
    drain_in_turn(&turn, ctx, key, disk, fault).await
}

pub(super) async fn drain_in_turn(
    _turn: &Turn,
    ctx: &WriteContext<'_>,
    key: &Arc<UnlockedSpace>,
    disk: &dyn DiskSpace,
    fault: Fault<'_>,
) -> SessionResult<Drained> {
    let vault_id = key.space_id().to_hex();
    reclaim_placed(ctx.pool, ctx.attachments()).await;
    let mut placed = 0;
    loop {
        let mut conn = ctx.pool.acquire().await?;
        let Some(entry) = next_entry(&mut conn, &vault_id).await? else {
            break;
        };
        let wanted = attachment_still_there(&mut conn, &entry).await?;
        drop(conn);
        if !wanted {
            discard(ctx, &entry).await?;
            continue;
        }
        if !already_in_place(ctx, key, &entry).await? {
            require_room(ctx.attachments(), disk, entry.reference.plaintext_len)?;
            place(ctx, key, &entry, fault).await?;
        }
        let finished = finish(ctx, &entry).await?;
        fault(Stage::RestoredFile);
        if finished.orphaned {
            remove_unclaimed_target(ctx, &entry).await;
        }
        if !finished.orphaned {
            reclaim(
                ctx.pool,
                ctx.attachments(),
                &entry.reference.object_id.to_hex(),
            )
            .await;
        }
        if !entry.thumbnail && !finished.orphaned {
            thumbnail_when_none_was_saved(ctx, &entry).await;
        }
        placed += 1;
    }
    Ok(Drained {
        placed,
        remaining: remaining(ctx, &vault_id).await?,
        finished: false,
        survivors: 0,
    })
}

pub async fn resume(
    ctx: &WriteContext<'_>,
    key: &Arc<UnlockedSpace>,
    disk: &dyn DiskSpace,
) -> SessionResult<Drained> {
    if !run_open(ctx.pool, &key.space_id().to_hex()).await? {
        return Err(SessionError::Invalid(
            "Nothing of this space is waiting to be restored".into(),
        ));
    }
    super::salvage::salvage_retired_on(ctx, key, disk, &|_| {}).await
}

pub async fn run_open(pool: &sqlx::SqlitePool, vault_id: &str) -> SessionResult<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM vault_restore_runs WHERE vault_space_id = $1)",
    )
    .bind(vault_id)
    .fetch_one(pool)
    .await?)
}

pub(super) async fn finalize(
    ctx: &WriteContext<'_>,
    key: &Arc<UnlockedSpace>,
) -> SessionResult<bool> {
    let vault_id = key.space_id().to_hex();
    if remaining(ctx, &vault_id).await? > 0 {
        return Ok(false);
    }
    sqlx::query(
        "UPDATE vault_restore_journal SET placed = 1 WHERE vault_space_id = $1 AND placed = 2",
    )
    .bind(&vault_id)
    .execute(ctx.pool)
    .await?;
    if !reclaim_placed(ctx.pool, ctx.attachments()).await {
        return Ok(false);
    }
    if let Err(error) = super::garbage::collect_retired(ctx, key).await {
        log::warn!("[vault_write] a retired vault waits for its collection: {error}");
        return Ok(false);
    }
    let mut conn = ctx.pool.acquire().await?;
    begin_immediate(&mut conn).await?;
    let outcome = async {
        sqlx::query("DELETE FROM vault_restore_journal WHERE vault_space_id = $1")
            .bind(&vault_id)
            .execute(&mut *conn)
            .await?;
        sqlx::query("DELETE FROM vault_restore_runs WHERE vault_space_id = $1")
            .bind(&vault_id)
            .execute(&mut *conn)
            .await?;
        Ok::<(), SessionError>(())
    }
    .await;
    super::commit::settle(&mut conn, outcome).await?;
    Ok(true)
}

pub async fn remaining(ctx: &WriteContext<'_>, vault_id: &str) -> SessionResult<usize> {
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM vault_restore_journal WHERE vault_space_id = $1 AND placed = 0",
    )
    .bind(vault_id)
    .fetch_one(ctx.pool)
    .await?;
    Ok(count as usize)
}

pub async fn restore_pending_for(
    conn: &mut SqliteConnection,
    attachment_id: &str,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM vault_restore_journal WHERE attachment_id = $1 AND placed = 0)",
    )
    .bind(attachment_id)
    .fetch_one(&mut *conn)
    .await
}

async fn next_entry(conn: &mut SqliteConnection, vault_id: &str) -> SessionResult<Option<Entry>> {
    let row = sqlx::query(
        "SELECT id, attachment_id, content_hash, role, object_ref_json, relpath, mime_type, width, height
         FROM vault_restore_journal WHERE vault_space_id = $1 AND placed = 0 ORDER BY id LIMIT 1",
    )
    .bind(vault_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let json: String = row.try_get("object_ref_json")?;
    let reference: ObjectRef =
        serde_json::from_str(&json).map_err(|error| SessionError::Invalid(error.to_string()))?;
    let role: String = row.try_get("role")?;
    Ok(Some(Entry {
        id: row.try_get("id")?,
        attachment_id: row.try_get("attachment_id")?,
        content_hash: row.try_get("content_hash")?,
        thumbnail: role == "thumbnail",
        reference,
        relpath: row.try_get("relpath")?,
        mime_type: row.try_get("mime_type")?,
        width: row.try_get("width")?,
        height: row.try_get("height")?,
    }))
}

async fn attachment_still_there(conn: &mut SqliteConnection, entry: &Entry) -> SessionResult<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM attachments WHERE id = $1 AND content_hash = $2)",
    )
    .bind(&entry.attachment_id)
    .bind(&entry.content_hash)
    .fetch_one(&mut *conn)
    .await?)
}

pub(crate) fn part_path(target: &Path) -> PathBuf {
    let mut name = target.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{}.part", hex::encode(rand::random::<[u8; 8]>())));
    target.with_file_name(name)
}

fn is_part_of(candidate: &Path, target: &Path) -> bool {
    let (Some(name), Some(stem)) = (candidate.file_name(), target.file_name()) else {
        return false;
    };
    let (name, stem) = (name.to_string_lossy(), stem.to_string_lossy());
    name.ends_with(".part")
        && name
            .strip_prefix(stem.as_ref())
            .is_some_and(|rest| rest.starts_with('.'))
}

struct PartGuard(PathBuf);

impl Drop for PartGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

async fn already_in_place(
    ctx: &WriteContext<'_>,
    key: &Arc<UnlockedSpace>,
    entry: &Entry,
) -> SessionResult<bool> {
    let target = ctx.attachments().join(&entry.relpath);
    if !target.is_file() {
        return Ok(false);
    }
    let matches = if entry.thumbnail {
        let expected = open_sealed_thumbnail(ctx.attachments(), key, &entry.reference).await?;
        std::fs::read(&target).is_ok_and(|bytes| bytes.as_slice() == expected.as_slice())
    } else {
        has_hash(&target, &entry.content_hash).await
    };
    if matches {
        std::fs::File::open(&target)?.sync_all()?;
        vault_files::sync_parent(&target)?;
    }
    Ok(matches)
}

async fn place(
    ctx: &WriteContext<'_>,
    key: &Arc<UnlockedSpace>,
    entry: &Entry,
    fault: Fault<'_>,
) -> SessionResult<()> {
    let target = ctx.attachments().join(&entry.relpath);
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let part = PartGuard(part_path(&target));
    if entry.thumbnail {
        let bytes = open_sealed_thumbnail(ctx.attachments(), key, &entry.reference).await?;
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&part.0)?;
        std::io::Write::write_all(&mut file, &bytes)?;
        file.sync_all()?;
    } else {
        let source = sealed_source(ctx.attachments(), key, &entry.reference)?;
        write_plain_copy(
            &Original::Source(source),
            part.0.clone(),
            &entry.content_hash,
        )
        .await?;
    }
    fault(Stage::FileWritten);
    std::fs::rename(&part.0, &target)?;
    fault(Stage::FileRenamed);
    vault_files::sync_parent(&target)?;
    Ok(())
}

async fn has_hash(target: &Path, content_hash: &str) -> bool {
    let target = target.to_path_buf();
    let expected = content_hash.to_string();
    tokio::task::spawn_blocking(move || {
        let Ok(mut file) = std::fs::File::open(&target) else {
            return false;
        };
        let mut hasher = Sha256::new();
        let mut buffer = vec![0u8; 64 * 1024];
        loop {
            match std::io::Read::read(&mut file, &mut buffer) {
                Ok(0) => break,
                Ok(count) => hasher.update(&buffer[..count]),
                Err(_) => return false,
            }
        }
        hex::encode(hasher.finalize()) == expected
    })
    .await
    .unwrap_or(false)
}

struct Finished {
    orphaned: bool,
}

async fn finish(ctx: &WriteContext<'_>, entry: &Entry) -> SessionResult<Finished> {
    let mut conn = ctx.pool.acquire().await?;
    begin_immediate(&mut conn).await?;
    let outcome = async {
        let ours = sqlx::query(
            "UPDATE vault_restore_journal SET placed = 1 WHERE id = $1 AND placed = 0",
        )
        .bind(entry.id)
        .execute(&mut *conn)
        .await?
        .rows_affected()
            == 1;
        let orphaned = !ours || !attachment_still_there(&mut conn, entry).await?;
        if orphaned {
            sqlx::query("UPDATE vault_restore_journal SET placed = 2 WHERE id = $1 AND placed = 1")
                .bind(entry.id)
                .execute(&mut *conn)
                .await?;
            return Ok::<Finished, SessionError>(Finished { orphaned });
        }
        if entry.thumbnail {
            let bytes = std::fs::read(ctx.attachments().join(&entry.relpath))?;
            let fingerprint = crate::thumbnail_hash::of_bytes(&bytes);
            sqlx::query("UPDATE vault_restore_journal SET placed_sha256 = $1 WHERE id = $2")
                .bind(&fingerprint)
                .bind(entry.id)
                .execute(&mut *conn)
                .await?;
            sqlx::query(
                "INSERT OR REPLACE INTO attachment_thumbs
                   (attachment_id, mime_type, byte_size, width, height, storage_relpath, content_sha256)
                 VALUES ($1, $2, $3, $4, $5, $6, $7)",
            )
            .bind(&entry.attachment_id)
            .bind(&entry.mime_type)
            .bind(bytes.len() as i64)
            .bind(entry.width)
            .bind(entry.height)
            .bind(&entry.relpath)
            .bind(&fingerprint)
            .execute(&mut *conn)
            .await?;
        }
        let_go_of_object(&mut conn, &entry.reference.object_id.to_hex()).await?;
        Ok::<Finished, SessionError>(Finished { orphaned })
    }
    .await;
    super::commit::settle(&mut conn, outcome).await
}

async fn discard(ctx: &WriteContext<'_>, entry: &Entry) -> SessionResult<()> {
    sqlx::query("UPDATE vault_restore_journal SET placed = 2 WHERE id = $1 AND placed = 0")
        .bind(entry.id)
        .execute(ctx.pool)
        .await?;
    log::info!("[vault_write] a file to restore was deleted meanwhile; it is not put back");
    remove_unclaimed_target(ctx, entry).await;
    Ok(())
}

async fn let_go_of_object(conn: &mut SqliteConnection, object_id: &str) -> SessionResult<()> {
    let still_needed: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM vault_restore_journal WHERE object_id = $1 AND placed IN (0, 2))",
    )
    .bind(object_id)
    .fetch_one(&mut *conn)
    .await?;
    if !still_needed {
        sqlx::query("DELETE FROM vault_objects WHERE object_id = $1")
            .bind(object_id)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

async fn remove_unclaimed_target(ctx: &WriteContext<'_>, entry: &Entry) {
    let Ok(mut conn) = ctx.pool.acquire().await else {
        return;
    };
    if begin_immediate(&mut conn).await.is_err() {
        return;
    }
    let claimed: Result<bool, sqlx::Error> = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM attachments WHERE content_hash = $1)
             OR EXISTS(SELECT 1 FROM sync_snapshot_files WHERE file_key = $1)",
    )
            .bind(&entry.content_hash)
            .fetch_one(&mut *conn)
            .await;
    // Ordinary import places its file inside the same write lock, so it cannot land between the check and the unlink.
    if matches!(claimed, Ok(false)) {
        let _ = std::fs::remove_file(ctx.attachments().join(&entry.relpath));
    }
    let _ = sqlx::query("COMMIT").execute(&mut *conn).await;
}

async fn reclaim(pool: &sqlx::SqlitePool, attachments: &Path, object_id: &str) -> bool {
    let releasable: Result<bool, sqlx::Error> = sqlx::query_scalar(
        "SELECT NOT EXISTS(SELECT 1 FROM vault_restore_journal WHERE object_id = $1 AND placed IN (0, 2))
            AND NOT EXISTS(SELECT 1 FROM vault_objects WHERE object_id = $1)
            AND NOT EXISTS(SELECT 1 FROM sync_snapshot_files WHERE file_key = $1)",
    )
    .bind(object_id)
    .fetch_one(pool)
    .await;
    match releasable {
        Ok(true) => {}
        Ok(false) => return true,
        Err(_) => return false,
    }
    let Ok(path) = vault_files::object_path(attachments, object_id) else {
        return false;
    };
    let removed = match std::fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return true,
        Err(error) => Err(error),
    };
    match removed.and_then(|()| vault_files::sync_parent(&path)) {
        Ok(()) => true,
        Err(error) => {
            log::warn!(
                "[vault_write] a restored file's encrypted copy waits to be removed: {error}"
            );
            false
        }
    }
}

async fn reclaim_placed(pool: &sqlx::SqlitePool, attachments: &Path) -> bool {
    let Ok(objects) = sqlx::query_scalar::<_, String>(
        "SELECT DISTINCT object_id FROM vault_restore_journal WHERE placed = 1",
    )
    .fetch_all(pool)
    .await
    else {
        return false;
    };
    let mut every = true;
    for object_id in objects {
        every &= reclaim(pool, attachments, &object_id).await;
    }
    every
}

async fn thumbnail_when_none_was_saved(ctx: &WriteContext<'_>, entry: &Entry) {
    if !is_thumbnail_supported(&entry.mime_type) {
        return;
    }
    let present: Result<bool, sqlx::Error> = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM attachment_thumbs WHERE attachment_id = $1)
            OR EXISTS(SELECT 1 FROM vault_restore_journal WHERE attachment_id = $1 AND role = 'thumbnail' AND placed = 0)",
    )
    .bind(&entry.attachment_id)
    .fetch_one(ctx.pool)
    .await;
    if !matches!(present, Ok(false)) {
        return;
    }
    let placement = Placement {
        attachment_id: entry.attachment_id.clone(),
        relpath: entry.relpath.clone(),
        content_hash: entry.content_hash.clone(),
        mime_type: entry.mime_type.clone(),
        thumbnail: false,
    };
    if let Err(error) = add_library_thumbnail(ctx.pool, ctx.attachments(), &placement).await {
        log::warn!("[vault_write] thumbnail for a restored file was not made: {error}");
    }
}

pub async fn recover_restores(pool: &sqlx::SqlitePool, attachments: &Path) {
    let _turn = restore_turn().await;
    let relpaths: Vec<String> =
        sqlx::query_scalar("SELECT relpath FROM vault_restore_journal WHERE placed = 0")
            .fetch_all(pool)
            .await
            .unwrap_or_default();
    for relpath in relpaths {
        let target = attachments.join(relpath);
        let Some(parent) = target.parent() else {
            continue;
        };
        let Ok(entries) = std::fs::read_dir(parent) else {
            continue;
        };
        for candidate in entries.flatten().map(|entry| entry.path()) {
            if is_part_of(&candidate, &target) {
                let _ = std::fs::remove_file(&candidate);
            }
        }
    }
    reclaim_placed(pool, attachments).await;
}
