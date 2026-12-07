use super::tests::{dirty, run, strings, tombstones, TwoConnections};
use sqlx::SqlitePool;
use std::collections::BTreeSet;

pub struct Stage {
    sql: &'static str,
    dirty: &'static [&'static str],
}

pub struct TableCase {
    table: &'static str,
    prelude: &'static str,
    insert: Stage,
    update: Stage,
    delete: Stage,
    tombstone: &'static [&'static str],
}

const LINK_A1: &str =
    "INSERT INTO memory_attachments (memory_id, attachment_id) VALUES ('m1', 'a1');";
const SIGNAL: &str = "INSERT INTO memory_signals (id, memory_id, signal_type, producer, data_json)
                      VALUES ('sig', 'm1', 't', 'p', '{}');";
const SCHEDULE: &str = "INSERT INTO memory_schedules (id, memory_id, kind, mode, channel)
                        VALUES ('sch', 'm1', 'reminder', 'once', 'c');";
const M1: &[&str] = &["memory:m1"];

fn stage(sql: &'static str, dirty: &'static [&'static str]) -> Stage {
    Stage { sql, dirty }
}

fn child_of_m1(
    table: &'static str,
    prelude: &'static str,
    insert: &'static str,
    update: &'static str,
    delete: &'static str,
) -> TableCase {
    TableCase {
        table,
        prelude,
        insert: stage(insert, M1),
        update: stage(update, M1),
        delete: stage(delete, M1),
        tombstone: &[],
    }
}

fn root(
    table: &'static str,
    resource: &'static [&'static str],
    insert: &'static str,
    update: &'static str,
    delete: &'static str,
) -> TableCase {
    TableCase {
        table,
        prelude: "",
        insert: stage(insert, resource),
        update: stage(update, resource),
        delete: stage(delete, resource),
        tombstone: resource,
    }
}

