use sqlx::sqlite::SqliteQueryResult;
use sqlx::SqliteConnection;

use super::codec::Package;
use super::error::AggregateError;
use super::model::*;
use crate::storage_paths::{attachment_relpath, thumbnail_relpath};

type ApplyResult<T> = Result<T, AggregateError>;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ApplyReport {
    pub missing_file_hashes: Vec<String>,
    pub unresolved_space_ids: Vec<String>,
    pub unresolved_link_targets: Vec<String>,
}

fn json_ids<'a>(ids: impl Iterator<Item = &'a String>) -> String {
    serde_json::to_string(&ids.collect::<Vec<_>>()).expect("string list serializes")
}

fn new_local_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

fn expect_owned(result: SqliteQueryResult, what: &str) -> ApplyResult<()> {
    if result.rows_affected() != 1 {
        return Err(AggregateError::invalid(format!(
            "{what} id belongs to another memory"
        )));
    }
    Ok(())
}

async fn require_foreign_keys(conn: &mut SqliteConnection) -> ApplyResult<()> {
    let enabled: i64 = sqlx::query_scalar("SELECT foreign_keys FROM pragma_foreign_keys")
        .fetch_one(&mut *conn)
        .await?;
    if enabled == 0 {
        return Err(AggregateError::ForeignKeysDisabled);
    }
    Ok(())
}

pub async fn apply_memory_aggregate(
    conn: &mut SqliteConnection,
    aggregate: &MemoryAggregateV1,
) -> ApplyResult<ApplyReport> {
    aggregate.validate()?;
    require_foreign_keys(conn).await?;
    let memory_id = aggregate.memory.id.as_str();

    let mut report = ApplyReport::default();
    upsert_memory(conn, &aggregate.memory).await?;
    replace_tags(conn, memory_id, &aggregate.tags).await?;
    replace_removed_tags(conn, memory_id, &aggregate.removed_tags).await?;
    let file_ids = ensure_files(conn, &aggregate.files, &mut report).await?;
    replace_attachments(conn, memory_id, &aggregate.attachments, &file_ids).await?;
    replace_pdf_annotations(conn, memory_id, &aggregate.pdf_annotations, &file_ids).await?;
    replace_voice(conn, memory_id, aggregate.voice.as_ref(), &file_ids).await?;
    replace_signals(conn, memory_id, &aggregate.signals).await?;
    replace_todo(conn, memory_id, aggregate.todo.as_ref()).await?;
    replace_counter(conn, memory_id, aggregate.counter.as_ref()).await?;
    replace_counter_entries(conn, memory_id, &aggregate.counter_entries).await?;
    sqlx::query("DELETE FROM todo_reset_events WHERE memory_id = $1")
        .bind(memory_id)
        .execute(&mut *conn)
        .await?;
    replace_task_items(conn, memory_id, &aggregate.task_items).await?;
    replace_schedules(conn, memory_id, &aggregate.schedules).await?;
    insert_reset_events(conn, memory_id, &aggregate.reset_events).await?;
    replace_outgoing_links(conn, memory_id, &aggregate.outgoing_links, &mut report).await?;
    replace_space_memberships(conn, memory_id, &aggregate.space_memberships, &mut report).await?;
    replace_space_removals(conn, memory_id, &aggregate.space_removals, &mut report).await?;
    replace_space_layouts(conn, memory_id, &aggregate.space_layouts).await?;
    Ok(report)
}

