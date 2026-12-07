use std::fs;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::SqlitePool;

use super::super::{Dirs, ProtectRequest};
use crate::storage_paths::{attachment_relpath, thumbnail_relpath};
use crate::sync::versions::DeviceId;
use crate::testing;
use crate::vault::KdfParams;

pub const SENTINEL: &str = "SENTINEL-9f3a71c2";
const SEARCH_TERMS: [&[u8]; 2] = [b"sentinel", b"9f3a71c2"];
pub const VAULT_PASSWORD: &str = "synthetic vault password";
pub const PLAIN_SPACE_ID: &str = "SENTINEL-9f3a71c2-space";
pub const HEX_SPACE_ID: &str = "5ec7e75ace5ec7e75ace5ec7e75ace00";
pub const UNPROTECTED_TITLE: &str = "UNPROTECTED-title-keep";

pub fn s(label: &str) -> String {
    format!("{SENTINEL}-{label}")
}

pub fn cheap_kdf() -> KdfParams {
    KdfParams::new(19_456, 1, 1).unwrap()
}

pub struct World {
    pub root: PathBuf,
    pub pool: SqlitePool,
    pub dirs: Dirs,
}

impl World {
    pub async fn open(root: &Path) -> World {
        let dirs = Dirs {
            attachments: root.join("local/attachments"),
            opened_copies: Some(root.join("cache/opened-attachments")),
        };
        fs::create_dir_all(&dirs.attachments).unwrap();
        fs::create_dir_all(root.join("config")).unwrap();
        fs::create_dir_all(root.join("cache")).unwrap();
        let options = SqliteConnectOptions::new()
            .filename(root.join("config/memories.db"))
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal);
        let pool = SqlitePoolOptions::new()
            .max_connections(3)
            .connect_with(options)
            .await
            .unwrap();
        let migrated: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'spaces'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        if migrated == 0 {
            testing::apply_migrations(&pool).await;
        }
        World {
            root: root.to_path_buf(),
            pool,
            dirs,
        }
    }

    pub fn protect_request(&self, space_id: &str) -> ProtectRequest {
        ProtectRequest {
            space_id: space_id.to_string(),
            password: VAULT_PASSWORD.to_string(),
            device: DeviceId::parse("test-device-a").unwrap(),
            kdf: cheap_kdf(),
        }
    }

    pub async fn execute(&self, sql: &str) {
        sqlx::query(sql).execute(&self.pool).await.unwrap();
    }

    pub async fn count(&self, sql: &str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(&self.pool).await.unwrap()
    }

    pub fn attachment_file(&self, relpath: &str) -> PathBuf {
        self.dirs.attachments.join(relpath)
    }

    pub fn sentinel_hits(&self) -> Vec<String> {
        sentinel_hits_under(&self.root)
    }
}

pub fn sentinel_hits_under(root: &Path) -> Vec<String> {
    let mut hits = Vec::new();
    collect_hits(root, root, &mut hits);
    hits.sort();
    hits
}

fn collect_hits(root: &Path, dir: &Path, hits: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_hits(root, &path, hits);
        } else if let Ok(bytes) = fs::read(&path) {
            let count = occurrences(&bytes);
            if count > 0 {
                let relative = path.strip_prefix(root).unwrap_or(&path);
                hits.push(format!("{} x{count}", relative.display()));
            }
        }
    }
}

fn occurrences(bytes: &[u8]) -> usize {
    let folded = bytes.to_ascii_lowercase();
    SEARCH_TERMS
        .iter()
        .map(|term| {
            folded
                .windows(term.len())
                .filter(|window| window == term)
                .count()
        })
        .sum()
}

pub struct SeededFile {
    pub attachment_id: String,
    pub relpath: String,
    pub bytes: Vec<u8>,
    pub content_hash: String,
}

pub struct Seeded {
    pub files: Vec<SeededFile>,
    pub shared_attachment_id: String,
    pub kinds: Vec<(String, String)>,
}

