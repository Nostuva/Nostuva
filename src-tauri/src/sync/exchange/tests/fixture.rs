use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sha2::{Digest, Sha256};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use tempfile::TempDir;

use crate::aggregate::{read_memory_aggregate, Package};
use crate::storage_paths::{attachment_relpath, thumbnail_relpath};
use crate::sync::exchange::{
    pull, serve, FaultPoint, Faults, NoFaults, PeerIdentity, PullReport, SyncContext,
};
use crate::sync::protocol::{FrameIo, ProtocolError};
use crate::sync::versions::DeviceId;
use crate::testing::apply_migrations;

pub const IO_TIMEOUT: Duration = Duration::from_secs(10);

pub struct Peer {
    pub name: String,
    pub id: DeviceId,
    pub ctx: SyncContext,
    dir: TempDir,
}

async fn connect(path: &std::path::Path) -> SqlitePool {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .journal_mode(sqlx::sqlite::SqliteJournalMode::Wal);
    SqlitePoolOptions::new()
        .max_connections(4)
        .connect_with(options)
        .await
        .expect("open test database")
}

pub fn device(name: &str) -> DeviceId {
    DeviceId::parse(name).unwrap()
}

impl Peer {
    pub async fn new(name: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let pool = connect(&dir.path().join("library.db")).await;
        apply_migrations(&pool).await;
        let attachments = dir.path().join("attachments");
        std::fs::create_dir_all(&attachments).unwrap();
        let id = device(name);
        let ctx = SyncContext::new(pool, id.clone(), attachments).with_idle_timeout(IO_TIMEOUT);
        Self {
            name: name.to_string(),
            id,
            ctx,
            dir,
        }
    }

    pub fn pool(&self) -> &SqlitePool {
        &self.ctx.pool
    }

    pub fn attachments(&self) -> PathBuf {
        self.ctx.attachments.clone()
    }

    pub fn data_dir(&self) -> PathBuf {
        self.dir.path().to_path_buf()
    }

    pub fn with_faults(&mut self, faults: Arc<dyn Faults>) {
        self.ctx = self.ctx.clone().with_faults(faults);
    }

    pub fn without_faults(&mut self) {
        self.ctx = self.ctx.clone().with_faults(Arc::new(NoFaults));
    }

    pub async fn restart(&mut self) {
        self.ctx.pool.close().await;
        let pool = connect(&self.dir.path().join("library.db")).await;
        self.ctx.pool = pool;
    }

    pub async fn exec(&self, sql: &str) {
        sqlx::raw_sql(sql)
            .execute(self.pool())
            .await
            .unwrap_or_else(|e| panic!("{sql}: {e}"));
    }

    pub async fn count(&self, sql: &str) -> i64 {
        sqlx::query_scalar(sql)
            .fetch_one(self.pool())
            .await
            .unwrap()
    }

    pub async fn body(&self, id: &str) -> Option<String> {
        sqlx::query_scalar("SELECT body FROM memories WHERE id = $1")
            .bind(id)
            .fetch_optional(self.pool())
            .await
            .unwrap()
            .flatten()
    }

    pub async fn memory_ids(&self) -> Vec<String> {
        sqlx::query_scalar("SELECT id FROM memories ORDER BY id")
            .fetch_all(self.pool())
            .await
            .unwrap()
    }

    pub async fn aggregate_bytes(&self, id: &str) -> Option<Vec<u8>> {
        let mut conn = self.pool().acquire().await.unwrap();
        read_memory_aggregate(&mut conn, id)
            .await
            .unwrap()
            .map(|aggregate| aggregate.encode().unwrap())
    }

    pub async fn dirty_count(&self) -> i64 {
        self.count("SELECT COUNT(*) FROM sync_resource_versions WHERE is_dirty = 1")
            .await
    }

    pub async fn open_conflicts(&self) -> i64 {
        self.count("SELECT COUNT(*) FROM sync_conflicts WHERE status = 'open'")
            .await
    }