async fn upsert_memory(conn: &mut SqliteConnection, memory: &MemoryRecord) -> ApplyResult<()> {
    sqlx::query(
        "INSERT INTO memories (id, type, title, body, description, source_url, source_kind,
                               payload_json, is_pinned, created_at, updated_at, deleted_at,
                               date_at, date_source)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)
         ON CONFLICT(id) DO UPDATE SET
           type = excluded.type, title = excluded.title, body = excluded.body,
           description = excluded.description, source_url = excluded.source_url,
           source_kind = excluded.source_kind, payload_json = excluded.payload_json,
           is_pinned = excluded.is_pinned, created_at = excluded.created_at,
           updated_at = excluded.updated_at, deleted_at = excluded.deleted_at,
           date_at = excluded.date_at, date_source = excluded.date_source",
    )
    .bind(&memory.id)
    .bind(&memory.kind)
    .bind(&memory.title)
    .bind(&memory.body)
    .bind(&memory.description)
    .bind(&memory.source_url)
    .bind(&memory.source_kind)
    .bind(&memory.payload_json)
    .bind(memory.is_pinned)
    .bind(memory.created_at)
    .bind(memory.updated_at)
    .bind(memory.deleted_at)
    .bind(memory.date_at)
    .bind(memory.date_source.as_str())
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn replace_tags(
    conn: &mut SqliteConnection,
    memory_id: &str,
    tags: &[TagRecord],
) -> ApplyResult<()> {
    sqlx::query("DELETE FROM memory_tags WHERE memory_id = $1")
        .bind(memory_id)
        .execute(&mut *conn)
        .await?;
    for tag in tags {
        sqlx::query(
            "INSERT OR IGNORE INTO memory_tags (memory_id, tag_name, tag_key, added_by, explicit, confidence, source)
             VALUES ($1, COALESCE($2, (SELECT tag_name FROM tag_meta WHERE tag_key = $3), $3), $3, $4, $5, $6, $7)",
        )
        .bind(memory_id)
        .bind(&tag.tag_name)
        .bind(&tag.tag_key)
        .bind(tag.added_by.as_str())
        .bind(tag.explicit)
        .bind(tag.confidence)
        .bind(&tag.source)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

async fn replace_removed_tags(
    conn: &mut SqliteConnection,
    memory_id: &str,
    removed: &[RemovedTagRecord],
) -> ApplyResult<()> {
    sqlx::query("DELETE FROM memory_removed_tags WHERE memory_id = $1")
        .bind(memory_id)
        .execute(&mut *conn)
        .await?;
    for tag in removed {
        sqlx::query(
            "INSERT INTO memory_removed_tags (memory_id, tag_key, removed_at) VALUES ($1, $2, $3)",
        )
        .bind(memory_id)
        .bind(&tag.tag_key)
        .bind(tag.removed_at)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

async fn ensure_files(
    conn: &mut SqliteConnection,
    files: &[FileRecord],
    report: &mut ApplyReport,
) -> ApplyResult<std::collections::HashMap<String, String>> {
    let mut ids = std::collections::HashMap::new();
    for file in files {
        let id = ensure_file(conn, file, report).await?;
        ids.insert(file.content_hash.clone(), id);
    }
    Ok(ids)
}

async fn ensure_file(
    conn: &mut SqliteConnection,
    file: &FileRecord,
    report: &mut ApplyReport,
) -> ApplyResult<String> {
    let existing: Option<String> =
        sqlx::query_scalar("SELECT id FROM attachments WHERE content_hash = $1")
            .bind(&file.content_hash)
            .fetch_optional(&mut *conn)
            .await?;
    if let Some(id) = existing {
        return Ok(id);
    }
    let id = new_local_id();
    sqlx::query(
        "INSERT INTO attachments (id, content_hash, mime_type, byte_size, width, height,
                                  original_name, storage_relpath, created_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(&id)
    .bind(&file.content_hash)
    .bind(&file.mime_type)
    .bind(file.byte_size)
    .bind(file.width)
    .bind(file.height)
    .bind(&file.original_name)
    .bind(attachment_relpath(&file.content_hash, &file.mime_type))
    .bind(file.created_at)
    .execute(&mut *conn)
    .await?;
    if let Some(thumbnail) = &file.thumbnail {
        sqlx::query(
            "INSERT INTO attachment_thumbs (attachment_id, mime_type, byte_size, width, height,
                                            storage_relpath)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(&id)
        .bind(&thumbnail.mime_type)
        .bind(thumbnail.byte_size)
        .bind(thumbnail.width)
        .bind(thumbnail.height)
        .bind(thumbnail_relpath(&file.content_hash))
        .execute(&mut *conn)
        .await?;
    }
    report.missing_file_hashes.push(file.content_hash.clone());
    Ok(id)
}

async fn replace_attachments(
    conn: &mut SqliteConnection,
    memory_id: &str,
    attachments: &[AttachmentRecord],
    file_ids: &std::collections::HashMap<String, String>,
) -> ApplyResult<()> {
    sqlx::query("DELETE FROM memory_attachments WHERE memory_id = $1")
        .bind(memory_id)
        .execute(&mut *conn)
        .await?;
    for attachment in attachments {
        sqlx::query(
            "INSERT INTO memory_attachments (memory_id, attachment_id, position, created_at)
             VALUES ($1, $2, $3, $4)",
        )
        .bind(memory_id)
        .bind(&file_ids[&attachment.content_hash])
        .bind(attachment.position)
        .bind(attachment.created_at)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

async fn replace_voice(
    conn: &mut SqliteConnection,
    memory_id: &str,
    voice: Option<&VoiceRecord>,
    file_ids: &std::collections::HashMap<String, String>,
) -> ApplyResult<()> {
    sqlx::query("DELETE FROM voice_meta WHERE memory_id = $1")
        .bind(memory_id)
        .execute(&mut *conn)
        .await?;
    let Some(voice) = voice else {
        return Ok(());
    };
    let attachment_id = voice
        .attachment_content_hash
        .as_ref()
        .map(|hash| &file_ids[hash]);
    sqlx::query(
        "INSERT INTO voice_meta (memory_id, attachment_id, duration_ms, sample_rate, channels,
                                 codec, source, transcript, transcript_status, waveform,
                                 created_at, updated_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
    )
    .bind(memory_id)
    .bind(attachment_id)
    .bind(voice.duration_ms)
    .bind(voice.sample_rate)
    .bind(voice.channels)
    .bind(&voice.codec)
    .bind(voice.source.as_str())
    .bind(&voice.transcript)
    .bind(&voice.transcript_status)
    .bind(&voice.waveform)
    .bind(voice.created_at)
    .bind(voice.updated_at)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn replace_signals(
    conn: &mut SqliteConnection,
    memory_id: &str,
    signals: &[SignalRecord],
) -> ApplyResult<()> {
    sqlx::query(
        "DELETE FROM memory_signals
         WHERE memory_id = $1 AND signal_type != 'embedding'
           AND id NOT IN (SELECT value FROM json_each($2))",
    )
    .bind(memory_id)
    .bind(json_ids(signals.iter().map(|s| &s.id)))
    .execute(&mut *conn)
    .await?;
    for signal in signals {
        let upsert = sqlx::query(
            "INSERT INTO memory_signals (id, memory_id, signal_type, producer, confidence,
                                         data_json, version, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
             ON CONFLICT(id) DO UPDATE SET
               signal_type = excluded.signal_type, producer = excluded.producer,
               confidence = excluded.confidence, data_json = excluded.data_json,
               version = excluded.version, created_at = excluded.created_at
             WHERE memory_signals.memory_id = excluded.memory_id",
        )
        .bind(&signal.id)
        .bind(memory_id)
        .bind(&signal.signal_type)
        .bind(&signal.producer)
        .bind(signal.confidence)
        .bind(&signal.data_json)
        .bind(&signal.version)
        .bind(signal.created_at)
        .execute(&mut *conn)
        .await?;
        expect_owned(upsert, "signal")?;
        replace_signal_children(conn, memory_id, signal).await?;
    }
    Ok(())
}

async fn replace_signal_children(
    conn: &mut SqliteConnection,
    memory_id: &str,
    signal: &SignalRecord,
) -> ApplyResult<()> {
    sqlx::query("DELETE FROM memory_colors WHERE signal_id = $1")
        .bind(&signal.id)
        .execute(&mut *conn)
        .await?;
    for color in &signal.colors {
        sqlx::query(
            "INSERT INTO memory_colors (memory_id, signal_id, lab_l, lab_a, lab_b, weight, hex_color)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(memory_id)
        .bind(&signal.id)
        .bind(color.lab_l)
        .bind(color.lab_a)
        .bind(color.lab_b)
        .bind(color.weight)
        .bind(&color.hex_color)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

async fn replace_todo(
    conn: &mut SqliteConnection,
    memory_id: &str,
    todo: Option<&TodoRecord>,
) -> ApplyResult<()> {
    sqlx::query("DELETE FROM todo_meta WHERE memory_id = $1")
        .bind(memory_id)
        .execute(&mut *conn)
        .await?;
    if let Some(todo) = todo {
        sqlx::query(
            "INSERT INTO todo_meta (memory_id, last_reset_at, created_at, updated_at)
             VALUES ($1, $2, $3, $4)",
        )
        .bind(memory_id)
        .bind(todo.last_reset_at)
        .bind(todo.created_at)
        .bind(todo.updated_at)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

async fn replace_counter(
    conn: &mut SqliteConnection,
    memory_id: &str,
    counter: Option<&CounterRecord>,
) -> ApplyResult<()> {
    sqlx::query("DELETE FROM counter_meta WHERE memory_id = $1")
        .bind(memory_id)
        .execute(&mut *conn)
        .await?;
    let Some(counter) = counter else {
        return Ok(());
    };
    sqlx::query(
        "INSERT INTO counter_meta (memory_id, kind, start_date, target_date, total_count,
                                   days_count, current_streak, best_streak, last_increment_date,
                                   timezone, text_color, glow_color, scene, continue_as_since,
                                   origin_kind, origin_start_date, origin_target_date,
                                   converted_at, created_at, updated_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17,
                 $18, $19, $20)",
    )
    .bind(memory_id)
    .bind(counter.kind.as_str())
    .bind(&counter.start_date)
    .bind(&counter.target_date)
    .bind(counter.total_count)
    .bind(counter.days_count)
    .bind(counter.current_streak)
    .bind(counter.best_streak)
    .bind(&counter.last_increment_date)
    .bind(&counter.timezone)
    .bind(&counter.text_color)
    .bind(&counter.glow_color)
    .bind(&counter.scene)
    .bind(counter.continue_as_since)
    .bind(counter.origin_kind.map(CounterKind::as_str))
    .bind(&counter.origin_start_date)
    .bind(&counter.origin_target_date)
    .bind(counter.converted_at)
    .bind(counter.created_at)
    .bind(counter.updated_at)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn replace_counter_entries(
    conn: &mut SqliteConnection,
    memory_id: &str,
    entries: &[CounterEntryRecord],
) -> ApplyResult<()> {
    sqlx::query("DELETE FROM counter_entries WHERE memory_id = $1")
        .bind(memory_id)
        .execute(&mut *conn)
        .await?;
    for entry in entries {
        sqlx::query(
            "INSERT INTO counter_entries (id, memory_id, entry_date, increment_count, note,
                                          created_at, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(&entry.id)
        .bind(memory_id)
        .bind(&entry.entry_date)
        .bind(entry.increment_count)
        .bind(&entry.note)
        .bind(entry.created_at)
        .bind(entry.updated_at)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

async fn replace_task_items(
    conn: &mut SqliteConnection,
    memory_id: &str,
    items: &[TaskItemRecord],
) -> ApplyResult<()> {
    sqlx::query(
        "DELETE FROM memory_task_items
         WHERE memory_id = $1 AND id NOT IN (SELECT value FROM json_each($2))",
    )
    .bind(memory_id)
    .bind(json_ids(items.iter().map(|i| &i.id)))
    .execute(&mut *conn)
    .await?;
    for item in items {
        let upsert = sqlx::query(
            "INSERT INTO memory_task_items (id, memory_id, position, text, state, comment,
                                            deleted_at, last_transition_at, last_reset_at,
                                            completed_count, created_at, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
             ON CONFLICT(id) DO UPDATE SET
               position = excluded.position, text = excluded.text, state = excluded.state,
               comment = excluded.comment, deleted_at = excluded.deleted_at,
               last_transition_at = excluded.last_transition_at,
               last_reset_at = excluded.last_reset_at,
               completed_count = excluded.completed_count, created_at = excluded.created_at,
               updated_at = excluded.updated_at
             WHERE memory_task_items.memory_id = excluded.memory_id",
        )
        .bind(&item.id)
        .bind(memory_id)
        .bind(item.position)
        .bind(&item.text)
        .bind(item.state.as_str())
        .bind(&item.comment)
        .bind(item.deleted_at)
        .bind(item.last_transition_at)
        .bind(item.last_reset_at)
        .bind(item.completed_count)
        .bind(item.created_at)
        .bind(item.updated_at)
        .execute(&mut *conn)
        .await?;
        expect_owned(upsert, "task item")?;
    }
    Ok(())
}

async fn replace_schedules(
    conn: &mut SqliteConnection,
    memory_id: &str,
    schedules: &[ScheduleRecord],
) -> ApplyResult<()> {
    sqlx::query(
        "DELETE FROM memory_schedules
         WHERE memory_id = $1 AND id NOT IN (SELECT value FROM json_each($2))",
    )
    .bind(memory_id)
    .bind(json_ids(schedules.iter().map(|s| &s.id)))
    .execute(&mut *conn)
    .await?;
    for schedule in schedules {
        upsert_schedule(conn, memory_id, schedule).await?;
        replace_schedule_days(conn, schedule).await?;
        replace_schedule_targets(conn, schedule).await?;
        for occurrence in &schedule.occurrences {
            upsert_occurrence(conn, memory_id, &schedule.id, occurrence).await?;
        }
    }
    Ok(())
}

async fn upsert_schedule(
    conn: &mut SqliteConnection,
    memory_id: &str,
    schedule: &ScheduleRecord,
) -> ApplyResult<()> {
    let upsert = sqlx::query(
        "INSERT INTO memory_schedules (
           id, memory_id, kind, enabled, mode, once_at, freq, time_mode, hour, minute,
           day_section, timezone, content_mode, custom_title, custom_body, channel, action_set,
           horizon_until, repeat_unit, repeat_interval, anchor_at, monthly_mode, nth_week,
           nth_weekday, end_mode, end_at, end_count, remind_before_minutes, created_at, updated_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17,
                 $18, $19, $20, $21, $22, $23, $24, $25, $26, $27, $28, $29, $30)
         ON CONFLICT(id) DO UPDATE SET
           kind = excluded.kind, enabled = excluded.enabled, mode = excluded.mode,
           once_at = excluded.once_at, freq = excluded.freq, time_mode = excluded.time_mode,
           hour = excluded.hour, minute = excluded.minute, day_section = excluded.day_section,
           timezone = excluded.timezone, content_mode = excluded.content_mode,
           custom_title = excluded.custom_title, custom_body = excluded.custom_body,
           channel = excluded.channel, action_set = excluded.action_set,
           horizon_until = excluded.horizon_until, repeat_unit = excluded.repeat_unit,
           repeat_interval = excluded.repeat_interval, anchor_at = excluded.anchor_at,
           monthly_mode = excluded.monthly_mode, nth_week = excluded.nth_week,
           nth_weekday = excluded.nth_weekday, end_mode = excluded.end_mode,
           end_at = excluded.end_at, end_count = excluded.end_count,
           remind_before_minutes = excluded.remind_before_minutes,
           created_at = excluded.created_at, updated_at = excluded.updated_at
         WHERE memory_schedules.memory_id = excluded.memory_id",
    )
    .bind(&schedule.id)
    .bind(memory_id)
    .bind(schedule.kind.as_str())
    .bind(schedule.enabled)
    .bind(schedule.mode.as_str())
    .bind(schedule.once_at)
    .bind(schedule.freq.map(ScheduleFrequency::as_str))
    .bind(schedule.time_mode.map(TimeMode::as_str))
    .bind(schedule.hour)
    .bind(schedule.minute)
    .bind(schedule.day_section.map(DaySection::as_str))
    .bind(&schedule.timezone)
    .bind(schedule.content_mode.as_str())
    .bind(&schedule.custom_title)
    .bind(&schedule.custom_body)
    .bind(&schedule.channel)
    .bind(&schedule.action_set)
    .bind(schedule.horizon_until)
    .bind(schedule.repeat_unit.map(RepeatUnit::as_str))
    .bind(schedule.repeat_interval)
    .bind(schedule.anchor_at)
    .bind(schedule.monthly_mode.map(MonthlyMode::as_str))
    .bind(schedule.nth_week)
    .bind(schedule.nth_weekday)
    .bind(schedule.end_mode.as_str())
    .bind(schedule.end_at)
    .bind(schedule.end_count)
    .bind(schedule.remind_before_minutes)
    .bind(schedule.created_at)
    .bind(schedule.updated_at)
    .execute(&mut *conn)
    .await?;
    expect_owned(upsert, "schedule")
}

async fn replace_schedule_days(
    conn: &mut SqliteConnection,
    schedule: &ScheduleRecord,
) -> ApplyResult<()> {
    sqlx::query("DELETE FROM schedule_days WHERE schedule_id = $1")
        .bind(&schedule.id)
        .execute(&mut *conn)
        .await?;
    for day in &schedule.days {
        sqlx::query(
            "INSERT INTO schedule_days (id, schedule_id, weekday, month, monthday)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(&day.id)
        .bind(&schedule.id)
        .bind(day.weekday)
        .bind(day.month)
        .bind(day.monthday)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

async fn replace_schedule_targets(
    conn: &mut SqliteConnection,
    schedule: &ScheduleRecord,
) -> ApplyResult<()> {
    sqlx::query("DELETE FROM schedule_targets WHERE schedule_id = $1")
        .bind(&schedule.id)
        .execute(&mut *conn)
        .await?;
    for target in &schedule.targets {
        sqlx::query(
            "INSERT INTO schedule_targets (schedule_id, target_scope, task_item_id)
             VALUES ($1, $2, $3)",
        )
        .bind(&schedule.id)
        .bind(target.target_scope.as_str())
        .bind(&target.task_item_id)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

async fn upsert_occurrence(
    conn: &mut SqliteConnection,
    memory_id: &str,
    schedule_id: &str,
    occurrence: &OccurrenceRecord,
) -> ApplyResult<()> {
    let upsert = sqlx::query(
        "INSERT INTO schedule_occurrences (id, schedule_id, memory_id, kind, fire_at, status,
                                           created_at)
         VALUES ($1, $2, $3, $4, $5, 'cancelled', $6)
         ON CONFLICT(id) DO UPDATE SET
           schedule_id = excluded.schedule_id, kind = excluded.kind,
           fire_at = excluded.fire_at, created_at = excluded.created_at
         WHERE schedule_occurrences.memory_id = excluded.memory_id",
    )
    .bind(&occurrence.id)
    .bind(schedule_id)
    .bind(memory_id)
    .bind(&occurrence.kind)
    .bind(occurrence.fire_at)
    .bind(occurrence.created_at)
    .execute(&mut *conn)
    .await?;
    expect_owned(upsert, "occurrence")
}

async fn insert_reset_events(
    conn: &mut SqliteConnection,
    memory_id: &str,
    events: &[ResetEventRecord],
) -> ApplyResult<()> {
    for event in events {
        sqlx::query(
            "INSERT INTO todo_reset_events (id, memory_id, target_scope, source, schedule_id,
                                            occurrence_id, reset_at, comment, created_at,
                                            updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(&event.id)
        .bind(memory_id)
        .bind(event.target_scope.as_str())
        .bind(event.source.as_str())
        .bind(&event.schedule_id)
        .bind(&event.occurrence_id)
        .bind(event.reset_at)
        .bind(&event.comment)
        .bind(event.created_at)
        .bind(event.updated_at)
        .execute(&mut *conn)
        .await?;
        for task in &event.tasks {
            sqlx::query(
                "INSERT INTO todo_reset_event_tasks (event_id, task_item_id, memory_id,
                                                     previous_state, task_comment)
                 VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(&event.id)
            .bind(&task.task_item_id)
            .bind(memory_id)
            .bind(task.previous_state.as_str())
            .bind(&task.task_comment)
            .execute(&mut *conn)
            .await?;
        }
    }
    Ok(())
}

pub async fn apply_outgoing_links(
    conn: &mut SqliteConnection,
    memory_id: &str,
    links: &[LinkRecord],
) -> ApplyResult<ApplyReport> {
    let mut report = ApplyReport::default();
    replace_outgoing_links(conn, memory_id, links, &mut report).await?;
    Ok(report)
}

async fn replace_outgoing_links(
    conn: &mut SqliteConnection,
    memory_id: &str,
    links: &[LinkRecord],
    report: &mut ApplyReport,
) -> ApplyResult<()> {
    sqlx::query("DELETE FROM memory_links WHERE source_memory_id = $1")
        .bind(memory_id)
        .execute(&mut *conn)
        .await?;
    for link in links {
        let target_exists: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM memories WHERE id = $1)")
                .bind(&link.target_memory_id)
                .fetch_one(&mut *conn)
                .await?;
        if !target_exists {
            report
                .unresolved_link_targets
                .push(link.target_memory_id.clone());
            continue;
        }
        sqlx::query(
            "INSERT INTO memory_links (id, source_memory_id, target_memory_id, link_type, label,
                                       created_at, updated_at, deleted_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(&link.id)
        .bind(memory_id)
        .bind(&link.target_memory_id)
        .bind(&link.link_type)
        .bind(&link.label)
        .bind(link.created_at)
        .bind(link.updated_at)
        .bind(link.deleted_at)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

async fn space_exists(conn: &mut SqliteConnection, space_id: &str) -> ApplyResult<bool> {
    Ok(
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM spaces WHERE id = $1)")
            .bind(space_id)
            .fetch_one(&mut *conn)
            .await?,
    )
}

async fn replace_space_memberships(
    conn: &mut SqliteConnection,
    memory_id: &str,
    memberships: &[SpaceMembershipRecord],
    report: &mut ApplyReport,
) -> ApplyResult<()> {
    sqlx::query("DELETE FROM space_memories WHERE memory_id = $1")
        .bind(memory_id)
        .execute(&mut *conn)
        .await?;
    for membership in memberships {
        if !space_exists(conn, &membership.space_id).await? {
            report
                .unresolved_space_ids
                .push(membership.space_id.clone());
            continue;
        }
        sqlx::query(
            "INSERT INTO space_memories (space_id, memory_id, position, added_at)
             VALUES ($1, $2, $3, $4)",
        )
        .bind(&membership.space_id)
        .bind(memory_id)
        .bind(membership.position)
        .bind(membership.added_at)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

async fn replace_space_removals(
    conn: &mut SqliteConnection,
    memory_id: &str,
    removals: &[SpaceRemovalRecord],
    report: &mut ApplyReport,
) -> ApplyResult<()> {
    sqlx::query("DELETE FROM space_memory_removals WHERE memory_id = ?")
        .bind(memory_id)
        .execute(&mut *conn)
        .await?;
    for removal in removals {
        if !space_exists(conn, &removal.space_id).await? {
            report.unresolved_space_ids.push(removal.space_id.clone());
            continue;
        }
        sqlx::query(
            "INSERT INTO space_memory_removals(space_id, memory_id, removed_at) VALUES (?, ?, ?)",
        )
        .bind(&removal.space_id)
        .bind(memory_id)
        .bind(removal.removed_at)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

async fn replace_space_layouts(
    conn: &mut SqliteConnection,
    memory_id: &str,
    layouts: &[SpaceLayoutRecord],
) -> ApplyResult<()> {
    sqlx::query("DELETE FROM space_memory_layouts WHERE memory_id = $1")
        .bind(memory_id)
        .execute(&mut *conn)
        .await?;
    for layout in layouts {
        if !space_exists(conn, &layout.space_id).await? {
            continue;
        }
        sqlx::query(
            "INSERT INTO space_memory_layouts (space_id, memory_id, x, y, is_pinned, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(&layout.space_id)
        .bind(memory_id)
        .bind(layout.x)
        .bind(layout.y)
        .bind(layout.is_pinned)
        .bind(layout.updated_at)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

pub async fn apply_space_descriptor(
    conn: &mut SqliteConnection,
    descriptor: &SpaceDescriptorV1,
) -> ApplyResult<ApplyReport> {
    descriptor.validate()?;
    require_foreign_keys(conn).await?;
    let slug_owner: Option<String> =
        sqlx::query_scalar("SELECT id FROM spaces WHERE slug = $1 AND id != $2")
            .bind(&descriptor.slug)
            .bind(&descriptor.id)
            .fetch_optional(&mut *conn)
            .await?;
    if let Some(local_space_id) = slug_owner {
        return Err(AggregateError::SlugTaken {
            slug: descriptor.slug.clone(),
            local_space_id,
        });
    }

    let mut report = ApplyReport::default();
    let image_id = match &descriptor.image {
        Some(file) => Some(ensure_file(conn, file, &mut report).await?),
        None => None,
    };
    sqlx::query(
        "INSERT INTO spaces (id, name, slug, query_string, icon, image_attachment_id,
                             created_at, updated_at, hide_from_dashboard, backdrop)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
         ON CONFLICT(id) DO UPDATE SET
           name = excluded.name, slug = excluded.slug, query_string = excluded.query_string,
           icon = excluded.icon, image_attachment_id = excluded.image_attachment_id,
           created_at = excluded.created_at, updated_at = excluded.updated_at,
           hide_from_dashboard = excluded.hide_from_dashboard, backdrop = excluded.backdrop",
    )
    .bind(&descriptor.id)
    .bind(&descriptor.name)
    .bind(&descriptor.slug)
    .bind(&descriptor.query_string)
    .bind(&descriptor.icon)
    .bind(image_id)
    .bind(descriptor.created_at)
    .bind(descriptor.updated_at)
    .bind(descriptor.hide_from_dashboard)
    .bind(descriptor.backdrop.as_deref().unwrap_or("field"))
    .execute(&mut *conn)
    .await?;
    sqlx::query("DELETE FROM space_locked_tags WHERE space_id = $1")
        .bind(&descriptor.id)
        .execute(&mut *conn)
        .await?;
    for locked_key in &descriptor.locked_tags {
        sqlx::query(
            "INSERT OR IGNORE INTO space_locked_tags (space_id, tag_name, tag_key)
             VALUES ($1, COALESCE((SELECT tag_name FROM tag_meta WHERE tag_key = $2), $2), $2)",
        )
        .bind(&descriptor.id)
        .bind(locked_key)
        .execute(&mut *conn)
        .await?;
    }
    Ok(report)
}

pub async fn apply_tag_descriptor(
    conn: &mut SqliteConnection,
    descriptor: &TagDescriptorV1,
) -> ApplyResult<()> {
    descriptor.validate()?;
    sqlx::query(
        "INSERT INTO tag_meta (tag_name, color, icon, system_behavior, tag_key) VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT(tag_key) DO UPDATE SET
           tag_name = excluded.tag_name, color = excluded.color, icon = excluded.icon,
           system_behavior = excluded.system_behavior",
    )
    .bind(&descriptor.tag_name)
    .bind(&descriptor.color)
    .bind(&descriptor.icon)
    .bind(&descriptor.system_behavior)
    .bind(&descriptor.tag_key)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn replace_pdf_annotations(
    conn: &mut SqliteConnection,
    memory_id: &str,
    layers: &[PdfAnnotationRecord],
    ids: &std::collections::HashMap<String, String>,
) -> Result<(), AggregateError> {
    for layer in layers {
        sqlx::query("INSERT INTO memory_pdf_annotations (memory_id, original_attachment_id, layer_attachment_id) VALUES ($1, $2, $3)")
            .bind(memory_id).bind(&ids[&layer.original_content_hash]).bind(&ids[&layer.layer_content_hash]).execute(&mut *conn).await?;
    }
    Ok(())
}
