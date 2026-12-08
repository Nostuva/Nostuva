use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use sqlx::{Row, Sqlite, SqlitePool, Transaction};
use tauri::{AppHandle, Manager};

use crate::db;
use crate::vectors::VectorIndex;

pub const RETENTION_DAYS: i64 = 30;
const DAY_MS: i64 = 86_400_000;
pub const RETENTION_MS: i64 = RETENTION_DAYS * DAY_MS;
const BATCH_SIZE: usize = 50;

pub trait Clock: Send + Sync {
    fn now_ms(&self) -> i64;
}

pub struct SystemClock;

impl Clock for SystemClock {
    fn now_ms(&self) -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_millis() as i64)
            .unwrap_or(0)
    }
}

pub struct TrashEnv<'a> {
    pub pool: &'a SqlitePool,
    pub attachments_dir: &'a Path,
    pub vectors: &'a VectorIndex,
}

#[derive(Debug, Clone, Copy)]
pub enum Selection<'a> {
    Ids(&'a [String]),
    ExpiredBefore(i64),
    AllTrashed,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct DeleteReport {
    pub memories: usize,
    pub attachments: usize,
    pub files: usize,
    #[serde(skip)]
    pub memory_ids: Vec<String>,
}

impl DeleteReport {
    fn absorb(&mut self, other: DeleteReport) {
        self.memories += other.memories;
        self.attachments += other.attachments;
        self.files += other.files;
        self.memory_ids.extend(other.memory_ids);
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct RestoreReport {
    pub restored: Vec<String>,
    pub missed_reminders: usize,
}

#[derive(Debug, Serialize)]
pub struct TrashedMemory {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub title: Option<String>,
    pub body: Option<String>,
    pub description: Option<String>,
    pub source_url: Option<String>,
    pub source_kind: Option<String>,
    pub payload_json: Option<String>,
    pub is_pinned: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: i64,
    pub attachments: serde_json::Value,
}

fn placeholders(count: usize, first_index: usize) -> String {
    (0..count)
        .map(|offset| format!("?{}", first_index + offset))
        .collect::<Vec<_>>()
        .join(",")
}

fn db_error(action: &str, error: sqlx::Error) -> String {
    format!("Failed to {action}: {error}")
}

pub async fn trash_memories(
    pool: &SqlitePool,
    ids: &[String],
    now_ms: i64,
) -> Result<usize, String> {
    let mut trashed = 0;
    for chunk in ids.chunks(BATCH_SIZE) {
        let sql = format!(
            "UPDATE memories SET deleted_at = ?1 WHERE deleted_at IS NULL AND id IN ({})",
            placeholders(chunk.len(), 2)
        );
        let mut query = sqlx::query(&sql).bind(now_ms);
        for id in chunk {
            query = query.bind(id);
        }
        let result = query
            .execute(pool)
            .await
            .map_err(|e| db_error("move memories to Trash", e))?;
        trashed += result.rows_affected() as usize;
    }
    Ok(trashed)
}

pub async fn restore_memories(
    pool: &SqlitePool,
    vectors: &VectorIndex,
    ids: &[String],
    now_ms: i64,
) -> Result<RestoreReport, String> {
    let mut report = RestoreReport::default();
    for chunk in ids.chunks(BATCH_SIZE) {
        let mut tx = pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| db_error("restore memories", e))?;

        let sql = format!(
            "UPDATE memories SET deleted_at = NULL WHERE deleted_at IS NOT NULL AND id IN ({}) RETURNING id",
            placeholders(chunk.len(), 1)
        );
        let mut query = sqlx::query(&sql);
        for id in chunk {
            query = query.bind(id);
        }
        let restored: Vec<String> = query
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| db_error("restore memories", e))?
            .iter()
            .map(|row| row.get("id"))
            .collect();

        if !restored.is_empty() {
            let sql = format!(
                "UPDATE schedule_occurrences
                 SET status = 'cancelled', last_error = 'Came due while in Trash'
                 WHERE status = 'pending' AND fire_at <= ?1 AND memory_id IN ({})",
                placeholders(restored.len(), 2)
            );
            let mut query = sqlx::query(&sql).bind(now_ms);
            for id in &restored {
                query = query.bind(id);
            }
            let missed = query
                .execute(&mut *tx)
                .await
                .map_err(|e| db_error("cancel reminders that came due in Trash", e))?;
            report.missed_reminders += missed.rows_affected() as usize;
        }

        tx.commit()
            .await
            .map_err(|e| db_error("restore memories", e))?;

        vectors.reindex_memories(pool, &restored).await?;
        report.restored.extend(restored);
    }
    Ok(report)
}

pub async fn trash_count(pool: &SqlitePool) -> Result<i64, String> {
    sqlx::query_scalar("SELECT COUNT(*) FROM memories WHERE deleted_at IS NOT NULL")
        .fetch_one(pool)
        .await
        .map_err(|e| db_error("count Trash", e))
}

pub async fn list_trash(pool: &SqlitePool) -> Result<Vec<TrashedMemory>, String> {
    let rows = sqlx::query(
        r#"SELECT m.id, m.type, m.title, m.body, m.description, m.source_url, m.source_kind,
                  m.payload_json, m.is_pinned, m.created_at, m.updated_at, m.deleted_at,
                  COALESCE(
                    json_group_array(
                      CASE WHEN a.id IS NULL THEN NULL ELSE json_object(
                        'id', a.id,
                        'content_hash', a.content_hash,
                        'mime_type', a.mime_type,
                        'byte_size', a.byte_size,
                        'width', a.width,
                        'height', a.height,
                        'original_name', a.original_name,
                        'storage_relpath', a.storage_relpath,
                        'created_at', a.created_at
                      ) END
                    ) FILTER (WHERE a.id IS NOT NULL),
                    '[]'
                  ) AS attachments_json
           FROM memories m
           LEFT JOIN memory_attachments ma ON ma.memory_id = m.id
           LEFT JOIN attachments a ON a.id = ma.attachment_id
           WHERE m.deleted_at IS NOT NULL
           GROUP BY m.id
           ORDER BY m.deleted_at DESC, m.id DESC"#,
    )
    .fetch_all(pool)
    .await
    .map_err(|e| db_error("list Trash", e))?;

    Ok(rows
        .iter()
        .map(|row| {
            let json: String = row.get("attachments_json");
            let attachments = serde_json::from_str(&json).unwrap_or_else(|_| serde_json::json!([]));
            TrashedMemory {
                id: row.get("id"),
                kind: row.get("type"),
                title: row.get("title"),
                body: row.get("body"),
                description: row.get("description"),
                source_url: row.get("source_url"),
                source_kind: row.get("source_kind"),
                payload_json: row.get("payload_json"),
                is_pinned: row.get("is_pinned"),
                created_at: row.get("created_at"),
                updated_at: row.get("updated_at"),
                deleted_at: row.get("deleted_at"),
                attachments,
            }
        })
        .collect())
}

pub async fn purge_expired(env: &TrashEnv<'_>, clock: &dyn Clock) -> Result<DeleteReport, String> {
    let cutoff = clock.now_ms() - RETENTION_MS;
    delete_permanently(env, Selection::ExpiredBefore(cutoff)).await
}

pub async fn delete_permanently(
    env: &TrashEnv<'_>,
    selection: Selection<'_>,
) -> Result<DeleteReport, String> {
    let mut total = DeleteReport::default();
    match selection {
        Selection::Ids(ids) => {
            for chunk in ids.chunks(BATCH_SIZE) {
                total.absorb(delete_batch(env, Selection::Ids(chunk)).await?);
            }
        }
        open_ended => loop {
            let batch = delete_batch(env, open_ended).await?;
            if batch.memories == 0 {
                break;
            }
            total.absorb(batch);
        },
    }
    Ok(total)
}

async fn delete_batch(
    env: &TrashEnv<'_>,
    selection: Selection<'_>,
) -> Result<DeleteReport, String> {
    let (report, files) = commit_delete_batch(env.pool, selection).await?;
    finish_delete_batch(env, report, &files).await
}

async fn finish_delete_batch(
    env: &TrashEnv<'_>,
    mut report: DeleteReport,
    files: &[AttachmentFile],
) -> Result<DeleteReport, String> {
    for id in &report.memory_ids {
        env.vectors.remove_memory(id)?;
    }
    report.files = match remove_unreferenced_files(env.pool, env.attachments_dir, files).await {
        Ok(removed) => removed,
        Err(error) => {
            log::warn!("[trash] could not clean up files after permanent delete: {error}");
            0
        }
    };
    Ok(report)
}

async fn commit_delete_batch(
    pool: &SqlitePool,
    selection: Selection<'_>,
) -> Result<(DeleteReport, Vec<AttachmentFile>), String> {
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|e| db_error("start permanent delete", e))?;

    require_foreign_keys(&mut tx).await?;

    let memory_ids = select_trashed_ids(&mut tx, selection).await?;
    if memory_ids.is_empty() {
        return Ok((DeleteReport::default(), Vec::new()));
    }

    let candidates = linked_attachment_ids(&mut tx, &memory_ids).await?;

    delete_sync_bookkeeping(&mut tx, &memory_ids).await?;
    delete_memory_rows(&mut tx, &memory_ids).await?;

    let orphans = unreferenced_attachments(&mut tx, &candidates).await?;
    let files = attachment_files(&mut tx, &orphans).await?;
    delete_attachment_rows(&mut tx, &orphans).await?;

    tx.commit()
        .await
        .map_err(|e| db_error("finish permanent delete", e))?;

    Ok((
        DeleteReport {
            memories: memory_ids.len(),
            attachments: orphans.len(),
            files: 0,
            memory_ids,
        },
        files,
    ))
}

