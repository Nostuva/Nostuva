use sha2::{Digest, Sha256};
use sqlx::SqlitePool;
use tempfile::TempDir;

use crate::aggregate::{
    apply_memory_aggregate, apply_space_descriptor, apply_tag_descriptor, read_memory_aggregate,
    read_space_descriptor, read_tag_descriptor, ApplyReport, MemoryAggregateV1,
};
use crate::testing;

pub const MEMORY_IDS: [&str; 10] = [
    "note-1",
    "link-1",
    "image-1",
    "video-1",
    "file-1",
    "voice-1",
    "counter-1",
    "counter-2",
    "todo-1",
    "trashed-1",
];

pub const SPACE_ID: &str = "space-open";
pub const TAG_NAME: &str = "book";

pub fn hash_of(label: &str) -> String {
    hex::encode(Sha256::digest(label.as_bytes()))
}

pub struct Library {
    _work: TempDir,
    pub pool: SqlitePool,
}

impl Library {
    pub async fn empty() -> Self {
        let work = tempfile::tempdir().unwrap();
        let pool = testing::migrated_pool(&work.path().join("library.db")).await;
        Self { _work: work, pool }
    }

    pub async fn full() -> Self {
        let library = Self::empty().await;
        library.add_space_and_tag().await;
        library.add_note().await;
        library.add_link().await;
        library.add_image().await;
        library.add_video_and_file().await;
        library.add_voice().await;
        library.add_counter().await;
        library.add_todo().await;
        library.add_trashed().await;
        library.add_links().await;
        library.exec(&format!("INSERT INTO space_memory_removals(space_id, memory_id, removed_at) VALUES ('{SPACE_ID}', 'trashed-1', 1700000007000)")).await;
        library
    }

    pub async fn exec(&self, sql: &str) {
        sqlx::query(sql)
            .execute(&self.pool)
            .await
            .unwrap_or_else(|error| panic!("{error}: {sql}"));
    }

    pub async fn read(&self, id: &str) -> Option<MemoryAggregateV1> {
        let mut conn = self.pool.acquire().await.unwrap();
        read_memory_aggregate(&mut conn, id).await.unwrap()
    }

    pub async fn apply(&self, aggregate: &MemoryAggregateV1) -> ApplyReport {
        let mut tx = self.pool.begin().await.unwrap();
        let report = apply_memory_aggregate(&mut tx, aggregate).await.unwrap();
        tx.commit().await.unwrap();
        report
    }

    pub async fn copy_descriptors_to(&self, target: &Library) {
        let mut source = self.pool.acquire().await.unwrap();
        let space = read_space_descriptor(&mut source, SPACE_ID)
            .await
            .unwrap()
            .unwrap();
        let tag = read_tag_descriptor(&mut source, TAG_NAME)
            .await
            .unwrap()
            .unwrap();
        drop(source);
        let mut tx = target.pool.begin().await.unwrap();
        apply_space_descriptor(&mut tx, &space).await.unwrap();
        apply_tag_descriptor(&mut tx, &tag).await.unwrap();
        tx.commit().await.unwrap();
    }

    pub async fn copy_all_memories_to(&self, target: &Library) {
        for pass in 0..2 {
            for id in MEMORY_IDS {
                let aggregate = self.read(id).await.unwrap();
                let report = target.apply(&aggregate).await;
                if pass == 1 {
                    assert!(report.unresolved_link_targets.is_empty(), "{id}");
                    assert!(report.unresolved_space_ids.is_empty(), "{id}");
                }
            }
        }
    }

