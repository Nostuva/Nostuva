use std::collections::{BTreeMap, BTreeSet};

use sqlx::SqliteConnection;

use super::error::AggregateError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Carrier {
    Memory,
    Space,
    Tag,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnClass {
    Carried(Carrier),
    Owner,
    Reference(Carrier),
    Derived,
    DeviceLocal,
    Fixed,
}

#[derive(Debug, Clone, Copy)]
pub struct ColumnRule {
    pub name: &'static str,
    pub class: ColumnClass,
}

#[derive(Debug, Clone, Copy)]
pub enum TableRule {
    Synced(&'static [ColumnRule]),
    LocalOnly,
}

const fn carried(name: &'static str, carrier: Carrier) -> ColumnRule {
    ColumnRule {
        name,
        class: ColumnClass::Carried(carrier),
    }
}

const fn memory(name: &'static str) -> ColumnRule {
    carried(name, Carrier::Memory)
}

const fn space(name: &'static str) -> ColumnRule {
    carried(name, Carrier::Space)
}

const fn owner(name: &'static str) -> ColumnRule {
    ColumnRule {
        name,
        class: ColumnClass::Owner,
    }
}

const fn reference(name: &'static str, carrier: Carrier) -> ColumnRule {
    ColumnRule {
        name,
        class: ColumnClass::Reference(carrier),
    }
}

const fn derived(name: &'static str) -> ColumnRule {
    ColumnRule {
        name,
        class: ColumnClass::Derived,
    }
}

const fn device_local(name: &'static str) -> ColumnRule {
    ColumnRule {
        name,
        class: ColumnClass::DeviceLocal,
    }
}

const fn fixed(name: &'static str) -> ColumnRule {
    ColumnRule {
        name,
        class: ColumnClass::Fixed,
    }
}

use TableRule::{LocalOnly, Synced};

pub const SCHEMA_RULES: &[(&str, TableRule)] = &[
    (
        "space_memory_removals",
        Synced(&[memory("space_id"), owner("memory_id"), memory("removed_at")]),
    ),
    ("effective_space_memories", LocalOnly),
    ("automatic_space_matches", LocalOnly),
    ("automatic_space_pending_receives", LocalOnly),
    ("automatic_space_library_clock", LocalOnly),
    ("vault_format_requirements", LocalOnly),
    ("vault_retired", LocalOnly),
    ("vault_restore_journal", LocalOnly),
    ("vault_restore_runs", LocalOnly),
    ("vault_pending_links", LocalOnly),
    ("automatic_space_memory_queue", LocalOnly),
    ("automatic_space_query_queue", LocalOnly),
    (
        "attachment_thumbs",
        Synced(&[
            reference("attachment_id", Carrier::Memory),
            memory("mime_type"),
            memory("byte_size"),
            memory("width"),
            memory("height"),
            derived("storage_relpath"),
            derived("content_sha256"),
        ]),
    ),
    (
        "attachments",
        Synced(&[
            device_local("id"),
            memory("content_hash"),
            memory("mime_type"),
            memory("byte_size"),
            memory("width"),
            memory("height"),
            memory("original_name"),
            derived("storage_relpath"),
            memory("created_at"),
        ]),
    ),
    (
        "memory_pdf_annotations",
        Synced(&[
            owner("memory_id"),
            reference("original_attachment_id", Carrier::Memory),
            reference("layer_attachment_id", Carrier::Memory),
        ]),
    ),
    (
        "counter_entries",
        Synced(&[
            memory("id"),
            owner("memory_id"),
            memory("entry_date"),
            memory("increment_count"),
            memory("note"),
            memory("created_at"),
            memory("updated_at"),
        ]),
    ),
    (
        "counter_meta",
        Synced(&[
            owner("memory_id"),
            memory("kind"),
            memory("start_date"),
            memory("target_date"),
            memory("total_count"),
            memory("days_count"),
            memory("current_streak"),
            memory("best_streak"),
            memory("last_increment_date"),
            memory("timezone"),
            memory("created_at"),
            memory("updated_at"),
            memory("text_color"),
            memory("glow_color"),
            memory("scene"),
            memory("continue_as_since"),
            memory("origin_kind"),
            memory("origin_start_date"),
            memory("origin_target_date"),
            memory("converted_at"),
        ]),
    ),
    (
        "memories",
        Synced(&[
            memory("id"),
            memory("type"),
            memory("title"),
            memory("body"),
            memory("description"),
            memory("source_url"),
            memory("source_kind"),
            memory("payload_json"),
            memory("created_at"),
            memory("updated_at"),
            memory("deleted_at"),
            memory("is_pinned"),
            memory("date_at"),
            memory("date_source"),
        ]),
    ),
    (
        "memory_attachments",
        Synced(&[
            owner("memory_id"),
            reference("attachment_id", Carrier::Memory),
            memory("position"),
            memory("created_at"),
        ]),
    ),
    (
        "memory_colors",
        Synced(&[
            owner("memory_id"),
            owner("signal_id"),
            memory("lab_l"),
            memory("lab_a"),
            memory("lab_b"),
            memory("weight"),
            memory("hex_color"),
        ]),
    ),
    (
        "memory_links",
        Synced(&[
            memory("id"),
            owner("source_memory_id"),
            memory("target_memory_id"),
            memory("link_type"),
            memory("label"),
            memory("created_at"),
            memory("updated_at"),
            memory("deleted_at"),
        ]),
    ),
    (
        "memory_schedules",
        Synced(&[
            memory("id"),
            owner("memory_id"),
            memory("kind"),
            memory("enabled"),
            memory("mode"),
            memory("once_at"),
            memory("freq"),
            memory("time_mode"),
            memory("hour"),
            memory("minute"),
            memory("day_section"),
            memory("timezone"),
            memory("content_mode"),
            memory("custom_title"),
            memory("custom_body"),
            memory("channel"),
            memory("action_set"),
            memory("horizon_until"),
            memory("created_at"),
            memory("updated_at"),
            memory("repeat_unit"),
            memory("repeat_interval"),
            memory("anchor_at"),
            memory("monthly_mode"),
            memory("nth_week"),
            memory("nth_weekday"),
            memory("end_mode"),
            memory("end_at"),
            memory("end_count"),
            memory("remind_before_minutes"),
        ]),
    ),
    (
        "memory_signals",
        Synced(&[
            memory("id"),
            owner("memory_id"),
            memory("signal_type"),
            memory("producer"),
            memory("confidence"),
            memory("data_json"),
            memory("version"),
            device_local("model_id"),
            device_local("dimension"),
            memory("created_at"),
        ]),
    ),
    (
        "memory_removed_tags",
        Synced(&[owner("memory_id"), memory("tag_key"), memory("removed_at")]),
    ),
    (
        "memory_tags",
        Synced(&[
            owner("memory_id"),
            memory("tag_name"),
            memory("tag_key"),
            memory("added_by"),
            memory("explicit"),
            memory("confidence"),
            memory("source"),
        ]),
    ),
    (
        "memory_task_items",
        Synced(&[
            memory("id"),
            owner("memory_id"),
            memory("position"),
            memory("text"),
            memory("state"),
            memory("comment"),
            memory("deleted_at"),
            memory("last_transition_at"),
            memory("last_reset_at"),
            memory("created_at"),
            memory("updated_at"),
            memory("completed_count"),
        ]),
    ),
    (
        "schedule_days",
        Synced(&[
            memory("id"),
            owner("schedule_id"),
            memory("weekday"),
            memory("month"),
            memory("monthday"),
        ]),
    ),
    (
        "schedule_occurrences",
        Synced(&[
            memory("id"),
            owner("schedule_id"),
            owner("memory_id"),
            memory("kind"),
            memory("fire_at"),
            device_local("status"),
            device_local("attempts"),
            device_local("last_error"),
            memory("created_at"),
            device_local("os_alarm_id"),
        ]),
    ),
    (
        "schedule_targets",
        Synced(&[
            owner("schedule_id"),
            memory("target_scope"),
            memory("task_item_id"),
        ]),
    ),
    (
        "space_locked_tags",
        Synced(&[owner("space_id"), space("tag_name"), derived("tag_key")]),
    ),
    (
        "space_memories",
        Synced(&[
            memory("space_id"),
            owner("memory_id"),
            memory("position"),
            memory("added_at"),
        ]),
    ),
    (
        "space_memory_layouts",
        Synced(&[
            memory("space_id"),
            owner("memory_id"),
            memory("x"),
            memory("y"),
            memory("is_pinned"),
            memory("updated_at"),
        ]),
    ),
    (
        "spaces",
        Synced(&[
            space("id"),
            space("name"),
            space("slug"),
            space("query_string"),
            space("hide_from_dashboard"),
            space("backdrop"),
            space("icon"),
            reference("image_attachment_id", Carrier::Space),
            space("created_at"),
            space("updated_at"),
        ]),
    ),
    (
        "tag_meta",
        Synced(&[
            carried("tag_name", Carrier::Tag),
            carried("color", Carrier::Tag),
            carried("icon", Carrier::Tag),
            carried("system_behavior", Carrier::Tag),
            derived("tag_key"),
        ]),
    ),
    (
        "todo_meta",
        Synced(&[
            owner("memory_id"),
            memory("last_reset_at"),
            memory("created_at"),
            memory("updated_at"),
        ]),
    ),
    (
        "todo_reset_event_tasks",
        Synced(&[
            owner("event_id"),
            memory("task_item_id"),
            owner("memory_id"),
            memory("previous_state"),
            fixed("next_state"),
            memory("task_comment"),
        ]),
    ),
    (
        "todo_reset_events",
        Synced(&[
            memory("id"),
            owner("memory_id"),
            memory("target_scope"),
            memory("source"),
            memory("schedule_id"),
            memory("occurrence_id"),
            memory("reset_at"),
            memory("comment"),
            memory("created_at"),
            memory("updated_at"),
        ]),
    ),
    (
        "voice_meta",
        Synced(&[
            owner("memory_id"),
            reference("attachment_id", Carrier::Memory),
            memory("duration_ms"),
            memory("sample_rate"),
            memory("channels"),
            memory("codec"),
            memory("source"),
            memory("transcript"),
            memory("transcript_status"),
            memory("created_at"),
            memory("updated_at"),
            memory("waveform"),
        ]),
    ),
    ("account_devices", LocalOnly),
    ("app_meta", LocalOnly),
    ("device_identity", LocalOnly),
    ("enrichment_jobs", LocalOnly),
    ("first_sync_backup", LocalOnly),
    ("held_attachments", LocalOnly),
    ("link_capture_jobs", LocalOnly),
    ("link_creation_receipts", LocalOnly),
    ("memories_fts", LocalOnly),
    ("memories_fts_config", LocalOnly),
    ("memories_fts_content", LocalOnly),
    ("memories_fts_data", LocalOnly),
    ("memories_fts_docsize", LocalOnly),
    ("memories_fts_idx", LocalOnly),
    ("memory_derived_text", LocalOnly),
    ("memory_fts_keys", LocalOnly),
    ("model_versions", LocalOnly),
    ("sealed_resources", LocalOnly),
    ("sync_conflicts", LocalOnly),
    ("sync_device_merges", LocalOnly),
    ("sync_local_heads", LocalOnly),
    ("sync_mark", LocalOnly),
    ("sync_pending_references", LocalOnly),
    ("sync_peer_heads", LocalOnly),
    ("sync_receive_guard", LocalOnly),
    ("sync_resource_versions", LocalOnly),
    ("sync_snapshots", LocalOnly),
    ("sync_snapshot_files", LocalOnly),
    ("sync_tombstones", LocalOnly),
    ("sync_version_parents", LocalOnly),
    ("sync_version_payloads", LocalOnly),
    ("sync_versions", LocalOnly),
    ("temporal_drafts", LocalOnly),
    ("vault_blobs", LocalOnly),
    ("vault_conflicts", LocalOnly),
    ("vault_conversion_guard", LocalOnly),
    ("vault_conversion_scrub", LocalOnly),
    ("vault_conversions", LocalOnly),
    ("vault_objects", LocalOnly),
    ("vault_spaces", LocalOnly),
];

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum UnclassifiedColumn {
    Table(String),
    Column { table: String, column: String },
    StaleRule { table: String, column: String },
    StaleTable(String),
}

fn is_infrastructure_table(name: &str) -> bool {
    name.starts_with("sqlite_") || name.starts_with("_sqlx_")
}

async fn table_names(conn: &mut SqliteConnection) -> Result<Vec<String>, AggregateError> {
    let names: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM sqlite_master WHERE type IN ('table', 'view') ORDER BY name",
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(names
        .into_iter()
        .filter(|name| !is_infrastructure_table(name))
        .collect())
}

pub async fn column_names(
    conn: &mut SqliteConnection,
    table: &str,
) -> Result<Vec<String>, AggregateError> {
    Ok(
        sqlx::query_scalar("SELECT name FROM pragma_table_info($1) ORDER BY cid")
            .bind(table)
            .fetch_all(&mut *conn)
            .await?,
    )
}

pub async fn unclassified_columns(
    conn: &mut SqliteConnection,
) -> Result<Vec<UnclassifiedColumn>, AggregateError> {
    unclassified_columns_under(conn, SCHEMA_RULES).await
}

pub(super) async fn unclassified_columns_under(
    conn: &mut SqliteConnection,
    rules: &[(&str, TableRule)],
) -> Result<Vec<UnclassifiedColumn>, AggregateError> {
    let rules_by_table: BTreeMap<&str, TableRule> = rules.iter().copied().collect();
    let tables = table_names(conn).await?;
    let mut gaps = Vec::new();

    for table in &tables {
        match rules_by_table.get(table.as_str()) {
            None => gaps.push(UnclassifiedColumn::Table(table.clone())),
            Some(TableRule::Synced(column_rules)) => {
                let actual: BTreeSet<String> =
                    column_names(conn, table).await?.into_iter().collect();
                let ruled: BTreeSet<&str> = column_rules.iter().map(|r| r.name).collect();
                for column in actual.iter().filter(|c| !ruled.contains(c.as_str())) {
                    gaps.push(UnclassifiedColumn::Column {
                        table: table.clone(),
                        column: column.clone(),
                    });
                }
                for column in ruled.iter().filter(|c| !actual.contains(**c)) {
                    gaps.push(UnclassifiedColumn::StaleRule {
                        table: table.clone(),
                        column: column.to_string(),
                    });
                }
            }
            Some(TableRule::LocalOnly) => {}
        }
    }
    for (name, _) in rules {
        if !tables.iter().any(|table| table == name) {
            gaps.push(UnclassifiedColumn::StaleTable(name.to_string()));
        }
    }
    gaps.sort();
    Ok(gaps)
}