async fn require_foreign_keys(tx: &mut Transaction<'_, Sqlite>) -> Result<(), String> {
    let enabled: i64 = sqlx::query_scalar("SELECT foreign_keys FROM pragma_foreign_keys")
        .fetch_one(&mut **tx)
        .await
        .map_err(|e| db_error("check foreign keys", e))?;
    if enabled == 1 {
        Ok(())
    } else {
        Err("Refusing to delete permanently: foreign key enforcement is off".to_string())
    }
}

async fn select_trashed_ids(
    tx: &mut Transaction<'_, Sqlite>,
    selection: Selection<'_>,
) -> Result<Vec<String>, String> {
    let rows = match selection {
        Selection::Ids(ids) => {
            let sql = format!(
                "SELECT id FROM memories WHERE deleted_at IS NOT NULL AND id IN ({})",
                placeholders(ids.len(), 1)
            );
            let mut query = sqlx::query(&sql);
            for id in ids {
                query = query.bind(id);
            }
            query.fetch_all(&mut **tx).await
        }
        Selection::ExpiredBefore(cutoff) => {
            sqlx::query(
                "SELECT id FROM memories
                 WHERE deleted_at IS NOT NULL AND deleted_at < ?1
                 ORDER BY deleted_at ASC LIMIT ?2",
            )
            .bind(cutoff)
            .bind(BATCH_SIZE as i64)
            .fetch_all(&mut **tx)
            .await
        }
        Selection::AllTrashed => {
            sqlx::query(
                "SELECT id FROM memories WHERE deleted_at IS NOT NULL
                 ORDER BY deleted_at ASC LIMIT ?1",
            )
            .bind(BATCH_SIZE as i64)
            .fetch_all(&mut **tx)
            .await
        }
    }
    .map_err(|e| db_error("select trashed memories", e))?;
    Ok(rows.iter().map(|row| row.get("id")).collect())
}

async fn linked_attachment_ids(
    tx: &mut Transaction<'_, Sqlite>,
    memory_ids: &[String],
) -> Result<Vec<String>, String> {
    let marks = placeholders(memory_ids.len(), 1);
    let sql = format!(
        "SELECT attachment_id AS id FROM memory_attachments WHERE memory_id IN ({marks})
         UNION
         SELECT attachment_id AS id FROM voice_meta
         WHERE attachment_id IS NOT NULL AND memory_id IN ({marks})
         UNION SELECT layer_attachment_id AS id FROM memory_pdf_annotations WHERE memory_id IN ({marks})"
    );
    let mut query = sqlx::query(&sql);
    for id in memory_ids {
        query = query.bind(id);
    }
    let rows = query
        .fetch_all(&mut **tx)
        .await
        .map_err(|e| db_error("find attachments of trashed memories", e))?;
    Ok(rows.iter().map(|row| row.get("id")).collect())
}

async fn delete_sync_bookkeeping(
    tx: &mut Transaction<'_, Sqlite>,
    memory_ids: &[String],
) -> Result<(), String> {
    let sql = format!(
        "DELETE FROM sync_pending_references WHERE memory_id IN ({})",
        placeholders(memory_ids.len(), 1)
    );
    let mut query = sqlx::query(&sql);
    for id in memory_ids {
        query = query.bind(id);
    }
    query
        .execute(&mut **tx)
        .await
        .map_err(|e| db_error("clear sync bookkeeping", e))?;
    Ok(())
}

async fn delete_memory_rows(
    tx: &mut Transaction<'_, Sqlite>,
    memory_ids: &[String],
) -> Result<(), String> {
    let sql = format!(
        "DELETE FROM memories WHERE deleted_at IS NOT NULL AND id IN ({})",
        placeholders(memory_ids.len(), 1)
    );
    let mut query = sqlx::query(&sql);
    for id in memory_ids {
        query = query.bind(id);
    }
    let deleted = query
        .execute(&mut **tx)
        .await
        .map_err(|e| db_error("delete memories", e))?;
    if deleted.rows_affected() as usize != memory_ids.len() {
        return Err("A memory left Trash while it was being deleted".to_string());
    }
    Ok(())
}

