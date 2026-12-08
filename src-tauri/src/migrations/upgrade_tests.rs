use super::{sqlx_migrator, LATEST_VERSION, OLDEST_VERSION, REGISTRY};
use sqlx::SqlitePool;
use std::path::Path;

// Rows a person could have written with the baseline schema (version 1). The SQL is
// frozen with that schema: never edit it to fit a later one.
const VERSION_1_LIBRARY: &str = "
INSERT INTO app_meta (key, value) VALUES ('kept_setting', 'kept');
INSERT INTO tag_meta (tag_name, color, icon, system_behavior, tag_key)
  VALUES ('Harbour', '#336699', 'anchor', NULL, 'harbour');
INSERT INTO memories (id, type, title, body, source_url, source_kind, payload_json, is_pinned,
                      created_at, updated_at, deleted_at, date_at, date_source) VALUES
  ('note', 'note', 'Harbour walk', 'Gulls over the harbour', NULL, NULL, NULL, 1,
   1764000000000, 1764000001000, NULL, 1763000000000, 'hand'),
  ('photo', 'image', 'Pier at dusk', NULL, NULL, NULL, NULL, 0,
   1764000002000, 1764000002000, NULL, 1764000002000, 'capture'),
  ('voice', 'voice', 'Morning thoughts', NULL, NULL, NULL, NULL, 0,
   1764000003000, 1764000003000, NULL, 1764000003000, 'saved'),
  ('link', 'link', 'Tide tables', NULL, 'https://example.com/tides', 'web',
   '{\"site\":\"example\"}', 0, 1764000004000, 1764000004000, NULL, 1764000004000, 'saved'),
  ('todo', 'note', 'Packing', 'Before the ferry', NULL, NULL, NULL, 0,
   1764000005000, 1764000005000, NULL, 1764000005000, 'saved'),
  ('counter', 'counter', 'Days at sea', NULL, NULL, NULL, NULL, 0,
   1764000006000, 1764000006000, NULL, 1764000006000, 'saved'),
  ('trashed', 'note', 'Old list', NULL, NULL, NULL, NULL, 0,
   1764000007000, 1764000007000, 1764000008000, 1764000007000, 'saved');
INSERT INTO memory_tags (memory_id, tag_name, tag_key, added_by, explicit)
  VALUES ('note', 'Harbour', 'harbour', 'user', 1), ('todo', 'todo', 'todo', 'user', 1);
INSERT INTO memory_links (id, source_memory_id, target_memory_id, link_type, label)
  VALUES ('note-to-link', 'note', 'link', 'related', 'see also');
INSERT INTO attachments (id, content_hash, mime_type, byte_size, width, height, original_name,
                         storage_relpath, created_at) VALUES
  ('photo-file', 'aa11aa11aa11aa11aa11aa11aa11aa11aa11aa11aa11aa11aa11aa11aa11aa11', 'image/jpeg',
   2048, 640, 480, 'pier.jpg', 'aa/11/aa11.jpg', 1764000002000),
  ('voice-file', 'bb22bb22bb22bb22bb22bb22bb22bb22bb22bb22bb22bb22bb22bb22bb22bb22', 'audio/ogg',
   4096, NULL, NULL, 'take.ogg', 'bb/22/bb22.ogg', 1764000003000);
INSERT INTO attachment_thumbs (attachment_id, mime_type, byte_size, width, height, storage_relpath)
  VALUES ('photo-file', 'image/webp', 512, 200, 150, 'thumbs/aa11.webp');
INSERT INTO memory_attachments (memory_id, attachment_id, position)
  VALUES ('photo', 'photo-file', 0), ('voice', 'voice-file', 0);
INSERT INTO voice_meta (memory_id, attachment_id, duration_ms, sample_rate, channels, source,
                        transcript, transcript_status, waveform)
  VALUES ('voice', 'voice-file', 5962, 48000, 1, 'microphone', 'calm water', 'done', '[4,50,100]');
INSERT INTO todo_meta (memory_id) VALUES ('todo');
INSERT INTO memory_task_items (id, memory_id, position, text, state, completed_count) VALUES
  ('task-charger', 'todo', 0, 'Charger', 'completed', 1),
  ('task-tickets', 'todo', 1, 'Tickets', 'pending', 0);