pub fn all() -> Vec<TableCase> {
    vec![
        child_of_m1("memory_pdf_annotations",
            "INSERT INTO memory_attachments(memory_id, attachment_id) VALUES ('m1', 'a1');
             INSERT INTO attachments(id, content_hash, mime_type, byte_size, storage_relpath)
             VALUES ('a2', 'h2', 'application/vnd.nostuva.pdf-annotations+json', 1, 'a2');",
            "INSERT INTO memory_pdf_annotations VALUES ('m1', 'a1', 'a2')",
            "UPDATE memory_pdf_annotations SET layer_attachment_id = 'a1' WHERE memory_id = 'm1'",
            "DELETE FROM memory_pdf_annotations WHERE memory_id = 'm1'"),
        root(
            "memories",
            &["memory:m3"],
            "INSERT INTO memories (id, type) VALUES ('m3', 'note')",
            "UPDATE memories SET title = 't' WHERE id = 'm3'",
            "DELETE FROM memories WHERE id = 'm3'",
        ),
        root(
            "spaces",
            &["space:s2"],
            "INSERT INTO spaces (id, slug) VALUES ('s2', 's2')",
            "UPDATE spaces SET name = 'n', backdrop = 'coast' WHERE id = 's2'",
            "DELETE FROM spaces WHERE id = 's2'",
        ),
        root(
            "tag_meta",
            &["tag:t"],
            "INSERT INTO tag_meta (tag_name, tag_key) VALUES ('t', 't')",
            "UPDATE tag_meta SET color = 'red' WHERE tag_name = 't'",
            "DELETE FROM tag_meta WHERE tag_name = 't'",
        ),
        TableCase {
            table: "attachments",
            prelude: "INSERT INTO memory_attachments (memory_id, attachment_id) VALUES ('m1', 'a1');
                      UPDATE spaces SET image_attachment_id = 'a1' WHERE id = 's1';",
            insert: stage(
                "INSERT INTO attachments (id, content_hash, mime_type, byte_size, storage_relpath)
                 VALUES ('orphan', 'h-orphan', 'text/plain', 1, 'orphan')",
                &[],
            ),
            update: stage(
                "UPDATE attachments SET original_name = 'n' WHERE id = 'a1'",
                &["memory:m1", "space:s1"],
            ),
            delete: stage(
                "DELETE FROM attachments WHERE id = 'a1'",
                &["memory:m1", "space:s1"],
            ),
            tombstone: &[],
        },
        child_of_m1(
            "attachment_thumbs",
            LINK_A1,
            "INSERT INTO attachment_thumbs (attachment_id, mime_type, byte_size, storage_relpath)
             VALUES ('a1', 'image/webp', 1, 't')",
            "UPDATE attachment_thumbs SET byte_size = 2 WHERE attachment_id = 'a1'",
            "DELETE FROM attachment_thumbs WHERE attachment_id = 'a1'",
        ),
        child_of_m1(
            "memory_attachments",
            "",
            "INSERT INTO memory_attachments (memory_id, attachment_id) VALUES ('m1', 'a1')",
            "UPDATE memory_attachments SET position = 1 WHERE memory_id = 'm1'",
            "DELETE FROM memory_attachments WHERE memory_id = 'm1'",
        ),
        TableCase {
            table: "memory_tags",
            prelude: "",
            insert: stage(
                "INSERT INTO memory_tags (memory_id, tag_name, tag_key) VALUES ('m1', 't', 't')",
                &["memory:m1", "tag:t"],
            ),
            update: stage(
                "UPDATE memory_tags SET added_by = 'auto' WHERE memory_id = 'm1'",
                M1,
            ),
            delete: stage("DELETE FROM memory_tags WHERE memory_id = 'm1'", M1),
            tombstone: &[],
        },
        child_of_m1(
            "space_memory_removals",
            "",
            "INSERT INTO space_memory_removals (space_id, memory_id) VALUES ('s1', 'm1')",
            "UPDATE space_memory_removals SET removed_at = 2 WHERE memory_id = 'm1'",
            "DELETE FROM space_memory_removals WHERE memory_id = 'm1'",
        ),
        child_of_m1(
            "space_memories",
            "",
            "INSERT INTO space_memories (space_id, memory_id) VALUES ('s1', 'm1')",
            "UPDATE space_memories SET position = 1 WHERE memory_id = 'm1'",
            "DELETE FROM space_memories WHERE memory_id = 'm1'",
        ),
        child_of_m1(
            "space_memory_layouts",
            "",
            "INSERT INTO space_memory_layouts (space_id, memory_id) VALUES ('s1', 'm1')",
            "UPDATE space_memory_layouts SET x = 4 WHERE memory_id = 'm1'",
            "DELETE FROM space_memory_layouts WHERE memory_id = 'm1'",
        ),
        TableCase {
            table: "space_locked_tags",
            prelude: "",
            insert: stage(
                "INSERT INTO space_locked_tags (space_id, tag_name, tag_key) VALUES ('s1', 't', 't')",
                &["space:s1", "tag:t"],
            ),
            update: stage(
                "UPDATE space_locked_tags SET tag_key = 'u' WHERE space_id = 's1'",
                &["space:s1"],
            ),
            delete: stage(
                "DELETE FROM space_locked_tags WHERE space_id = 's1'",
                &["space:s1"],
            ),
            tombstone: &[],
        },
        child_of_m1(
            "memory_links",
            "",
            "INSERT INTO memory_links (id, source_memory_id, target_memory_id) VALUES ('l', 'm1', 'm2')",
            "UPDATE memory_links SET label = 'x' WHERE id = 'l'",
            "DELETE FROM memory_links WHERE id = 'l'",
        ),
        child_of_m1(
            "todo_meta",
            "",
            "INSERT INTO todo_meta (memory_id) VALUES ('m1')",
            "UPDATE todo_meta SET last_reset_at = 1 WHERE memory_id = 'm1'",
            "DELETE FROM todo_meta WHERE memory_id = 'm1'",
        ),
        child_of_m1(
            "memory_task_items",
            "",
            "INSERT INTO memory_task_items (id, memory_id, position, text) VALUES ('task', 'm1', 0, 'x')",
            "UPDATE memory_task_items SET state = 'completed' WHERE id = 'task'",
            "DELETE FROM memory_task_items WHERE id = 'task'",
        ),
        child_of_m1(
            "counter_meta",
            "",
            "INSERT INTO counter_meta (memory_id, kind, start_date)
             VALUES ('m1', 'increase_manual', '2026-10-15')",
            "UPDATE counter_meta SET total_count = 1 WHERE memory_id = 'm1'",
            "DELETE FROM counter_meta WHERE memory_id = 'm1'",
        ),
        child_of_m1(
            "counter_entries",
            "",
            "INSERT INTO counter_entries (id, memory_id, entry_date) VALUES ('entry', 'm1', '2026-10-15')",
            "UPDATE counter_entries SET increment_count = 2 WHERE id = 'entry'",
            "DELETE FROM counter_entries WHERE id = 'entry'",
        ),
        child_of_m1(
            "voice_meta",
            "",
            "INSERT INTO voice_meta (memory_id, sample_rate, source) VALUES ('m1', 48000, 'microphone')",
            "UPDATE voice_meta SET transcript = 'words' WHERE memory_id = 'm1'",
            "DELETE FROM voice_meta WHERE memory_id = 'm1'",
        ),
        child_of_m1(
            "memory_signals",
            "",
            "INSERT INTO memory_signals (id, memory_id, signal_type, producer, data_json)
             VALUES ('sig', 'm1', 't', 'p', '{}')",
            "UPDATE memory_signals SET data_json = '{\"a\":1}' WHERE id = 'sig'",
            "DELETE FROM memory_signals WHERE id = 'sig'",
        ),
        child_of_m1(
            "memory_removed_tags",
            "",
            "INSERT INTO memory_removed_tags (memory_id, tag_key) VALUES ('m1', 'auto')",
            "UPDATE memory_removed_tags SET removed_at = 5 WHERE memory_id = 'm1'",
            "DELETE FROM memory_removed_tags WHERE memory_id = 'm1'",
        ),
        child_of_m1(
            "memory_colors",
            SIGNAL,
            "INSERT INTO memory_colors (memory_id, signal_id, lab_l, lab_a, lab_b, weight)
             VALUES ('m1', 'sig', 1, 2, 3, 1.0)",
            "UPDATE memory_colors SET hex_color = '#fff' WHERE memory_id = 'm1'",
            "DELETE FROM memory_colors WHERE memory_id = 'm1'",
        ),
        child_of_m1(
            "memory_schedules",
            "",
            "INSERT INTO memory_schedules (id, memory_id, kind, mode, channel)
             VALUES ('sch', 'm1', 'reminder', 'once', 'c')",
            "UPDATE memory_schedules SET enabled = 0 WHERE id = 'sch'",
            "DELETE FROM memory_schedules WHERE id = 'sch'",
        ),
        child_of_m1(
            "schedule_days",
            SCHEDULE,
            "INSERT INTO schedule_days (id, schedule_id, weekday) VALUES ('day', 'sch', 1)",
            "UPDATE schedule_days SET weekday = 2 WHERE id = 'day'",
            "DELETE FROM schedule_days WHERE id = 'day'",
        ),
        child_of_m1(
            "schedule_targets",
            SCHEDULE,
            "INSERT INTO schedule_targets (schedule_id, target_scope) VALUES ('sch', 'memory')",
            "UPDATE schedule_targets SET target_scope = 'tasks' WHERE schedule_id = 'sch'",
            "DELETE FROM schedule_targets WHERE schedule_id = 'sch'",
        ),
        child_of_m1(
            "schedule_occurrences",
            SCHEDULE,
            "INSERT INTO schedule_occurrences (id, schedule_id, memory_id, kind, fire_at)
             VALUES ('occ', 'sch', 'm1', 'reminder', 1)",
            "UPDATE schedule_occurrences SET status = 'fired' WHERE id = 'occ'",
            "DELETE FROM schedule_occurrences WHERE id = 'occ'",
        ),
        child_of_m1(
            "todo_reset_events",
            "",
            "INSERT INTO todo_reset_events (id, memory_id, target_scope, source, reset_at)
             VALUES ('ev', 'm1', 'memory', 'manual', 1)",
            "UPDATE todo_reset_events SET comment = 'c' WHERE id = 'ev'",
            "DELETE FROM todo_reset_events WHERE id = 'ev'",
        ),
        child_of_m1(
            "todo_reset_event_tasks",
            "INSERT INTO memory_task_items (id, memory_id, position, text) VALUES ('task', 'm1', 0, 'x');
             INSERT INTO todo_reset_events (id, memory_id, target_scope, source, reset_at)
             VALUES ('ev', 'm1', 'tasks', 'manual', 1);",
            "INSERT INTO todo_reset_event_tasks (event_id, task_item_id, memory_id, previous_state)
             VALUES ('ev', 'task', 'm1', 'completed')",
            "UPDATE todo_reset_event_tasks SET previous_state = 'canceled' WHERE event_id = 'ev'",
            "DELETE FROM todo_reset_event_tasks WHERE event_id = 'ev'",
        ),
    ]
}