pub(crate) async fn unreferenced_attachments(
    tx: &mut Transaction<'_, Sqlite>,
    candidates: &[String],
) -> Result<Vec<String>, String> {
    if candidates.is_empty() {
        return Ok(Vec::new());
    }
    let sql = format!(
        "SELECT a.id AS id FROM attachments a
         WHERE a.id IN ({})
           AND NOT EXISTS (SELECT 1 FROM memory_attachments ma WHERE ma.attachment_id = a.id)
           AND NOT EXISTS (SELECT 1 FROM voice_meta v WHERE v.attachment_id = a.id)
           AND NOT EXISTS (SELECT 1 FROM memory_pdf_annotations p WHERE p.layer_attachment_id = a.id)
           AND NOT EXISTS (SELECT 1 FROM spaces s WHERE s.image_attachment_id = a.id)
           AND NOT EXISTS (
             SELECT 1 FROM memories m WHERE m.body IS NOT NULL AND instr(m.body, a.id) > 0
           )",
        placeholders(candidates.len(), 1)
    );
    let mut query = sqlx::query(&sql);
    for id in candidates {
        query = query.bind(id);
    }
    let rows = query
        .fetch_all(&mut **tx)
        .await
        .map_err(|e| db_error("find unreferenced attachments", e))?;
    Ok(rows.iter().map(|row| row.get("id")).collect())
}

pub(crate) async fn storage_paths(
    tx: &mut Transaction<'_, Sqlite>,
    attachment_ids: &[String],
) -> Result<Vec<String>, String> {
    let paths = attachment_files(tx, attachment_ids)
        .await?
        .into_iter()
        .map(|file| file.relpath)
        .collect::<std::collections::BTreeSet<_>>();
    Ok(paths.into_iter().collect())
}

#[derive(sqlx::FromRow)]
struct AttachmentFile {
    content_hash: String,
    relpath: String,
}

async fn attachment_files(
    tx: &mut Transaction<'_, Sqlite>,
    attachment_ids: &[String],
) -> Result<Vec<AttachmentFile>, String> {
    if attachment_ids.is_empty() {
        return Ok(Vec::new());
    }
    let marks = placeholders(attachment_ids.len(), 1);
    let sql = format!(
        "SELECT content_hash, storage_relpath AS relpath FROM attachments WHERE id IN ({marks})
         UNION
         SELECT a.content_hash, t.storage_relpath FROM attachment_thumbs t
         JOIN attachments a ON a.id = t.attachment_id WHERE a.id IN ({marks})"
    );
    let mut query = sqlx::query_as(&sql);
    for id in attachment_ids {
        query = query.bind(id);
    }
    query
        .fetch_all(&mut **tx)
        .await
        .map_err(|e| db_error("find attachment files", e))
}

pub(crate) async fn delete_attachment_rows(
    tx: &mut Transaction<'_, Sqlite>,
    attachment_ids: &[String],
) -> Result<(), String> {
    if attachment_ids.is_empty() {
        return Ok(());
    }
    let sql = format!(
        "DELETE FROM attachments WHERE id IN ({})",
        placeholders(attachment_ids.len(), 1)
    );
    let mut query = sqlx::query(&sql);
    for id in attachment_ids {
        query = query.bind(id);
    }
    query
        .execute(&mut **tx)
        .await
        .map_err(|e| db_error("delete attachments", e))?;
    Ok(())
}

fn contained_path(root: &Path, relpath: &str) -> Option<PathBuf> {
    let relative = Path::new(relpath);
    let stays_inside = relative
        .components()
        .all(|component| matches!(component, Component::Normal(_)));
    stays_inside.then(|| root.join(relative))
}

async fn remove_unreferenced_files(
    pool: &SqlitePool,
    root: &Path,
    files: &[AttachmentFile],
) -> Result<usize, String> {
    if files.is_empty() {
        return Ok(0);
    }
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .map_err(|e| db_error("lock attachment cleanup", e))?;
    let mut removed = 0;
    let mut released = std::collections::BTreeSet::new();
    for AttachmentFile {
        content_hash,
        relpath,
    } in files
    {
        let referenced: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM attachments WHERE content_hash = $1)")
                .bind(content_hash)
                .fetch_one(&mut *tx)
                .await
                .map_err(|e| db_error("recheck attachment references", e))?;
        let held = crate::sync::snapshots::holds::is_held(&mut *tx, content_hash)
            .await
            .map_err(|e| db_error("check safety copies", e))?;
        if referenced || held {
            continue;
        }
        released.insert(content_hash.as_str());
        let Some(path) = contained_path(root, relpath) else {
            log::warn!(
                "[trash] not removing attachment file outside the attachments directory: {relpath}"
            );
            continue;
        };
        // A cancelled async unlink could outlive the SQLite write lock.
        match std::fs::remove_file(&path) {
            Ok(()) => {
                removed += 1;
                remove_empty_parents(root, &path);
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => log::warn!("[trash] could not remove {}: {error}", path.display()),
        }
    }
    // The display copy and display-sized copies go with the file; they are caches, not counted.
    for content_hash in released {
        for relpath in crate::media::derived::cache_relpaths(content_hash) {
            if let Some(path) = contained_path(root, &relpath) {
                if std::fs::remove_file(&path).is_ok() {
                    remove_empty_parents(root, &path);
                }
            }
        }
    }
    tx.commit()
        .await
        .map_err(|e| db_error("finish attachment cleanup", e))?;
    Ok(removed)
}

fn remove_empty_parents(root: &Path, file: &Path) {
    let mut current = file.parent();
    while let Some(dir) = current {
        if dir == root || !dir.starts_with(root) {
            break;
        }
        if std::fs::remove_dir(dir).is_err() {
            break;
        }
        current = dir.parent();
    }
}

pub const PURGE_INTERVAL: std::time::Duration = std::time::Duration::from_secs(6 * 60 * 60);

pub async fn run_purge_loop(app: AppHandle) {
    loop {
        match purge_with_app(&app).await {
            Ok(report) if report.memories > 0 => log::info!(
                "[trash] purged {} memory(ies), {} attachment(s), {} file(s)",
                report.memories,
                report.attachments,
                report.files
            ),
            Ok(_) => {}
            Err(error) => log::warn!("[trash] purge failed: {error}"),
        }
        tokio::time::sleep(PURGE_INTERVAL).await;
    }
}