    async fn add_attachment(&self, id: &str, label: &str, mime: &str, name: Option<&str>) {
        let hash = hash_of(label);
        let relpath = crate::storage_paths::attachment_relpath(&hash, mime);
        let name = name.map_or("NULL".to_string(), |name| format!("'{name}'"));
        self.exec(&format!(
            "INSERT INTO attachments (id, content_hash, mime_type, byte_size, width, height,
                                      original_name, storage_relpath, created_at)
             VALUES ('{id}', '{hash}', '{mime}', 2048, 640, 480, {name}, '{relpath}', 1700000000123)"
        ))
        .await;
    }

    async fn add_thumbnail(&self, attachment_id: &str, label: &str) {
        let relpath = crate::storage_paths::thumbnail_relpath(&hash_of(label));
        self.exec(&format!(
            "INSERT INTO attachment_thumbs (attachment_id, mime_type, byte_size, width, height,
                                            storage_relpath)
             VALUES ('{attachment_id}', 'image/webp', 512, 200, 150, '{relpath}')"
        ))
        .await;
    }

    async fn add_memory(&self, id: &str, kind: &str) {
        self.exec(&format!(
            "INSERT INTO memories (id, type, title, body, description, source_url, source_kind,
                                   payload_json, is_pinned, created_at, updated_at, date_at,
                                   date_source)
             VALUES ('{id}', '{kind}', 'Title of {id}', 'Body of {id} with ünïcode and \"quotes\"',
                     'Description of {id}', NULL, NULL, NULL, 0, 1700000000000, 1700000005000,
                     1690000000000, 'hand')"
        ))
        .await;
    }

    async fn link_attachment(&self, memory_id: &str, attachment_id: &str, position: i64) {
        self.exec(&format!(
            "INSERT INTO memory_attachments (memory_id, attachment_id, position, created_at)
             VALUES ('{memory_id}', '{attachment_id}', {position}, 1700000001000)"
        ))
        .await;
    }

    async fn add_space_and_tag(&self) {
        self.add_attachment("att-space", "space image", "image/png", Some("cover.png"))
            .await;
        self.add_thumbnail("att-space", "space image").await;
        self.exec(&format!(
            "INSERT INTO spaces (id, name, slug, query_string, icon, image_attachment_id,
                                 created_at, updated_at, backdrop)
             VALUES ('{SPACE_ID}', 'Reading', 'reading', 'tag:book', 'book', 'att-space',
                     1699999000000, 1699999500000, 'coast')"
        ))
        .await;
        self.exec(&format!(
            "INSERT INTO space_locked_tags (space_id, tag_name, tag_key) VALUES ('{SPACE_ID}', '{TAG_NAME}', '{TAG_NAME}')"
        ))
        .await;
        self.exec(&format!(
            "INSERT OR REPLACE INTO tag_meta (tag_name, color, icon, system_behavior, tag_key)
             VALUES ('{TAG_NAME}', '#aa5500', 'bookmark', NULL, '{TAG_NAME}')"
        ))
        .await;
    }

    async fn add_note(&self) {
        self.add_memory("note-1", "note").await;
        self.exec("UPDATE memories SET is_pinned = 1 WHERE id = 'note-1'")
            .await;
        self.exec(
            "INSERT INTO memory_tags (memory_id, tag_name, tag_key, added_by) VALUES
               ('note-1', 'book', 'book', 'user'), ('note-1', 'ideas', 'ideas', 'user')",
        )
        .await;
        self.exec(
            "INSERT INTO memory_removed_tags (memory_id, tag_key, removed_at)
             VALUES ('note-1', 'sunset', 1700000007000)",
        )
        .await;
        self.exec(&format!(
            "INSERT INTO space_memories (space_id, memory_id, position, added_at)
             VALUES ('{SPACE_ID}', 'note-1', 3, 1700000002000)"
        ))
        .await;
        self.exec(&format!(
            "INSERT INTO space_memory_layouts (space_id, memory_id, x, y, is_pinned, updated_at)
             VALUES ('{SPACE_ID}', 'note-1', 12.5, -40.25, 1, 1700000003000)"
        ))
        .await;
        self.add_signals("note-1").await;
    }

    async fn add_links(&self) {
        self.exec(
            "INSERT INTO memory_links (id, source_memory_id, target_memory_id, link_type, label,
                                       created_at, updated_at, deleted_at) VALUES
               ('link-a', 'note-1', 'link-1', 'related', 'see also', 1700000004000, 1700000004500, NULL),
               ('link-b', 'note-1', 'image-1', 'cites', NULL, 1700000004000, 1700000004600, 1700000009000),
               ('link-c', 'image-1', 'note-1', 'related', 'back', 1700000004000, 1700000004700, NULL)",
        )
        .await;
    }

    async fn add_signals(&self, memory_id: &str) {
        self.exec(&format!(
            "INSERT INTO memory_signals (id, memory_id, signal_type, producer, confidence,
                                         data_json, version, model_id, dimension, created_at) VALUES
               ('sig-ocr', '{memory_id}', 'ocr', 'ocr-engine', 0.875, '{{\"text\":\"hello\"}}', 'v2', NULL, NULL, 1700000006000),
               ('sig-caption', '{memory_id}', 'caption', 'vlm', NULL, '{{\"text\":\"a cat\"}}', NULL, NULL, NULL, 1700000006100),
               ('sig-colors', '{memory_id}', 'color_palette', 'palette', 1.0, '{{}}', 'v1', NULL, NULL, 1700000006200),
               ('sig-embedding', '{memory_id}', 'embedding', 'model', NULL, '{{\"embedding\":[0.1,0.2],\"modality\":\"image\"}}', 'e1', 'model', 2, 1700000006300)"
        ))
        .await;
        self.exec(&format!(
            "INSERT INTO memory_tags (memory_id, tag_name, tag_key, added_by, confidence, source)
             VALUES ('{memory_id}', 'Cat', 'cat', 'auto', 0.5, 'vlm_object')"
        ))
        .await;
        self.exec(&format!(
            "INSERT INTO memory_colors (memory_id, signal_id, lab_l, lab_a, lab_b, weight, hex_color)
             VALUES ('{memory_id}', 'sig-colors', 50, -10, 20, 0.625, '#ffaa00'),
                    ('{memory_id}', 'sig-colors', 10, 0, 0, 0.375, NULL)"
        ))
        .await;
    }

    async fn add_link(&self) {
        self.add_memory("link-1", "link").await;
        self.exec(
            "UPDATE memories SET source_url = 'https://example.test/a?b=c', source_kind = 'web',
                                 payload_json = '{\"site\":\"example\",\"n\":[1,2,3]}'
             WHERE id = 'link-1'",
        )
        .await;
    }

    async fn add_image(&self) {
        self.add_memory("image-1", "image").await;
        self.add_attachment("att-image", "image bytes", "image/png", Some("photo.png"))
            .await;
        self.add_thumbnail("att-image", "image bytes").await;
        self.link_attachment("image-1", "att-image", 0).await;
    }

    async fn add_video_and_file(&self) {
        self.add_memory("video-1", "video").await;
        self.add_attachment("att-video", "video bytes", "video/mp4", None)
            .await;
        self.link_attachment("video-1", "att-video", 0).await;
        self.add_memory("file-1", "file").await;
        self.add_attachment(
            "att-file",
            "file bytes",
            "application/pdf",
            Some("paper.pdf"),
        )
        .await;
        self.link_attachment("file-1", "att-file", 0).await;
        self.add_attachment(
            "att-pdf-layer",
            "PDF annotation layer bytes",
            crate::pdf_annotations::LAYER_MIME,
            None,
        )
        .await;
        self.exec("INSERT INTO memory_pdf_annotations (memory_id, original_attachment_id, layer_attachment_id) VALUES ('file-1', 'att-file', 'att-pdf-layer')").await;
    }

    async fn add_voice(&self) {
        self.add_memory("voice-1", "voice").await;
        self.add_attachment("att-voice", "voice bytes", "audio/ogg", Some("take.ogg"))
            .await;
        self.link_attachment("voice-1", "att-voice", 0).await;
        self.exec(
            "INSERT INTO voice_meta (memory_id, attachment_id, duration_ms, sample_rate, channels,
                                     codec, source, transcript, transcript_status, created_at,
                                     updated_at, waveform)
             VALUES ('voice-1', 'att-voice', 5962, 48000, 1, 'opus', 'microphone', 'walk notes',
                     'done', 1700000007000, 1700000007100, '[4,50,100]')",
        )
        .await;
    }

    async fn add_counter(&self) {
        self.add_memory("counter-1", "counter").await;
        self.exec(
            "INSERT INTO counter_meta (memory_id, kind, start_date, target_date, total_count,
                                       days_count, current_streak, best_streak,
                                       last_increment_date, timezone, created_at, updated_at,
                                       text_color, glow_color, scene, continue_as_since)
             VALUES ('counter-1', 'increase_manual', '2026-01-01', '2026-12-31', 17, 3, 2, 5,
                     '2026-01-03', 'Europe/Paris', 1700000008000, 1700000008100, '#fff', '#0f0', 'street', 0)",
        )
        .await;
        self.add_memory("counter-2", "counter").await;
        self.exec(
            "INSERT INTO counter_meta (memory_id, kind, start_date, timezone, created_at,
                                       updated_at, continue_as_since, origin_kind,
                                       origin_start_date, origin_target_date, converted_at)
             VALUES ('counter-2', 'increase_auto', '2026-10-31', 'Pacific/Auckland',
                     1700000008500, 1700000008600, 1, 'decrease', '2026-10-12', '2026-10-31',
                     1700000008700)",
        )
        .await;
        self.exec(
            "INSERT INTO counter_entries (id, memory_id, entry_date, increment_count, note,
                                          created_at, updated_at) VALUES
               ('entry-1', 'counter-1', '2026-01-01', 5, 'first', 1700000008200, 1700000008210),
               ('entry-2', 'counter-1', '2026-01-02', 7, NULL, 1700000008300, 1700000008310),
               ('entry-3', 'counter-1', '2026-01-03', 5, 'third', 1700000008400, 1700000008410)",
        )
        .await;
    }

    async fn add_todo(&self) {
        self.add_memory("todo-1", "note").await;
        self.exec(
            "INSERT INTO todo_meta (memory_id, last_reset_at, created_at, updated_at)
             VALUES ('todo-1', 1700000010000, 1700000009000, 1700000009100)",
        )
        .await;
        self.exec(
            "INSERT INTO memory_task_items (id, memory_id, position, text, state, comment,
                                            deleted_at, last_transition_at, last_reset_at,
                                            created_at, updated_at, completed_count) VALUES
               ('task-a', 'todo-1', 0, 'Buy milk', 'pending', NULL, NULL, NULL, NULL, 1700000009200, 1700000009210, 0),
               ('task-b', 'todo-1', 1, 'Call mum', 'completed', 'done early', NULL, 1700000009300, 1700000009250, 1700000009220, 1700000009310, 2),
               ('task-c', 'todo-1', 2, 'Old', 'canceled', NULL, 1700000009400, 1700000009350, NULL, 1700000009230, 1700000009410, 0)",
        )
        .await;
        self.exec(
            "INSERT INTO memory_schedules (id, memory_id, kind, enabled, mode, once_at, freq,
                time_mode, hour, minute, day_section, timezone, content_mode, custom_title,
                custom_body, channel, action_set, horizon_until, created_at, updated_at,
                repeat_unit, repeat_interval, anchor_at, monthly_mode, nth_week, nth_weekday,
                end_mode, end_at, end_count, remind_before_minutes) VALUES
               ('sched-reset', 'todo-1', 'todo_reset', 1, 'recurring', NULL, 'weekly', 'exact', 8, 30,
                'morning', 'Europe/Paris', 'custom', 'Reset', 'Time to redo', 'local', '[\"done\"]',
                1800000000000, 1700000011000, 1700000011100, 'week', 2, 1700000000000, 'nth_weekday',
                2, 3, 'count', 1900000000000, 5, 15),
               ('sched-once', 'todo-1', 'reminder', 0, 'once', 1750000000000, NULL, NULL, NULL, NULL,
                NULL, NULL, 'auto', NULL, NULL, 'local', NULL, NULL, 1700000011200, 1700000011300,
                NULL, 1, NULL, NULL, NULL, NULL, 'never', NULL, NULL, NULL)",
        )
        .await;
        self.exec(
            "INSERT INTO schedule_days (id, schedule_id, weekday, month, monthday) VALUES
               ('day-1', 'sched-reset', 1, NULL, NULL), ('day-2', 'sched-reset', 4, NULL, NULL),
               ('day-3', 'sched-reset', NULL, 6, 15)",
        )
        .await;
        self.exec(
            "INSERT INTO schedule_targets (schedule_id, target_scope, task_item_id) VALUES
               ('sched-reset', 'memory', NULL), ('sched-reset', 'tasks', 'task-a')",
        )
        .await;
        self.exec(
            "INSERT INTO schedule_occurrences (id, schedule_id, memory_id, kind, fire_at, status,
                                               attempts, last_error, created_at) VALUES
               ('occ-fired', 'sched-reset', 'todo-1', 'todo_reset', 1700000012000, 'fired', 1, NULL, 1700000011500),
               ('occ-pending', 'sched-reset', 'todo-1', 'todo_reset', 4100000000000, 'pending', 2, 'boom', 1700000011600)",
        )
        .await;
        self.exec(
            "INSERT INTO todo_reset_events (id, memory_id, target_scope, source, schedule_id,
                                            occurrence_id, reset_at, comment, created_at, updated_at)
             VALUES ('reset-1', 'todo-1', 'tasks', 'scheduled', 'sched-reset', 'occ-fired',
                     1700000012000, 'weekly reset', 1700000012100, 1700000012200),
                    ('reset-2', 'todo-1', 'memory', 'manual', NULL, NULL, 1700000013000, NULL,
                     1700000013100, 1700000013200)",
        )
        .await;
        self.exec(
            "INSERT INTO todo_reset_event_tasks (event_id, task_item_id, memory_id, previous_state,
                                                 task_comment)
             VALUES ('reset-1', 'task-b', 'todo-1', 'completed', 'done early'),
                    ('reset-1', 'task-c', 'todo-1', 'canceled', NULL)",
        )
        .await;
    }

    async fn add_trashed(&self) {
        self.add_memory("trashed-1", "note").await;
        self.exec("UPDATE memories SET deleted_at = 1700000020000 WHERE id = 'trashed-1'")
            .await;
    }
}