impl TableCase {
    pub async fn run(&self) {
        let db = TwoConnections::with_base_world().await;
        run(&db.first, self.prelude).await;
        db.settle().await;

        self.apply(&db, &db.first, &db.second, &self.insert, "insert")
            .await;
        self.apply(&db, &db.second, &db.first, &self.update, "update")
            .await;
        self.apply(&db, &db.first, &db.second, &self.delete, "delete")
            .await;

        assert_eq!(
            tombstones(&db.second).await,
            strings(self.tombstone),
            "{} tombstones",
            self.table
        );
    }

    async fn apply(
        &self,
        db: &TwoConnections,
        writer: &SqlitePool,
        observer: &SqlitePool,
        stage: &Stage,
        operation: &str,
    ) {
        let touched = sqlx::query(stage.sql)
            .execute(writer)
            .await
            .unwrap_or_else(|error| panic!("{} {operation}: {error}: {}", self.table, stage.sql));
        assert!(
            touched.rows_affected() > 0,
            "{} {operation} changed no row",
            self.table
        );
        assert_eq!(
            dirty(observer).await,
            strings(stage.dirty),
            "{} {operation}",
            self.table
        );
        db.settle().await;
    }
}

fn inventory_synced_tables() -> BTreeSet<String> {
    let doc = include_str!("../../../../docs/plans/sync-v2-schema.md");
    let section = doc
        .split("### Synced content")
        .nth(1)
        .and_then(|rest| rest.split("### Local-only").next())
        .expect("synced content section");
    section
        .lines()
        .filter_map(|line| line.strip_prefix("| `"))
        .filter_map(|rest| rest.split('`').next())
        .map(str::to_string)
        .collect()
}

pub fn assert_cases_cover_the_inventory() {
    let inventory = inventory_synced_tables();
    assert!(!inventory.is_empty(), "inventory parse returned no tables");
    let tables: Vec<&str> = all().iter().map(|case| case.table).collect();
    let covered: BTreeSet<String> = tables.iter().map(|table| table.to_string()).collect();
    assert_eq!(covered, inventory);
}