INSERT INTO counter_meta (memory_id, kind, start_date, target_date, total_count, days_count,
                          current_streak, best_streak, last_increment_date, timezone, scene)
  VALUES ('counter', 'increase_manual', '2026-11-01', NULL, 12, 3, 2, 3, '2026-11-03',
          'Europe/Lisbon', 'coast');
INSERT INTO counter_entries (id, memory_id, entry_date, increment_count, note) VALUES
  ('entry-1', 'counter', '2026-11-01', 5, 'calm'),
  ('entry-2', 'counter', '2026-11-03', 7, NULL);
INSERT INTO spaces (id, name, slug, query_string, icon, backdrop)
  VALUES ('coast', 'Coast', 'coast', '', 'wave', 'coast');
INSERT INTO space_memories (space_id, memory_id, position) VALUES
  ('coast', 'note', 0), ('coast', 'photo', 1), ('coast', 'counter', 2);
INSERT INTO space_memory_layouts (space_id, memory_id, x, y, is_pinned)
  VALUES ('coast', 'photo', 12.5, -40.25, 1);
INSERT INTO vault_spaces (space_id, descriptor, epoch)
  VALUES ('0123456789abcdef0123456789abcdef', zeroblob(131), 1);
INSERT INTO vault_blobs (blob_id, space_id, padded_len, bytes)
  VALUES ('fedcba9876543210fedcba9876543210', '0123456789abcdef0123456789abcdef', 4096,
          zeroblob(4096));
INSERT INTO memories (id, type, title, created_at, updated_at, date_at, date_source)
  VALUES ('paper', 'document', 'Ferry timetable', 1764000009000, 1764000009000, 1764000009000,
          'saved');
INSERT INTO attachments (id, content_hash, mime_type, byte_size, storage_relpath, created_at) VALUES
  ('paper-file', 'cc33cc33cc33cc33cc33cc33cc33cc33cc33cc33cc33cc33cc33cc33cc33cc33',
   'application/pdf', 8192, 'cc/33/cc33.pdf', 1764000009000),
  ('paper-layer', 'dd44dd44dd44dd44dd44dd44dd44dd44dd44dd44dd44dd44dd44dd44dd44dd44',
   'application/vnd.nostuva.pdf-annotations+json', 64, 'dd/44/dd44.json', 1764000009000),
  ('held-file', 'ee55ee55ee55ee55ee55ee55ee55ee55ee55ee55ee55ee55ee55ee55ee55ee55', 'image/png',
   1024, 'ee/55/ee55.png', 1764000009000);
INSERT INTO memory_attachments (memory_id, attachment_id, position) VALUES ('paper', 'paper-file', 0);
INSERT INTO memory_pdf_annotations (memory_id, original_attachment_id, layer_attachment_id)
  VALUES ('paper', 'paper-file', 'paper-layer');
INSERT INTO held_attachments (attachment_id, vault_space_id)
  VALUES ('held-file', '0123456789abcdef0123456789abcdef');
INSERT INTO memory_signals (id, memory_id, signal_type, producer, confidence, data_json, version)
  VALUES ('photo-palette', 'photo', 'palette', 'colors', 0.9, '{\"swatches\":2}', '1');
INSERT INTO memory_colors (memory_id, signal_id, lab_l, lab_a, lab_b, weight, hex_color) VALUES
  ('photo', 'photo-palette', 40, 10, -30, 0.7, '#3a5f8c'),
  ('photo', 'photo-palette', 80, 5, 20, 0.3, '#e8c99b');
INSERT INTO memory_schedules (id, memory_id, kind, enabled, mode, freq, time_mode, hour, minute,
                              timezone, channel, repeat_unit, repeat_interval, anchor_at)
  VALUES ('packing-reset', 'todo', 'todo_reset', 1, 'recurring', 'weekly', 'exact', 7, 30,
          'Europe/Lisbon', 'notification', 'week', 1, 1764000005000);
INSERT INTO schedule_days (id, schedule_id, weekday) VALUES ('packing-friday', 'packing-reset', 5);
INSERT INTO schedule_targets (schedule_id, target_scope, task_item_id)
  VALUES ('packing-reset', 'tasks', 'task-charger');