impl World {
    async fn add_file(
        &self,
        index: u32,
        label: &str,
        mime: &str,
        with_thumbnail: bool,
    ) -> SeededFile {
        let attachment_id = format!("{index:032x}");
        let marker = if label.ends_with("shared") {
            "SHARED-WITH-UNPROTECTED"
        } else {
            SENTINEL
        };
        let repeats = if label.contains("video") { 6_000 } else { 40 };
        let bytes = format!("{marker}-{label}-file-bytes ")
            .repeat(repeats)
            .into_bytes();
        let content_hash = hex::encode(Sha256::digest(&bytes));
        let relpath = attachment_relpath(&content_hash, mime);
        write_file(&self.attachment_file(&relpath), &bytes);
        sqlx::query(
            "INSERT INTO attachments (id, content_hash, mime_type, byte_size, original_name, storage_relpath)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(&attachment_id)
        .bind(&content_hash)
        .bind(mime)
        .bind(bytes.len() as i64)
        .bind(format!("{marker}-{label}-name"))
        .bind(&relpath)
        .execute(&self.pool)
        .await
        .unwrap();
        if with_thumbnail {
            // Local caches of the same picture: a display copy and a display-sized copy.
            for cache in [
                crate::storage_paths::display_relpath(&content_hash),
                crate::storage_paths::derived_relpath(&content_hash, 800, "jpg"),
            ] {
                let cache_bytes = format!("{marker}-{label}-cache-bytes").into_bytes();
                write_file(&self.attachment_file(&cache), &cache_bytes);
            }
            let thumb_relpath = thumbnail_relpath(&content_hash);
            let thumb_bytes = format!("{SENTINEL}-{label}-thumbnail-bytes").into_bytes();
            write_file(&self.attachment_file(&thumb_relpath), &thumb_bytes);
            sqlx::query(
                "INSERT INTO attachment_thumbs (attachment_id, mime_type, byte_size, width, height, storage_relpath)
                 VALUES ($1, 'image/webp', $2, 8, 8, $3)",
            )
            .bind(&attachment_id)
            .bind(thumb_bytes.len() as i64)
            .bind(&thumb_relpath)
            .execute(&self.pool)
            .await
            .unwrap();
        }
        let opened = self
            .dirs
            .opened_copies
            .as_ref()
            .unwrap()
            .join(&attachment_id)
            .join("opened.bin");
        write_file(&opened, &bytes);
        SeededFile {
            attachment_id,
            relpath,
            bytes,
            content_hash,
        }
    }

    pub async fn seed_unprotected_neighbour(&self, shared: &SeededFile) {
        self.execute(&format!(
            "INSERT INTO memories (id, type, title, body) VALUES ('unprotected-1', 'note', '{UNPROTECTED_TITLE}', 'plain body')"
        ))
        .await;
        self.execute(
            "INSERT INTO memory_tags (memory_id, tag_name, tag_key) VALUES ('unprotected-1', 'common', 'common')",
        )
        .await;
        self.execute("INSERT OR REPLACE INTO tag_meta (tag_name, color, tag_key) VALUES ('common', '#abcdef', 'common')")
            .await;
        sqlx::query("INSERT INTO memory_attachments (memory_id, attachment_id) VALUES ('unprotected-1', $1)")
            .bind(&shared.attachment_id)
            .execute(&self.pool)
            .await
            .unwrap();
    }

    pub async fn seed_space(&self, space_id: &str, created_at: i64) -> Seeded {
        self.seed_space_with_inline_image_url(space_id, created_at, "attachment://")
            .await
    }

    pub async fn seed_space_with_inline_image_url(
        &self,
        space_id: &str,
        created_at: i64,
        image_url_prefix: &str,
    ) -> Seeded {
        self.seed_space_rows(space_id, created_at, false, image_url_prefix)
            .await
    }

    pub async fn seed_space_with_every_kind(&self, space_id: &str, created_at: i64) -> Seeded {
        self.seed_space_rows(space_id, created_at, true, "attachment://")
            .await
    }

    async fn seed_space_rows(
        &self,
        space_id: &str,
        created_at: i64,
        every_kind: bool,
        image_url_prefix: &str,
    ) -> Seeded {
        let prefix = if space_id == PLAIN_SPACE_ID { "" } else { "h" };
        let index_base = if prefix.is_empty() { 0x100 } else { 0x200 };
        let image = self
            .add_file(index_base + 1, &format!("{prefix}image"), "image/png", true)
            .await;
        let file_a = self
            .add_file(index_base + 2, &format!("{prefix}a"), "image/png", true)
            .await;
        let voice = self
            .add_file(
                index_base + 3,
                &format!("{prefix}voice"),
                "audio/ogg",
                false,
            )
            .await;
        let shared = self
            .add_file(
                index_base + 4,
                &format!("{prefix}shared"),
                "application/pdf",
                false,
            )
            .await;
        let inline = self
            .add_file(
                index_base + 5,
                &format!("{prefix}inline"),
                "image/png",
                false,
            )
            .await;
        self.seed_unprotected_neighbour(&shared).await;

        sqlx::query(
            "INSERT INTO spaces (id, name, slug, query_string, icon, image_attachment_id, created_at, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $7)",
        )
        .bind(space_id)
        .bind(s("space-name"))
        .bind(s("space-slug"))
        .bind(s("space-query"))
        .bind(s("space-icon"))
        .bind(&image.attachment_id)
        .bind(created_at)
        .execute(&self.pool)
        .await
        .unwrap();
        let locked_tag = s("locked-tag");
        sqlx::query(
            "INSERT INTO space_locked_tags (space_id, tag_name, tag_key) VALUES ($1, $2, lower($2))",
        )
        .bind(space_id)
        .bind(&locked_tag)
        .execute(&self.pool)
        .await
        .unwrap();
        for tag in [&locked_tag, &s("user-tag")] {
            sqlx::query(
                "INSERT OR REPLACE INTO tag_meta (tag_name, color, icon, tag_key) VALUES ($1, $2, $3, lower($1))",
            )
            .bind(tag)
            .bind(s("tag-color"))
            .bind(s("tag-icon"))
            .execute(&self.pool)
            .await
            .unwrap();
        }

        let body = serde_json::json!({
            "type": "doc",
            "content": [
                {"type": "text", "text": s("body")},
                {"type": "image", "attrs": {"src": format!("{image_url_prefix}{}", inline.attachment_id)}}
            ]
        })
        .to_string();
        let m1 = s("m1");
        let m2 = s("m2");
        let m3 = s("m3");
        let m4 = s("m4");
        let m5 = s("m5-trashed");
        let m6 = s("m6-tag-locked");
        sqlx::query(
            "INSERT INTO memories (id, type, title, body, description, source_url, source_kind, payload_json, is_pinned)
             VALUES ($1, 'note', $2, $3, $4, $5, $6, $7, 1)",
        )
        .bind(&m1)
        .bind(s("title"))
        .bind(&body)
        .bind(s("description"))
        .bind(s("source-url"))
        .bind(s("source-kind"))
        .bind(format!("{{\"k\":\"{}\"}}", s("payload")))
        .execute(&self.pool)
        .await
        .unwrap();
        for (id, kind, title) in [
            (&m2, "voice", s("voice-title")),
            (&m3, "todo", s("todo-title")),
            (&m4, "counter", s("counter-title")),
            (&m6, "note", s("tag-locked-title")),
        ] {
            sqlx::query("INSERT INTO memories (id, type, title, body) VALUES ($1, $2, $3, $4)")
                .bind(id)
                .bind(kind)
                .bind(title)
                .bind(s("other-body"))
                .execute(&self.pool)
                .await
                .unwrap();
        }
        sqlx::query("INSERT INTO memories (id, type, title, deleted_at) VALUES ($1, 'note', $2, 1790000000000)")
            .bind(&m5)
            .bind(s("trashed-title"))
            .execute(&self.pool)
            .await
            .unwrap();

        for (position, memory) in [&m1, &m2, &m3, &m4, &m5].into_iter().enumerate() {
            sqlx::query(
                "INSERT INTO space_memories (space_id, memory_id, position) VALUES ($1, $2, $3)",
            )
            .bind(space_id)
            .bind(memory)
            .bind(position as i64)
            .execute(&self.pool)
            .await
            .unwrap();
        }
        sqlx::query("INSERT INTO space_memory_layouts (space_id, memory_id, x, y) VALUES ($1, $2, 1.5, 2.5)")
            .bind(space_id)
            .bind(&m1)
            .execute(&self.pool)
            .await
            .unwrap();
        for tag in [s("user-tag"), locked_tag.clone()] {
            sqlx::query(
                "INSERT INTO memory_tags (memory_id, tag_name, tag_key) VALUES ($1, $2, lower($2))",
            )
            .bind(&m1)
            .bind(tag)
            .execute(&self.pool)
            .await
            .unwrap();
        }
        sqlx::query(
            "INSERT INTO memory_tags (memory_id, tag_name, tag_key) VALUES ($1, $2, lower($2))",
        )
        .bind(&m6)
        .bind(&locked_tag)
        .execute(&self.pool)
        .await
        .unwrap();
        for (position, file) in [&file_a, &shared].into_iter().enumerate() {
            sqlx::query("INSERT INTO memory_attachments (memory_id, attachment_id, position) VALUES ($1, $2, $3)")
                .bind(&m1)
                .bind(&file.attachment_id)
                .bind(position as i64)
                .execute(&self.pool)
                .await
                .unwrap();
        }
        self.seed_voice_memory(&m2, &voice).await;
        self.seed_todo_memory(&m3, &m1).await;
        self.seed_counter_memory(&m4).await;
        self.execute(&format!(
            "INSERT INTO enrichment_jobs (memory_id, job_type) VALUES ('{m1}', 'ocr')"
        ))
        .await;
        self.seed_sync_residue(&m1, space_id).await;

        let mut files = vec![
            image.clone_meta(),
            file_a.clone_meta(),
            voice.clone_meta(),
            shared.clone_meta(),
            inline.clone_meta(),
        ];
        let mut kinds = vec![
            ("note".to_string(), m1.clone()),
            ("voice".to_string(), m2.clone()),
            ("todo".to_string(), m3.clone()),
            ("counter".to_string(), m4.clone()),
        ];
        if every_kind {
            let extras = self.seed_every_kind(space_id, index_base + 6, prefix).await;
            for (kind, memory_id, file) in extras {
                kinds.push((kind, memory_id));
                files.extend(file);
            }
        }
        Seeded {
            files,
            shared_attachment_id: shared.attachment_id,
            kinds,
        }
    }

    async fn seed_every_kind(
        &self,
        space_id: &str,
        first_index: u32,
        prefix: &str,
    ) -> Vec<(String, String, Option<SeededFile>)> {
        let specs = [
            ("image", "image/png", true),
            ("video", "video/mp4", false),
            ("file", "application/pdf", false),
            ("link", "", false),
        ];
        let mut seeded = Vec::new();
        for (offset, (kind, mime, thumbnail)) in specs.into_iter().enumerate() {
            let memory_id = s(&format!("{prefix}kind-{kind}"));
            let url = (kind == "link").then(|| s("link-url"));
            sqlx::query(
                "INSERT INTO memories (id, type, title, description, source_url, source_kind, payload_json)
                 VALUES ($1, $2, $3, $4, $5, $6, $7)",
            )
            .bind(&memory_id)
            .bind(kind)
            .bind(s(&format!("{kind}-memory-title")))
            .bind(s(&format!("{kind}-memory-description")))
            .bind(&url)
            .bind(url.as_ref().map(|_| "web"))
            .bind(format!("{{\"k\":\"{}\"}}", s(&format!("{kind}-payload"))))
            .execute(&self.pool)
            .await
            .unwrap();
            sqlx::query(
                "INSERT INTO space_memories (space_id, memory_id, position) VALUES ($1, $2, $3)",
            )
            .bind(space_id)
            .bind(&memory_id)
            .bind(10 + offset as i64)
            .execute(&self.pool)
            .await
            .unwrap();
            let file = if mime.is_empty() {
                None
            } else {
                let file = self
                    .add_file(
                        first_index + offset as u32,
                        &format!("{prefix}x{kind}"),
                        mime,
                        thumbnail,
                    )
                    .await;
                sqlx::query(
                    "INSERT INTO memory_attachments (memory_id, attachment_id) VALUES ($1, $2)",
                )
                .bind(&memory_id)
                .bind(&file.attachment_id)
                .execute(&self.pool)
                .await
                .unwrap();
                Some(file)
            };
            seeded.push((kind.to_string(), memory_id, file));
        }
        seeded
    }

    async fn seed_voice_memory(&self, memory_id: &str, voice: &SeededFile) {
        sqlx::query("INSERT INTO memory_attachments (memory_id, attachment_id) VALUES ($1, $2)")
            .bind(memory_id)
            .bind(&voice.attachment_id)
            .execute(&self.pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO voice_meta (memory_id, attachment_id, duration_ms, sample_rate, channels, source, transcript, transcript_status, waveform)
             VALUES ($1, $2, 5000, 48000, 1, 'microphone', $3, 'done', $4)",
        )
        .bind(memory_id)
        .bind(&voice.attachment_id)
        .bind(s("transcript"))
        .bind(s("waveform"))
        .execute(&self.pool)
        .await
        .unwrap();
        let signal = s("signal-1");
        sqlx::query(
            "INSERT INTO memory_signals (id, memory_id, signal_type, producer, data_json) VALUES ($1, $2, 'ocr', 'test', $3)",
        )
        .bind(&signal)
        .bind(memory_id)
        .bind(format!("{{\"text\":\"{}\"}}", s("ocr-text")))
        .execute(&self.pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO memory_tags (memory_id, tag_name, tag_key, added_by) VALUES ($1, $2, lower($2), 'auto')",
        )
        .bind(memory_id)
        .bind(s("auto-tag"))
        .execute(&self.pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO memory_colors (memory_id, signal_id, lab_l, lab_a, lab_b, weight, hex_color) VALUES ($1, $2, 1, 2, 3, 0.5, $3)",
        )
        .bind(memory_id)
        .bind(&signal)
        .bind(s("hex-color"))
        .execute(&self.pool)
        .await
        .unwrap();
    }

    async fn seed_todo_memory(&self, memory_id: &str, link_target: &str) {
        self.execute(&format!(
            "INSERT INTO todo_meta (memory_id) VALUES ('{memory_id}')"
        ))
        .await;
        let task = s("task-1");
        sqlx::query("INSERT INTO memory_task_items (id, memory_id, position, text, comment, state) VALUES ($1, $2, 0, $3, $4, 'completed')")
            .bind(&task)
            .bind(memory_id)
            .bind(s("task-text"))
            .bind(s("task-comment"))
            .execute(&self.pool)
            .await
            .unwrap();
        let schedule = s("schedule-1");
        sqlx::query(
            "INSERT INTO memory_schedules (id, memory_id, kind, mode, once_at, content_mode, custom_title, custom_body, channel, action_set)
             VALUES ($1, $2, 'reminder', 'once', 1790000000000, 'custom', $3, $4, 'local', $5)",
        )
        .bind(&schedule)
        .bind(memory_id)
        .bind(s("custom-title"))
        .bind(s("custom-body"))
        .bind(format!("{{\"a\":\"{}\"}}", s("action")))
        .execute(&self.pool)
        .await
        .unwrap();
        sqlx::query("INSERT INTO schedule_targets (schedule_id, target_scope, task_item_id) VALUES ($1, 'tasks', $2)")
            .bind(&schedule)
            .bind(&task)
            .execute(&self.pool)
            .await
            .unwrap();
        let occurrence = s("occurrence-1");
        sqlx::query(
            "INSERT INTO schedule_occurrences (id, schedule_id, memory_id, kind, fire_at, status, last_error) VALUES ($1, $2, $3, 'reminder', 1790000000000, 'fired', $4)",
        )
        .bind(&occurrence)
        .bind(&schedule)
        .bind(memory_id)
        .bind(s("delivery-error"))
        .execute(&self.pool)
        .await
        .unwrap();
        let event = s("event-1");
        sqlx::query(
            "INSERT INTO todo_reset_events (id, memory_id, target_scope, source, schedule_id, occurrence_id, reset_at, comment)
             VALUES ($1, $2, 'tasks', 'scheduled', $3, $4, 1790000000001, $5)",
        )
        .bind(&event)
        .bind(memory_id)
        .bind(&schedule)
        .bind(&occurrence)
        .bind(s("reset-comment"))
        .execute(&self.pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO todo_reset_event_tasks (event_id, task_item_id, memory_id, previous_state, task_comment) VALUES ($1, $2, $3, 'completed', $4)",
        )
        .bind(&event)
        .bind(&task)
        .bind(memory_id)
        .bind(s("reset-task-comment"))
        .execute(&self.pool)
        .await
        .unwrap();
        sqlx::query("INSERT INTO memory_links (id, source_memory_id, target_memory_id, label) VALUES ($1, $2, $3, $4)")
            .bind(s("link-1"))
            .bind(memory_id)
            .bind(link_target)
            .bind(s("link-label"))
            .execute(&self.pool)
            .await
            .unwrap();
        self.execute(&format!(
            "INSERT INTO memory_links (id, source_memory_id, target_memory_id, label) VALUES ('external-link', 'unprotected-1', '{link_target}', 'points in')"
        ))
        .await;
    }

    async fn seed_counter_memory(&self, memory_id: &str) {
        self.execute(&format!(
            "INSERT INTO counter_meta (memory_id, kind, start_date) VALUES ('{memory_id}', 'increase_manual', '2026-01-01')"
        ))
        .await;
        sqlx::query("INSERT INTO counter_entries (memory_id, entry_date, increment_count, note) VALUES ($1, '2026-01-02', 3, $2)")
            .bind(memory_id)
            .bind(s("counter-note"))
            .execute(&self.pool)
            .await
            .unwrap();
    }

    async fn seed_sync_residue(&self, memory_id: &str, _space_id: &str) {
        let payload = s("version-payload").into_bytes();
        let version = "a".repeat(32);
        sqlx::query(
            "INSERT INTO sync_versions (version_id, resource_kind, resource_id, origin_device, dot, vector_json, tombstone, content_hash)
             VALUES ($1, 'memory', $2, 'dev', 1, '{\"dev\":1}', 0, $3)",
        )
        .bind(&version)
        .bind(memory_id)
        .bind("b".repeat(64))
        .execute(&self.pool)
        .await
        .unwrap();
        sqlx::query("INSERT INTO sync_version_payloads (version_id, payload) VALUES ($1, $2)")
            .bind(&version)
            .bind(&payload)
            .execute(&self.pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO sync_local_heads (resource_kind, resource_id, version_id) VALUES ('memory', $1, $2)")
            .bind(memory_id)
            .bind(&version)
            .execute(&self.pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO sync_pending_references
               (memory_id, version_id, missing_memories_json, missing_spaces_json)
             VALUES ($1, $2, $3, '[]')",
        )
        .bind(memory_id)
        .bind(&version)
        .bind(format!("[\"{}\"]", s("pending-reference")))
        .execute(&self.pool)
        .await
        .unwrap();
    }
}

impl SeededFile {
    pub fn clone_meta(&self) -> SeededFile {
        SeededFile {
            attachment_id: self.attachment_id.clone(),
            relpath: self.relpath.clone(),
            bytes: self.bytes.clone(),
            content_hash: self.content_hash.clone(),
        }
    }
}

fn write_file(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

pub struct Opened {
    pub memories: Vec<crate::vault::SealedMemory>,
    pub profile: crate::vault::SealedProfile,
    pub unlocked: crate::vault::UnlockedSpace,
}

pub async fn open_vault(world: &World, vault_space_hex: &str) -> Opened {
    use crate::vault::{blob_ids, get_blob, get_descriptor, open_memory, open_profile, SpaceId};
    let mut conn = world.pool.acquire().await.unwrap();
    let space_id = SpaceId::parse(vault_space_hex).unwrap();
    let descriptor = get_descriptor(&mut conn, space_id).await.unwrap().unwrap();
    let unlocked = descriptor.unlock(VAULT_PASSWORD).unwrap();
    let mut memories = Vec::new();
    let mut profile = None;
    for blob_id in blob_ids(&mut conn, space_id).await.unwrap() {
        let bytes = get_blob(&mut conn, blob_id).await.unwrap().unwrap();
        match open_memory(&unlocked, &bytes) {
            Ok(memory) => memories.push(memory),
            Err(_) => profile = Some(open_profile(&unlocked, &bytes).unwrap()),
        }
    }
    Opened {
        memories,
        profile: profile.expect("the vault holds a sealed profile"),
        unlocked,
    }
}

pub async fn only_vault_space(world: &World) -> String {
    sqlx::query_scalar("SELECT space_id FROM vault_spaces")
        .fetch_one(&world.pool)
        .await
        .unwrap()
}