    pub async fn add_note(&self, id: &str, title: &str, body: &str) {
        sqlx::query(
            "INSERT INTO memories (id, type, title, body, created_at, updated_at, date_at)
             VALUES ($1, 'note', $2, $3, 1700000000000, 1700000000000, 1700000000000)",
        )
        .bind(id)
        .bind(title)
        .bind(body)
        .execute(self.pool())
        .await
        .unwrap();
    }

    pub async fn set_body(&self, id: &str, body: &str) {
        sqlx::query("UPDATE memories SET body = $2, updated_at = updated_at + 1 WHERE id = $1")
            .bind(id)
            .bind(body)
            .execute(self.pool())
            .await
            .unwrap();
    }

    pub async fn add_file(&self, memory_id: &str, bytes: &[u8], with_thumbnail: bool) -> String {
        let hash = hex::encode(Sha256::digest(bytes));
        let relpath = attachment_relpath(&hash, "image/png");
        write_file(&self.attachments().join(&relpath), bytes);
        let attachment_id = format!("att-{}", &hash[..8]);
        let known: Option<String> =
            sqlx::query_scalar("SELECT id FROM attachments WHERE content_hash = $1")
                .bind(&hash)
                .fetch_optional(self.pool())
                .await
                .unwrap();
        if known.is_none() {
            self.insert_attachment(&attachment_id, &hash, bytes.len(), &relpath, with_thumbnail)
                .await;
        }
        let attachment_id = known.unwrap_or(attachment_id);
        sqlx::query(
            "INSERT INTO memory_attachments (memory_id, attachment_id, position, created_at)
             VALUES ($1, $2, 0, 1700000000000)",
        )
        .bind(memory_id)
        .bind(&attachment_id)
        .execute(self.pool())
        .await
        .unwrap();
        hash
    }

    async fn insert_attachment(
        &self,
        attachment_id: &str,
        hash: &str,
        len: usize,
        relpath: &str,
        with_thumbnail: bool,
    ) {
        sqlx::query(
            "INSERT INTO attachments (id, content_hash, mime_type, byte_size, width, height,
                                      original_name, storage_relpath, created_at)
             VALUES ($1, $2, 'image/png', $3, 10, 10, 'pic.png', $4, 1700000000000)",
        )
        .bind(attachment_id)
        .bind(hash)
        .bind(len as i64)
        .bind(relpath)
        .execute(self.pool())
        .await
        .unwrap();
        if with_thumbnail {
            let thumb = b"thumbnail bytes".to_vec();
            let thumb_path = thumbnail_relpath(hash);
            write_file(&self.attachments().join(&thumb_path), &thumb);
            sqlx::query(
                "INSERT INTO attachment_thumbs (attachment_id, mime_type, byte_size, width, height, storage_relpath, content_sha256)
                 VALUES ($1, 'image/webp', $2, 4, 4, $3, $4)",
            )
            .bind(attachment_id)
            .bind(thumb.len() as i64)
            .bind(&thumb_path)
            .bind(crate::thumbnail_hash::of_bytes(&thumb))
            .execute(self.pool())
            .await
            .unwrap();
        }
    }

    pub fn file_bytes(&self, hash: &str) -> Option<Vec<u8>> {
        std::fs::read(
            self.attachments()
                .join(attachment_relpath(hash, "image/png")),
        )
        .ok()
    }

    pub async fn seed_library(&self, prefix: &str, count: usize) {
        self.exec(&format!(
            "INSERT INTO tag_meta (tag_name, color, icon, system_behavior, tag_key)
               VALUES ('{prefix}-tag', '#ff0000', NULL, NULL, '{prefix}-tag');
             INSERT INTO spaces (id, name, slug, query_string, created_at, updated_at)
               VALUES ('{prefix}-space', 'Space {prefix}', 'space-{prefix}', '', 1700000000000, 1700000000000);"
        ))
        .await;
        for index in 0..count {
            let id = format!("{prefix}-m{index}");
            self.add_note(&id, &format!("Title {id}"), &format!("Body of {id}"))
                .await;
            self.exec(&format!(
                "INSERT INTO memory_tags (memory_id, tag_name, added_by, tag_key) VALUES ('{id}', '{prefix}-tag', 'user', '{prefix}-tag');
                INSERT INTO memory_tags (memory_id, tag_name, added_by, tag_key, confidence, source)
                  VALUES ('{id}', 'Auto {prefix}', 'auto', 'auto {prefix}', 0.75, 'vlm_object');
                INSERT INTO memory_removed_tags (memory_id, tag_key, removed_at) VALUES ('{id}', 'gone {prefix}', 1700000000500);
                 INSERT INTO space_memories (space_id, memory_id, position, added_at)
                   VALUES ('{prefix}-space', '{id}', {index}, 1700000000000);"
            ))
            .await;
        }
        self.exec(&format!(
            "INSERT INTO todo_meta (memory_id, last_reset_at, created_at, updated_at)
               VALUES ('{prefix}-m0', 1700000010000, 1700000009000, 1700000009100);
             INSERT INTO memory_task_items (id, memory_id, position, text, state, comment,
                                            created_at, updated_at, completed_count)
               VALUES ('{prefix}-task', '{prefix}-m0', 0, 'Buy milk', 'pending', NULL,
                       1700000009200, 1700000009210, 0);
             INSERT INTO memory_links (id, source_memory_id, target_memory_id, link_type)
               VALUES ('{prefix}-link', '{prefix}-m0', '{prefix}-m1', 'related');"
        ))
        .await;
    }
}