INSERT INTO schedule_occurrences (id, schedule_id, memory_id, kind, fire_at, status)
  VALUES ('packing-next', 'packing-reset', 'todo', 'todo_reset', 1764300000000, 'pending');
INSERT INTO sync_versions (version_id, resource_kind, resource_id, origin_device, dot, vector_json,
                           tombstone, content_hash, created_at)
  VALUES ('0000000000000000000000000000000a', 'memory', 'note', 'device-a', 1,
          '{\"device-a\":1}', 0,
          'ff66ff66ff66ff66ff66ff66ff66ff66ff66ff66ff66ff66ff66ff66ff66ff66', 1764000010000);
INSERT INTO sync_local_heads (resource_kind, resource_id, version_id)
  VALUES ('memory', 'note', '0000000000000000000000000000000a');
UPDATE sync_resource_versions SET committed_revision = local_revision;
";

// Tables a later migration replaces on purpose, so their row counts may change. A table named
// here still needs its rows checked through KEPT_VALUES.
const RESHAPED: &[&str] = &[];

// A migration that reshapes one of these tables updates its query, never its expected value.
const KEPT_VALUES: &[(&str, &str)] = &[
    ("SELECT value FROM app_meta WHERE key = 'kept_setting'", "kept"),
    (
        "SELECT title || '|' || body || '|' || is_pinned || '|' || date_at || '|' || date_source
         FROM memories WHERE id = 'note'",
        "Harbour walk|Gulls over the harbour|1|1763000000000|hand",
    ),
    (
        "SELECT group_concat(tag_key, ',') FROM (SELECT tag_key FROM memory_tags
         WHERE memory_id = 'note' ORDER BY tag_key)",
        "harbour",
    ),
    (
        "SELECT a.original_name || '|' || t.storage_relpath FROM memory_attachments m
         JOIN attachments a ON a.id = m.attachment_id
         JOIN attachment_thumbs t ON t.attachment_id = a.id WHERE m.memory_id = 'photo'",
        "pier.jpg|thumbs/aa11.webp",
    ),
    (
        "SELECT transcript || '|' || waveform FROM voice_meta WHERE memory_id = 'voice'",
        "calm water|[4,50,100]",
    ),
    (
        "SELECT source_url || '|' || payload_json FROM memories WHERE id = 'link'",
        "https://example.com/tides|{\"site\":\"example\"}",
    ),
    (
        "SELECT label FROM memory_links WHERE source_memory_id = 'note' AND target_memory_id = 'link'",
        "see also",
    ),
    (
        "SELECT group_concat(text || ':' || state, ',') FROM (SELECT text, state
         FROM memory_task_items WHERE memory_id = 'todo' ORDER BY position)",
        "Charger:completed,Tickets:pending",
    ),
    (
        "SELECT kind || '|' || total_count || '|' || best_streak || '|' || timezone
         FROM counter_meta WHERE memory_id = 'counter'",
        "increase_manual|12|3|Europe/Lisbon",
    ),
    (
        "SELECT SUM(increment_count) FROM counter_entries WHERE memory_id = 'counter'",
        "12",
    ),
    (
        "SELECT group_concat(memory_id, ',') FROM (SELECT memory_id FROM space_memories
         WHERE space_id = 'coast' ORDER BY position)",
        "note,photo,counter",
    ),
    (
        "SELECT name || '|' || backdrop FROM spaces WHERE id = 'coast'",
        "Coast|coast",
    ),
    (
        "SELECT deleted_at FROM memories WHERE id = 'trashed'",
        "1764000008000",
    ),
    (
        "SELECT epoch || '|' || length(descriptor) FROM vault_spaces",
        "1|131",
    ),
    (
        "SELECT layer_attachment_id FROM memory_pdf_annotations WHERE memory_id = 'paper'",
        "paper-layer",
    ),
    (
        "SELECT group_concat(hex_color, ',') FROM (SELECT hex_color FROM memory_colors
         WHERE memory_id = 'photo' ORDER BY weight DESC)",
        "#3a5f8c,#e8c99b",
    ),
    (
        "SELECT kind || '|' || freq || '|' || hour || ':' || minute || '|' || timezone
         FROM memory_schedules WHERE id = 'packing-reset'",
        "todo_reset|weekly|7:30|Europe/Lisbon",
    ),
];