async fn purge_with_app(app: &AppHandle) -> Result<DeleteReport, String> {
    let pool = db::get_pool(app)?;
    let attachments_dir = db::get_attachments_dir(app)?;
    let vectors = app.state::<VectorIndex>();
    let env = TrashEnv {
        pool: &pool,
        attachments_dir: &attachments_dir,
        vectors: &vectors,
    };
    let report = purge_expired(&env, &SystemClock).await?;
    if report.memories > 0 {
        crate::scheduler::sync_os_alarms(app).await;
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::blocks::Block;
    use crate::search::memory_search::{search_memories, SemanticQuery};
    use crate::testing::*;
    use crate::vectors::Modality;
    use std::sync::atomic::{AtomicI64, Ordering};

    const MODEL: &str = "test:model";
    const T0: i64 = 1_800_000_000_000;

    struct FakeClock(AtomicI64);

    impl FakeClock {
        fn at(now_ms: i64) -> Self {
            Self(AtomicI64::new(now_ms))
        }

        fn advance_ms(&self, ms: i64) {
            self.0.fetch_add(ms, Ordering::SeqCst);
        }
    }

    impl Clock for FakeClock {
        fn now_ms(&self) -> i64 {
            self.0.load(Ordering::SeqCst)
        }
    }

    struct Fixture {
        _dir: tempfile::TempDir,
        pool: SqlitePool,
        attachments: PathBuf,
        vectors: VectorIndex,
    }

    impl Fixture {
        async fn new() -> Self {
            let dir = tempfile::tempdir().expect("temp dir");
            let pool = migrated_pool(&dir.path().join("memories.db")).await;
            let attachments = dir.path().join("attachments");
            std::fs::create_dir_all(&attachments).unwrap();
            Self {
                _dir: dir,
                pool,
                attachments,
                vectors: VectorIndex::new(),
            }
        }

        fn env(&self) -> TrashEnv<'_> {
            TrashEnv {
                pool: &self.pool,
                attachments_dir: &self.attachments,
                vectors: &self.vectors,
            }
        }

        async fn exec(&self, sql: &str, binds: &[&str]) {
            let mut query = sqlx::query(sql);
            for value in binds {
                query = query.bind(*value);
            }
            query
                .execute(&self.pool)
                .await
                .unwrap_or_else(|e| panic!("{sql}: {e}"));
        }

        async fn count(&self, sql: &str, binds: &[&str]) -> i64 {
            let mut query = sqlx::query_scalar(sql);
            for value in binds {
                query = query.bind(*value);
            }
            query.fetch_one(&self.pool).await.expect(sql)
        }

        async fn add_attachment(&self, id: &str, relpath: &str, thumb_relpath: Option<&str>) {
            self.exec(
                "INSERT INTO attachments (id, content_hash, mime_type, byte_size, storage_relpath)
                 VALUES ($1, $1, 'image/png', 3, $2)",
                &[id, relpath],
            )
            .await;
            self.write_file(relpath);
            if let Some(thumb) = thumb_relpath {
                self.exec(
                    "INSERT INTO attachment_thumbs (attachment_id, mime_type, byte_size, storage_relpath)
                     VALUES ($1, 'image/webp', 3, $2)",
                    &[id, thumb],
                )
                .await;
                self.write_file(thumb);
            }
        }

        fn write_file(&self, relpath: &str) {
            let path = self.attachments.join(relpath);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"png").unwrap();
        }

        fn file_exists(&self, relpath: &str) -> bool {
            self.attachments.join(relpath).exists()
        }

        async fn link(&self, memory_id: &str, attachment_id: &str) {
            self.exec(
                "INSERT INTO memory_attachments (memory_id, attachment_id, position) VALUES ($1, $2, 0)",
                &[memory_id, attachment_id],
            )
            .await;
        }

        async fn trash(&self, id: &str, deleted_at: i64) {
            self.exec(
                "UPDATE memories SET deleted_at = $2 WHERE id = $1",
                &[id, &deleted_at.to_string()],
            )
            .await;
        }

        async fn deleted_at(&self, id: &str) -> Option<i64> {
            sqlx::query_scalar("SELECT deleted_at FROM memories WHERE id = $1")
                .bind(id)
                .fetch_one(&self.pool)
                .await
                .unwrap()
        }

        async fn occurrence_status(&self, id: &str) -> String {
            sqlx::query_scalar("SELECT status FROM schedule_occurrences WHERE id = $1")
                .bind(id)
                .fetch_one(&self.pool)
                .await
                .unwrap()
        }

        async fn memory_exists(&self, id: &str) -> bool {
            self.count("SELECT COUNT(*) FROM memories WHERE id = $1", &[id])
                .await
                == 1
        }

        async fn seed_full_memory(&self, id: &str) {
            let attachment = format!("att-{id}");
            let voice_attachment = format!("voice-{id}");
            let body = format!(
                r#"{{"type":"doc","content":[{{"type":"image","attrs":{{"src":"attachment://{attachment}"}}}}]}}"#
            );
            insert_memory(&self.pool, id, Some("Trash me"), Some(&body)).await;
            self.add_attachment(
                &attachment,
                &format!("ab/{id}.png"),
                Some(&format!("ab/{id}_thumb.webp")),
            )
            .await;
            self.link(id, &attachment).await;
            self.add_attachment(&voice_attachment, &format!("cd/{id}.ogg"), None)
                .await;
            self.link(id, &voice_attachment).await;
            self.exec(
                "INSERT INTO voice_meta (memory_id, attachment_id, sample_rate, source)
                 VALUES ($1, $2, 48000, 'microphone')",
                &[id, &voice_attachment],
            )
            .await;

            add_tag(&self.pool, id, "keep-me").await;
            create_space_with(&self.pool, &format!("space-{id}"), id).await;
            self.exec(
                "INSERT INTO space_memory_layouts (space_id, memory_id) VALUES ($1, $2)",
                &[&format!("space-{id}"), id],
            )
            .await;

            insert_embedding(&self.pool, id, MODEL, &[1.0, 0.0, 0.0]).await;
            self.vectors
                .upsert(MODEL, Modality::Image, id, &[1.0, 0.0, 0.0])
                .unwrap();
            let signal_id: String = sqlx::query_scalar(
                "SELECT id FROM memory_signals WHERE memory_id = $1 AND signal_type = 'embedding'",
            )
            .bind(id)
            .fetch_one(&self.pool)
            .await
            .unwrap();
            self.exec(
                "INSERT INTO memory_tags (memory_id, tag_name, tag_key, added_by) VALUES ($1, 'auto', 'auto', 'auto')",
                &[id],
            )
            .await;
            self.exec(
                "INSERT INTO memory_removed_tags (memory_id, tag_key) VALUES ($1, 'sunset')",
                &[id],
            )
            .await;
            self.exec(
                "INSERT INTO memory_colors (memory_id, signal_id, lab_l, lab_a, lab_b, weight, hex_color)
                 VALUES ($1, $2, 1, 2, 3, 0.5, '#ffffff')",
                &[id, &signal_id],
            )
            .await;

            self.exec(
                "INSERT INTO counter_meta (memory_id, kind, start_date) VALUES ($1, 'increase_auto', '2026-01-01')",
                &[id],
            )
            .await;
            self.exec(
                "INSERT INTO counter_entries (memory_id, entry_date, increment_count) VALUES ($1, '2026-01-02', 1)",
                &[id],
            )
            .await;
            self.exec("INSERT INTO todo_meta (memory_id) VALUES ($1)", &[id])
                .await;
            self.exec(
                "INSERT INTO memory_task_items (id, memory_id, position, text) VALUES ($2, $1, 0, 'task')",
                &[id, &format!("task-{id}")],
            )
            .await;
            self.seed_schedule(id).await;

            insert_memory(&self.pool, &format!("peer-{id}"), None, None).await;
            self.exec(
                "INSERT INTO memory_links (source_memory_id, target_memory_id) VALUES ($1, $2)",
                &[id, &format!("peer-{id}")],
            )
            .await;
            self.exec(
                "INSERT INTO enrichment_jobs (memory_id, job_type) VALUES ($1, 'caption')",
                &[id],
            )
            .await;
            self.exec(
                "INSERT INTO sync_pending_references
                   (memory_id, version_id, missing_memories_json, missing_spaces_json)
                 VALUES ($1, 'ffffffffffffffffffffffffffffffff', '[]', '[]')",
                &[id],
            )
            .await;
        }

        async fn seed_schedule(&self, memory_id: &str) {
            let schedule = format!("schedule-{memory_id}");
            self.exec(
                "INSERT INTO memory_schedules (id, memory_id, kind, mode, once_at, channel)
                 VALUES ($1, $2, 'reminder', 'once', 1, 'reminders')",
                &[&schedule, memory_id],
            )
            .await;
            self.exec(
                "INSERT INTO schedule_days (schedule_id, weekday) VALUES ($1, 1)",
                &[&schedule],
            )
            .await;
            self.exec(
                "INSERT INTO schedule_targets (schedule_id, target_scope) VALUES ($1, 'memory')",
                &[&schedule],
            )
            .await;
            self.exec(
                "INSERT INTO schedule_occurrences (schedule_id, memory_id, kind, fire_at)
                 VALUES ($1, $2, 'reminder', 1)",
                &[&schedule, memory_id],
            )
            .await;
        }

        async fn assert_no_trace_of(&self, memory_id: &str) {
            let violations = sqlx::query("PRAGMA foreign_key_check")
                .fetch_all(&self.pool)
                .await
                .unwrap();
            assert!(violations.is_empty(), "foreign key violations remain");

            let columns: Vec<(String, String)> = sqlx::query_as(
                "SELECT m.name, p.name FROM sqlite_master m, pragma_table_info(m.name) p
                 WHERE m.type = 'table'
                   AND p.name IN ('memory_id', 'source_memory_id', 'target_memory_id')",
            )
            .fetch_all(&self.pool)
            .await
            .unwrap();
            assert!(
                columns.len() > 20,
                "schema scan found {} columns",
                columns.len()
            );
            for (table, column) in columns {
                let remaining = self
                    .count(
                        &format!("SELECT COUNT(*) FROM \"{table}\" WHERE \"{column}\" = $1"),
                        &[memory_id],
                    )
                    .await;
                assert_eq!(
                    remaining, 0,
                    "{table}.{column} still has rows for {memory_id}"
                );
            }
            assert!(!self.memory_exists(memory_id).await);
            assert_eq!(
                self.count(
                    "SELECT COUNT(*) FROM sync_pending_references WHERE memory_id = $1",
                    &[memory_id]
                )
                .await,
                0
            );
        }
    }

    fn ids(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[tokio::test]
    async fn permanent_delete_leaves_no_trace_of_the_memory() {
        let f = Fixture::new().await;
        f.seed_full_memory("m1").await;
        f.seed_full_memory("m2").await;
        f.trash("m1", T0).await;

        let report = delete_permanently(&f.env(), Selection::Ids(&ids(&["m1"])))
            .await
            .unwrap();

        assert_eq!(report.memories, 1);
        assert_eq!(report.attachments, 2);
        assert_eq!(report.files, 3);
        f.assert_no_trace_of("m1").await;
        assert_eq!(
            f.count("SELECT COUNT(*) FROM attachments WHERE id LIKE '%m1'", &[])
                .await,
            0
        );
        for relpath in ["ab/m1.png", "ab/m1_thumb.webp", "cd/m1.ogg"] {
            assert!(!f.file_exists(relpath), "{relpath} was left behind");
        }
        assert!(f
            .vectors
            .search(MODEL, &[1.0, 0.0, 0.0], 10)
            .unwrap()
            .iter()
            .all(|hit| hit.memory_id != "m1"));
    }

    #[tokio::test]
    async fn permanent_delete_keeps_everything_that_belongs_to_other_memories() {
        let f = Fixture::new().await;
        f.seed_full_memory("m1").await;
        f.seed_full_memory("m2").await;
        f.trash("m1", T0).await;

        delete_permanently(&f.env(), Selection::Ids(&ids(&["m1"])))
            .await
            .unwrap();

        assert!(f.memory_exists("m2").await);
        assert!(f.memory_exists("peer-m1").await);
        for table in [
            "memory_attachments",
            "memory_tags",
            "space_memories",
            "space_memory_layouts",
            "memory_signals",
            "memory_removed_tags",
            "memory_colors",
            "counter_meta",
            "counter_entries",
            "memory_task_items",
            "todo_meta",
            "memory_schedules",
            "schedule_occurrences",
            "voice_meta",
            "enrichment_jobs",
        ] {
            assert!(
                f.count(
                    &format!("SELECT COUNT(*) FROM {table} WHERE memory_id = 'm2'"),
                    &[]
                )
                .await
                    >= 1,
                "{table} lost the rows of m2"
            );
        }
        assert_eq!(
            f.count(
                "SELECT COUNT(*) FROM memory_attachments WHERE memory_id = 'm2'",
                &[]
            )
            .await,
            2
        );
        assert_eq!(
            f.count(
                "SELECT COUNT(*) FROM memory_tags WHERE memory_id = 'm2'",
                &[]
            )
            .await,
            2
        );
        assert_eq!(
            f.count(
                "SELECT COUNT(*) FROM sync_pending_references WHERE memory_id = 'm2'",
                &[]
            )
            .await,
            1
        );
        assert!(f.file_exists("ab/m2.png"));
        assert!(f.file_exists("ab/m2_thumb.webp"));
        assert!(f.file_exists("cd/m2.ogg"));
        assert_eq!(
            f.count(
                "SELECT COUNT(*) FROM attachment_thumbs WHERE attachment_id = 'att-m2'",
                &[]
            )
            .await,
            1
        );
    }

    #[tokio::test]
    async fn shared_attachment_survives_until_its_last_memory_is_deleted() {
        let f = Fixture::new().await;
        insert_memory(&f.pool, "trashed", None, None).await;
        insert_memory(&f.pool, "active", None, None).await;
        insert_memory(&f.pool, "also-trashed", None, None).await;
        f.add_attachment("shared", "aa/shared.png", Some("aa/shared_thumb.webp"))
            .await;
        for memory in ["trashed", "active", "also-trashed"] {
            f.link(memory, "shared").await;
        }
        f.trash("trashed", T0).await;
        f.trash("also-trashed", T0).await;

        delete_permanently(&f.env(), Selection::Ids(&ids(&["trashed"])))
            .await
            .unwrap();
        assert!(f.file_exists("aa/shared.png"));
        assert_eq!(
            f.count(
                "SELECT COUNT(*) FROM memory_attachments WHERE attachment_id = 'shared'",
                &[]
            )
            .await,
            2
        );

        delete_permanently(&f.env(), Selection::Ids(&ids(&["also-trashed"])))
            .await
            .unwrap();
        assert!(f.file_exists("aa/shared.png"));
        assert!(f.file_exists("aa/shared_thumb.webp"));

        f.trash("active", T0).await;
        let report = delete_permanently(&f.env(), Selection::AllTrashed)
            .await
            .unwrap();
        assert_eq!(report.attachments, 1);
        assert!(!f.file_exists("aa/shared.png"));
        assert!(!f.file_exists("aa/shared_thumb.webp"));
        assert!(!f.attachments.join("aa").exists());
    }

    #[tokio::test]
    async fn attachment_used_inline_by_another_note_or_as_a_space_cover_is_kept() {
        let f = Fixture::new().await;
        insert_memory(&f.pool, "trashed", None, None).await;
        let inline = r#"{"type":"doc","content":[{"type":"image","attrs":{"src":"attachment://inline-att"}}]}"#;
        insert_memory(&f.pool, "reader", None, Some(inline)).await;
        f.add_attachment("inline-att", "bb/inline.png", None).await;
        f.add_attachment("cover-att", "bb/cover.png", None).await;
        f.link("trashed", "inline-att").await;
        f.link("trashed", "cover-att").await;
        f.exec("INSERT INTO spaces (id, name, slug, image_attachment_id) VALUES ('s', 's', 's', 'cover-att')", &[])
            .await;
        f.trash("trashed", T0).await;

        let report = delete_permanently(&f.env(), Selection::Ids(&ids(&["trashed"])))
            .await
            .unwrap();

        assert_eq!(report.memories, 1);
        assert_eq!(report.attachments, 0);
        assert!(f.file_exists("bb/inline.png"));
        assert!(f.file_exists("bb/cover.png"));
        assert_eq!(
            f.count(
                "SELECT image_attachment_id IS NOT NULL FROM spaces WHERE id = 's'",
                &[]
            )
            .await,
            1
        );
    }

    #[tokio::test]
    async fn permanent_delete_never_touches_a_memory_that_is_not_in_trash() {
        let f = Fixture::new().await;
        f.seed_full_memory("alive").await;
        f.seed_full_memory("gone").await;
        f.trash("gone", T0).await;

        let report = delete_permanently(&f.env(), Selection::Ids(&ids(&["alive", "gone"])))
            .await
            .unwrap();

        assert_eq!(report.memory_ids, ["gone"]);
        assert!(f.memory_exists("alive").await);
        assert!(f.file_exists("ab/alive.png"));
        let none = delete_permanently(&f.env(), Selection::Ids(&ids(&["alive"])))
            .await
            .unwrap();
        assert_eq!(none.memories, 0);
        assert!(f.memory_exists("alive").await);
    }

    #[tokio::test]
    async fn purge_deletes_only_memories_trashed_more_than_thirty_days_ago() {
        let f = Fixture::new().await;
        let clock = FakeClock::at(T0);
        for id in ["fresh", "edge", "stale", "active"] {
            insert_memory(&f.pool, id, None, None).await;
        }
        f.trash("fresh", T0 - 29 * DAY_MS).await;
        f.trash("edge", T0 - RETENTION_MS).await;
        f.trash("stale", T0 - RETENTION_MS - 1).await;

        let report = purge_expired(&f.env(), &clock).await.unwrap();

        assert_eq!(report.memory_ids, ["stale"]);
        assert!(f.memory_exists("fresh").await);
        assert!(f.memory_exists("edge").await);
        assert!(f.memory_exists("active").await);
        assert!(!f.memory_exists("stale").await);

        clock.advance_ms(DAY_MS);
        let report = purge_expired(&f.env(), &clock).await.unwrap();
        assert_eq!(report.memory_ids, ["edge"]);
        assert!(f.memory_exists("fresh").await);

        clock.advance_ms(1);
        let report = purge_expired(&f.env(), &clock).await.unwrap();
        assert_eq!(report.memory_ids, ["fresh"]);
        assert!(f.memory_exists("active").await);
    }

    #[tokio::test]
    async fn reimport_during_purge_preserves_the_new_original_and_thumbnail() {
        use crate::commands::ingest::store_import;
        use crate::storage_paths::{attachment_relpath, thumbnail_relpath};
        use crate::structs::IngestInput;
        use sha2::{Digest, Sha256};

        let f = Fixture::new().await;
        let bytes = include_bytes!("../fixtures/location/plain.png");
        let hash = hex::encode(Sha256::digest(bytes));
        let mime_type = "image/png";
        let input = IngestInput {
            bytes_base64: String::new(),
            original_name: Some("purge.png".into()),
            mime_type: mime_type.into(),
            create_memory: true,
            location_choice: None,
            space_id: None,
        };
        let import = || {
            store_import(
                &f.pool,
                &input,
                bytes,
                &f.attachments,
                &hash,
                bytes.len() as u64,
                None,
            )
        };
        let old = import().await.unwrap();
        let old_memory = old.memory_id.unwrap();
        f.trash(&old_memory, T0 - RETENTION_MS - 1).await;
        let (report, files) =
            commit_delete_batch(&f.pool, Selection::ExpiredBefore(T0 - RETENTION_MS))
                .await
                .unwrap();
        assert_eq!(report.memory_ids, [old_memory]);
        assert_eq!(report.attachments, 1);
        assert_eq!(files.len(), 2);

        let new = import().await.unwrap();
        assert_ne!(new.attachment_id, old.attachment_id);
        let original = f.attachments.join(attachment_relpath(&hash, mime_type));
        let thumbnail = f.attachments.join(thumbnail_relpath(&hash));
        let thumbnail_bytes = std::fs::read(&thumbnail).unwrap();

        let other_pool = open_pool(&f._dir.path().join("memories.db")).await;
        let writer = other_pool.begin_with("BEGIN IMMEDIATE").await.unwrap();
        let cleanup = remove_unreferenced_files(&f.pool, &f.attachments, &files);
        tokio::pin!(cleanup);
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(50), &mut cleanup)
                .await
                .is_err()
        );
        writer.commit().await.unwrap();
        let removed = cleanup.await.unwrap();

        assert_eq!(std::fs::read(original).unwrap(), bytes);
        assert_eq!(std::fs::read(thumbnail).unwrap(), thumbnail_bytes);
        assert_eq!(removed, 0);
        assert_eq!(
            f.count(
                "SELECT COUNT(*) FROM memory_attachments WHERE memory_id = $1 AND attachment_id = $2",
                &[&new.memory_id.unwrap(), &new.attachment_id],
            )
            .await,
            1
        );
    }

    #[tokio::test]
    async fn a_busy_cleanup_lock_keeps_the_committed_delete_successful() {
        let f = Fixture::new().await;
        f.seed_full_memory("old").await;
        f.trash("old", T0 - RETENTION_MS - 1).await;
        let (report, files) =
            commit_delete_batch(&f.pool, Selection::ExpiredBefore(T0 - RETENTION_MS))
                .await
                .unwrap();
        assert!(!files.is_empty());
        f.exec("PRAGMA busy_timeout = 10", &[]).await;

        let other_pool = open_pool(&f._dir.path().join("memories.db")).await;
        let writer = other_pool.begin_with("BEGIN IMMEDIATE").await.unwrap();
        let completed = finish_delete_batch(&f.env(), report.clone(), &files)
            .await
            .unwrap();
        writer.commit().await.unwrap();

        assert_eq!(completed, report);
        assert_eq!(completed.memory_ids, ["old"]);
        assert!(!f.memory_exists("old").await);
        assert!(files.iter().all(|file| f.file_exists(&file.relpath)));
    }

    #[tokio::test]
    async fn purging_a_file_removes_its_display_copies() {
        let f = Fixture::new().await;
        let clock = FakeClock::at(T0);
        f.seed_full_memory("old").await;
        let copy = crate::storage_paths::derived_relpath("att-old", 800, "jpg");
        let display = crate::storage_paths::display_relpath("att-old");
        f.write_file(&copy);
        f.write_file(&display);
        f.trash("old", T0 - 40 * DAY_MS).await;

        purge_expired(&f.env(), &clock).await.unwrap();

        assert!(!f.file_exists(&copy));
        assert!(!f.file_exists(&display));
    }

    #[tokio::test]
    async fn purge_is_idempotent() {
        let f = Fixture::new().await;
        let clock = FakeClock::at(T0);
        f.seed_full_memory("old").await;
        f.trash("old", T0 - 40 * DAY_MS).await;

        let first = purge_expired(&f.env(), &clock).await.unwrap();
        let second = purge_expired(&f.env(), &clock).await.unwrap();

        assert_eq!(first.memories, 1);
        assert_eq!(second, DeleteReport::default());
        f.assert_no_trace_of("old").await;
    }

    #[tokio::test]
    async fn purge_resumes_after_an_interruption_between_batches() {
        let f = Fixture::new().await;
        let clock = FakeClock::at(T0);
        let total = BATCH_SIZE * 2 + 20;
        for index in 0..total {
            let id = format!("old-{index}");
            insert_memory(&f.pool, &id, None, None).await;
            f.trash(&id, T0 - 45 * DAY_MS).await;
        }
        insert_memory(&f.pool, "recent", None, None).await;
        f.trash("recent", T0 - DAY_MS).await;

        let cutoff = clock.now_ms() - RETENTION_MS;
        let first_batch = delete_batch(&f.env(), Selection::ExpiredBefore(cutoff))
            .await
            .unwrap();
        assert_eq!(first_batch.memories, BATCH_SIZE);
        assert_eq!(
            f.count(
                "SELECT COUNT(*) FROM memories WHERE deleted_at < $1",
                &[&cutoff.to_string()]
            )
            .await,
            (total - BATCH_SIZE) as i64
        );

        let resumed = purge_expired(&f.env(), &clock).await.unwrap();

        assert_eq!(resumed.memories, total - BATCH_SIZE);
        assert_eq!(f.count("SELECT COUNT(*) FROM memories", &[]).await, 1);
        assert!(f.memory_exists("recent").await);
    }

    #[tokio::test]
    async fn a_failure_in_the_middle_of_a_batch_rolls_everything_back() {
        let f = Fixture::new().await;
        let clock = FakeClock::at(T0);
        f.seed_full_memory("old").await;
        f.trash("old", T0 - 40 * DAY_MS).await;
        f.exec(
            "CREATE TRIGGER fail_attachment_delete BEFORE DELETE ON attachments
             BEGIN SELECT RAISE(ABORT, 'disk on fire'); END",
            &[],
        )
        .await;

        let error = purge_expired(&f.env(), &clock).await.unwrap_err();

        assert!(error.contains("disk on fire"), "{error}");
        assert!(f.memory_exists("old").await);
        assert_eq!(f.deleted_at("old").await, Some(T0 - 40 * DAY_MS));
        for relpath in ["ab/old.png", "ab/old_thumb.webp", "cd/old.ogg"] {
            assert!(f.file_exists(relpath));
        }
        assert_eq!(
            f.count(
                "SELECT COUNT(*) FROM memory_tags WHERE memory_id = 'old'",
                &[]
            )
            .await,
            2
        );

        f.exec("DROP TRIGGER fail_attachment_delete", &[]).await;
        let report = purge_expired(&f.env(), &clock).await.unwrap();
        assert_eq!(report.memories, 1);
        f.assert_no_trace_of("old").await;
    }

    #[tokio::test]
    async fn empty_trash_deletes_every_trashed_memory_and_nothing_else() {
        let f = Fixture::new().await;
        f.seed_full_memory("a").await;
        f.seed_full_memory("b").await;
        f.seed_full_memory("keep").await;
        f.trash("a", T0).await;
        f.trash("b", T0 - DAY_MS).await;

        let report = delete_permanently(&f.env(), Selection::AllTrashed)
            .await
            .unwrap();

        assert_eq!(report.memories, 2);
        f.assert_no_trace_of("a").await;
        f.assert_no_trace_of("b").await;
        assert!(f.memory_exists("keep").await);
        assert!(f.file_exists("ab/keep.png"));
    }

    #[tokio::test]
    async fn permanent_delete_refuses_to_run_without_foreign_key_enforcement() {
        let f = Fixture::new().await;
        insert_memory(&f.pool, "m", None, None).await;
        f.trash("m", T0).await;
        f.exec("PRAGMA foreign_keys = OFF", &[]).await;

        let error = delete_permanently(&f.env(), Selection::AllTrashed)
            .await
            .unwrap_err();

        assert!(error.contains("foreign key"), "{error}");
        assert!(f.memory_exists("m").await);
    }

    #[tokio::test]
    async fn files_outside_the_attachments_directory_are_never_removed() {
        let f = Fixture::new().await;
        let outside = f._dir.path().join("precious.txt");
        std::fs::write(&outside, b"keep").unwrap();
        insert_memory(&f.pool, "m", None, None).await;
        f.add_attachment("evil", "../precious.txt", None).await;
        f.link("m", "evil").await;
        f.trash("m", T0).await;

        delete_permanently(&f.env(), Selection::AllTrashed)
            .await
            .unwrap();

        assert!(outside.exists());
    }

    #[tokio::test]
    async fn trashing_keeps_the_first_deletion_time() {
        let f = Fixture::new().await;
        insert_memory(&f.pool, "m", None, None).await;

        assert_eq!(trash_memories(&f.pool, &ids(&["m"]), T0).await.unwrap(), 1);
        assert_eq!(
            trash_memories(&f.pool, &ids(&["m", "nope"]), T0 + 5)
                .await
                .unwrap(),
            0
        );

        assert_eq!(f.deleted_at("m").await, Some(T0));
        assert_eq!(trash_count(&f.pool).await.unwrap(), 1);
    }

    #[tokio::test]
    async fn restore_brings_back_tags_spaces_attachments_and_tasks() {
        let f = Fixture::new().await;
        f.seed_full_memory("m").await;
        trash_memories(&f.pool, &ids(&["m"]), T0).await.unwrap();

        let report = restore_memories(&f.pool, &f.vectors, &ids(&["m", "unknown"]), T0 + DAY_MS)
            .await
            .unwrap();

        assert_eq!(report.restored, ["m"]);
        assert_eq!(f.deleted_at("m").await, None);
        assert_eq!(trash_count(&f.pool).await.unwrap(), 0);
        assert_eq!(
            f.count(
                "SELECT COUNT(*) FROM memory_tags WHERE memory_id = 'm'",
                &[]
            )
            .await,
            2
        );
        assert_eq!(
            f.count(
                "SELECT COUNT(*) FROM space_memories WHERE memory_id = 'm'",
                &[]
            )
            .await,
            1
        );
        assert_eq!(
            f.count(
                "SELECT COUNT(*) FROM memory_attachments WHERE memory_id = 'm'",
                &[]
            )
            .await,
            2
        );
        assert_eq!(
            f.count("SELECT COUNT(*) FROM memory_task_items WHERE memory_id = 'm' AND deleted_at IS NULL", &[])
                .await,
            1
        );
        assert!(f.file_exists("ab/m.png"));
    }

    #[tokio::test]
    async fn restoring_after_its_space_was_deleted_brings_the_memory_back_without_the_space() {
        let f = Fixture::new().await;
        f.seed_full_memory("m").await;
        trash_memories(&f.pool, &ids(&["m"]), T0).await.unwrap();
        f.exec("DELETE FROM spaces WHERE id = 'space-m'", &[]).await;

        let report = restore_memories(&f.pool, &f.vectors, &ids(&["m"]), T0 + DAY_MS)
            .await
            .unwrap();

        assert_eq!(report.restored, ["m"]);
        assert_eq!(f.deleted_at("m").await, None);
        assert_eq!(
            f.count(
                "SELECT COUNT(*) FROM space_memories WHERE memory_id = 'm'",
                &[]
            )
            .await,
            0
        );
        assert_eq!(
            f.count(
                "SELECT COUNT(*) FROM memory_tags WHERE memory_id = 'm'",
                &[]
            )
            .await,
            2
        );
        assert_eq!(
            f.count(
                "SELECT COUNT(*) FROM memory_attachments WHERE memory_id = 'm'",
                &[]
            )
            .await,
            2
        );
    }

    #[tokio::test]
    async fn restore_reschedules_future_reminders_and_cancels_those_missed_in_trash() {
        let f = Fixture::new().await;
        insert_memory(&f.pool, "m", None, None).await;
        f.seed_schedule("m").await;
        let schedule = "schedule-m";
        for (id, fire_at) in [("missed", T0 + DAY_MS), ("upcoming", T0 + 20 * DAY_MS)] {
            f.exec(
                "INSERT INTO schedule_occurrences (id, schedule_id, memory_id, kind, fire_at)
                 VALUES ($1, $2, 'm', 'reminder', $3)",
                &[id, schedule, &fire_at.to_string()],
            )
            .await;
        }
        f.exec("DELETE FROM schedule_occurrences WHERE fire_at = 1", &[])
            .await;
        trash_memories(&f.pool, &ids(&["m"]), T0).await.unwrap();

        let report = restore_memories(&f.pool, &f.vectors, &ids(&["m"]), T0 + 10 * DAY_MS)
            .await
            .unwrap();

        assert_eq!(report.missed_reminders, 1);
        assert_eq!(f.occurrence_status("missed").await, "cancelled");
        assert_eq!(f.occurrence_status("upcoming").await, "pending");
    }

    #[tokio::test]
    async fn trashed_memories_neither_top_up_nor_fire_reminders() {
        use crate::scheduler::engine::SchedulerEngine;

        let f = Fixture::new().await;
        insert_memory(&f.pool, "m", None, None).await;
        f.seed_schedule("m").await;
        f.exec("UPDATE schedule_occurrences SET fire_at = 5", &[])
            .await;
        f.exec("UPDATE memory_schedules SET horizon_until = 0", &[])
            .await;
        trash_memories(&f.pool, &ids(&["m"]), T0).await.unwrap();

        assert!(SchedulerEngine::load_due_occurrences(&f.pool, T0)
            .await
            .unwrap()
            .is_empty());
        SchedulerEngine::top_up_occurrences(&f.pool).await.unwrap();
        assert_eq!(
            f.count(
                "SELECT horizon_until FROM memory_schedules WHERE memory_id = 'm'",
                &[]
            )
            .await,
            0
        );

        restore_memories(&f.pool, &f.vectors, &ids(&["m"]), 1)
            .await
            .unwrap();
        assert_eq!(
            SchedulerEngine::load_due_occurrences(&f.pool, T0)
                .await
                .unwrap()
                .len(),
            1
        );
        SchedulerEngine::top_up_occurrences(&f.pool).await.unwrap();
        assert!(
            f.count(
                "SELECT horizon_until FROM memory_schedules WHERE memory_id = 'm'",
                &[]
            )
            .await
                > 0
        );
    }

    #[tokio::test]
    async fn trashed_memories_leave_search_and_come_back_on_restore() {
        let f = Fixture::new().await;
        insert_memory(&f.pool, "m", Some("Lighthouse keeper"), None).await;
        insert_embedding(&f.pool, "m", MODEL, &[1.0, 0.0, 0.0]).await;
        f.vectors
            .upsert(MODEL, Modality::Image, "m", &[1.0, 0.0, 0.0])
            .unwrap();
        let found = |term: &'static str| {
            let pool = f.pool.clone();
            let vectors = &f.vectors;
            async move {
                let semantic = SemanticQuery {
                    model_key: MODEL,
                    embedding: &[1.0, 0.0, 0.0],
                };
                search_memories(
                    &pool,
                    vectors,
                    &[Block::word(term)],
                    Some(semantic),
                    None,
                    None,
                )
                .await
                .unwrap()
                .memories
                .into_iter()
                .map(|hit| hit.id)
                .collect::<Vec<_>>()
            }
        };
        assert_eq!(found("lighthouse").await, ["m"]);

        trash_memories(&f.pool, &ids(&["m"]), T0).await.unwrap();
        f.vectors.remove_memory("m").unwrap();
        assert!(found("lighthouse").await.is_empty());
        assert!(f
            .vectors
            .search(MODEL, &[1.0, 0.0, 0.0], 5)
            .unwrap()
            .is_empty());

        restore_memories(&f.pool, &f.vectors, &ids(&["m"]), T0 + 1)
            .await
            .unwrap();
        assert_eq!(found("lighthouse").await, ["m"]);
        let hits = f.vectors.search(MODEL, &[1.0, 0.0, 0.0], 5).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].memory_id, "m");
    }
}