fn write_file(path: &std::path::Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

pub async fn pull_between(puller: &Peer, provider: &Peer) -> Result<PullReport, ProtocolError> {
    pull_contexts(&puller.ctx, &provider.ctx).await
}

pub async fn pull_contexts(
    puller: &SyncContext,
    provider: &SyncContext,
) -> Result<PullReport, ProtocolError> {
    let (puller_end, provider_end) = tokio::io::duplex(256 * 1024);
    let (pull_read, pull_write) = tokio::io::split(puller_end);
    let (serve_read, serve_write) = tokio::io::split(provider_end);
    let provider_identity = PeerIdentity {
        device: provider.device.clone(),
    };
    let puller_identity = PeerIdentity {
        device: puller.device.clone(),
    };
    let pulling = async {
        let mut io = FrameIo::new(pull_read, pull_write, IO_TIMEOUT);
        pull(puller, &provider_identity, &mut io).await
    };
    let serving = async {
        let mut io = FrameIo::new(serve_read, serve_write, IO_TIMEOUT);
        serve(provider, &puller_identity, &mut io).await
    };
    let (pulled, served) = tokio::join!(pulling, serving);
    match (pulled, served) {
        (Ok(report), _) => Ok(report),
        (Err(ProtocolError::Io(message)), Err(provider)) => Err(ProtocolError::Local(format!(
            "{message}; the provider stopped with: {provider}"
        ))),
        (Err(error), _) => Err(error),
    }
}

pub async fn sync_both(a: &Peer, b: &Peer) -> (PullReport, PullReport) {
    let into_a = pull_between(a, b).await.expect("a pulls from b");
    let into_b = pull_between(b, a).await.expect("b pulls from a");
    (into_a, into_b)
}

pub async fn settle(a: &Peer, b: &Peer) {
    for _ in 0..3 {
        sync_both(a, b).await;
    }
}

#[derive(Default)]
pub struct FailAt {
    point: Mutex<Option<FaultPoint>>,
    fired: Mutex<bool>,
}

impl FailAt {
    pub fn arm(point: FaultPoint) -> Arc<Self> {
        Arc::new(Self {
            point: Mutex::new(Some(point)),
            fired: Mutex::new(false),
        })
    }

    pub fn fired(&self) -> bool {
        *self.fired.lock().unwrap()
    }
}

impl Faults for FailAt {
    fn reached(&self, point: FaultPoint) -> Result<(), ProtocolError> {
        let armed = self.point.lock().unwrap().clone();
        let hit = match (&armed, &point) {
            (
                Some(FaultPoint::ChunkReceived { total: wanted }),
                FaultPoint::ChunkReceived { total },
            ) => total >= wanted,
            (Some(wanted), seen) => wanted == seen,
            (None, _) => false,
        };
        if hit {
            *self.fired.lock().unwrap() = true;
            return Err(ProtocolError::Local("killed here".to_string()));
        }
        Ok(())
    }
}