async fn version_1_library(path: &Path) -> SqlitePool {
    let pool = crate::testing::open_pool(path).await;
    let baseline = &REGISTRY[..1];
    assert_eq!(baseline[0].version, OLDEST_VERSION);
    sqlx_migrator(baseline).run(&pool).await.unwrap();
    sqlx::raw_sql(VERSION_1_LIBRARY)
        .execute(&pool)
        .await
        .unwrap();
    pool
}

async fn text(pool: &SqlitePool, sql: &str) -> String {
    let value: Option<String> = sqlx::query_scalar(&format!("SELECT CAST(({sql}) AS TEXT)"))
        .fetch_one(pool)
        .await
        .unwrap_or_else(|error| panic!("{error}: {sql}"));
    value.unwrap_or_default()
}

// Every table at version 1 except SQLite's own, the migration history and FTS shadow tables.
async fn version_1_tables(pool: &SqlitePool) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT name FROM sqlite_schema AS t
         WHERE type = 'table' AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\'
           AND name != '_sqlx_migrations'
           AND NOT EXISTS (SELECT 1 FROM sqlite_schema AS v
                           WHERE v.type = 'table' AND v.sql LIKE 'CREATE VIRTUAL TABLE%'
                             AND t.name LIKE v.name || '\\_%' ESCAPE '\\')
         ORDER BY name",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn table_exists(pool: &SqlitePool, table: &str) -> bool {
    sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM sqlite_schema WHERE type = 'table' AND name = ?",
    )
    .bind(table)
    .fetch_one(pool)
    .await
    .unwrap()
        == 1
}

async fn row_counts(pool: &SqlitePool, tables: &[String]) -> Vec<(String, i64)> {
    let mut counts = Vec::new();
    for table in tables {
        let count: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM \"{table}\""))
            .fetch_one(pool)
            .await
            .unwrap_or_else(|error| panic!("{table}: {error}"));
        counts.push((table.clone(), count));
    }
    counts
}

fn seeded_tables() -> Vec<&'static str> {
    VERSION_1_LIBRARY
        .split("INSERT INTO ")
        .skip(1)
        .map(|statement| statement.split_whitespace().next().unwrap())
        .collect()
}

type SyncState = (Vec<(String, String, i64, i64, i64)>, i64);

async fn sync_state(pool: &SqlitePool) -> SyncState {
    let revisions = sqlx::query_as(
        "SELECT resource_kind, resource_id, local_revision, committed_revision, is_dirty
         FROM sync_resource_versions ORDER BY resource_kind, resource_id",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    let versions = sqlx::query_scalar("SELECT COUNT(*) FROM sync_versions")
        .fetch_one(pool)
        .await
        .unwrap();
    (revisions, versions)
}

async fn schema(pool: &SqlitePool) -> Vec<(String, String, Option<String>)> {
    sqlx::query_as(
        "SELECT type, name, sql FROM sqlite_schema WHERE name != '_sqlx_migrations' ORDER BY type, name",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn a_version_1_library_keeps_its_rows_through_every_later_migration() {
    for target in OLDEST_VERSION..=LATEST_VERSION {
        let dir = tempfile::tempdir().unwrap();
        let library = version_1_library(&dir.path().join("library.db")).await;
        let tables = version_1_tables(&library).await;
        let before = row_counts(&library, &tables).await;
        for seeded in seeded_tables() {
            assert!(
                before
                    .iter()
                    .any(|(table, count)| table == seeded && *count > 0),
                "{seeded} has no rows: {before:?}"
            );
        }
        let synced = sync_state(&library).await;
        assert!(synced.0.iter().all(|(.., dirty)| *dirty == 0), "{synced:?}");

        let upgrade = &REGISTRY[..target as usize];
        sqlx_migrator(upgrade).run(&library).await.unwrap();

        let version: i64 =
            sqlx::query_scalar("SELECT MAX(version) FROM _sqlx_migrations WHERE success = 1")
                .fetch_one(&library)
                .await
                .unwrap();
        assert_eq!(version, target);
        let kept: Vec<String> = tables
            .into_iter()
            .filter(|table| !RESHAPED.contains(&table.as_str()))
            .collect();
        for table in &kept {
            assert!(
                table_exists(&library, table).await,
                "{table} is gone at version {target}: name it in RESHAPED and check its rows"
            );
        }
        let expected: Vec<_> = before
            .into_iter()
            .filter(|(table, _)| kept.contains(table))
            .collect();
        assert_eq!(
            row_counts(&library, &kept).await,
            expected,
            "at version {target}"
        );
        assert_eq!(
            sync_state(&library).await,
            synced,
            "a migration changed sync state at version {target}: rebuilding a captured table must not mark its rows dirty"
        );
        for (query, expected) in KEPT_VALUES {
            assert_eq!(
                &text(&library, query).await,
                expected,
                "at version {target}: {query}"
            );
        }
        assert_eq!(
            text(
                &library,
                "SELECT integrity_check FROM pragma_integrity_check"
            )
            .await,
            "ok"
        );
        assert!(sqlx::query("PRAGMA foreign_key_check")
            .fetch_all(&library)
            .await
            .unwrap()
            .is_empty());

        let fresh = crate::testing::open_pool(&dir.path().join("fresh.db")).await;
        sqlx_migrator(upgrade).run(&fresh).await.unwrap();
        assert_eq!(
            schema(&library).await,
            schema(&fresh).await,
            "an upgraded library and a new one differ at version {target}"
        );
    }
}

#[tokio::test]
async fn a_version_1_library_is_still_found_by_search_after_upgrading() {
    let dir = tempfile::tempdir().unwrap();
    let library = version_1_library(&dir.path().join("library.db")).await;
    sqlx_migrator(REGISTRY).run(&library).await.unwrap();
    let found: Vec<String> = sqlx::query_scalar(
        "SELECT memory_id FROM memories_fts WHERE memories_fts MATCH 'harbour' ORDER BY memory_id",
    )
    .fetch_all(&library)
    .await
    .unwrap();
    assert_eq!(found, ["note"]);
}

// A device that synced on version 1: itself and two peers it had already met.
const VERSION_1_SYNCED_DEVICE: &str = "
INSERT INTO device_identity (id, device_index, device_name, device_platform, master_pub,
                             device_pub, device_cert, x25519_pub, created_at)
  VALUES (1, 5, 'Laptop', 'linux', zeroblob(32), x'01', zeroblob(64), zeroblob(32), 1764000000000);
INSERT INTO account_devices (device_index, device_name, device_platform, device_pub, device_cert,
                             last_seen_at, added_at) VALUES
  (5, 'Laptop', 'linux', x'01', zeroblob(64), 1764000000000, 1764000000000),
  (6, 'Phone', 'android', x'02', x'', 1764000100000, 1764000050000),
  (7, 'Tablet', 'android', x'03', x'', NULL, 1764000060000);
";

#[tokio::test]
async fn devices_met_before_version_2_need_no_safety_copy_and_keep_their_keys() {
    let dir = tempfile::tempdir().unwrap();
    let library = version_1_library(&dir.path().join("library.db")).await;
    sqlx::raw_sql(VERSION_1_SYNCED_DEVICE)
        .execute(&library)
        .await
        .unwrap();
    sqlx_migrator(REGISTRY).run(&library).await.unwrap();
    let merges: Vec<(Vec<u8>, String, Option<i64>, String)> = sqlx::query_as(
        "SELECT device_pub, snapshot, merged_at, review_state FROM sync_device_merges ORDER BY device_pub",
    )
    .fetch_all(&library)
    .await
    .unwrap();
    assert_eq!(
        merges,
        [
            (
                vec![2],
                "before_update".into(),
                Some(1764000100000),
                "none".into()
            ),
            (
                vec![3],
                "before_update".into(),
                Some(1764000060000),
                "none".into()
            ),
        ]
    );
    let identity: (String, Option<Vec<u8>>) =
        sqlx::query_as("SELECT device_name, master_priv_enc FROM device_identity")
            .fetch_one(&library)
            .await
            .unwrap();
    assert_eq!(identity, ("Laptop".to_string(), None));
}
