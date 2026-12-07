use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqliteConnection};

use super::error::AggregateError;
use super::model::*;
use super::package::EMBEDDING_SIGNAL_TYPE;

type ReadResult<T> = Result<T, AggregateError>;

fn enum_value<T>(text: &str, parse: fn(&str) -> Option<T>, what: &str) -> ReadResult<T> {
    parse(text).ok_or_else(|| AggregateError::invalid(format!("{what} {text:?} is not known")))
}

fn optional_enum<T>(
    text: Option<String>,
    parse: fn(&str) -> Option<T>,
    what: &str,
) -> ReadResult<Option<T>> {
    text.map(|text| enum_value(&text, parse, what)).transpose()
}

pub async fn read_memory_aggregate(
    conn: &mut SqliteConnection,
    memory_id: &str,
) -> ReadResult<Option<MemoryAggregateV1>> {
    let Some(memory) = read_memory(conn, memory_id).await? else {
        return Ok(None);
    };
    let attachments = read_attachments(conn, memory_id).await?;
    let voice = read_voice(conn, memory_id).await?;
    let pdf_annotations = if attachments.is_empty() {
        Vec::new()
    } else {
        read_pdf_annotations(conn, memory_id).await?
    };
    let files = read_files(conn, &attachments, voice.as_ref(), &pdf_annotations).await?;
    let schedules = read_schedules(conn, memory_id).await?;

    Ok(Some(MemoryAggregateV1 {
        memory,
        tags: read_tags(conn, memory_id).await?,
        removed_tags: read_removed_tags(conn, memory_id).await?,
        files,
        attachments,
        pdf_annotations,
        voice,
        signals: read_signals(conn, memory_id).await?,
        todo: read_todo(conn, memory_id).await?,
        task_items: read_task_items(conn, memory_id).await?,
        counter: read_counter(conn, memory_id).await?,
        counter_entries: read_counter_entries(conn, memory_id).await?,
        schedules,
        reset_events: read_reset_events(conn, memory_id).await?,
        outgoing_links: read_outgoing_links(conn, memory_id).await?,
        space_memberships: read_space_memberships(conn, memory_id).await?,
        space_layouts: read_space_layouts(conn, memory_id).await?,
        space_removals: read_space_removals(conn, memory_id).await?,
    }))
}

async fn read_memory(
    conn: &mut SqliteConnection,
    memory_id: &str,
) -> ReadResult<Option<MemoryRecord>> {
    let row = sqlx::query(
        "SELECT id, type, title, body, description, source_url, source_kind, payload_json,
                is_pinned, created_at, updated_at, deleted_at, date_at, date_source
         FROM memories WHERE id = $1",
    )
    .bind(memory_id)
    .fetch_optional(&mut *conn)
    .await?;
    row.map(|row| {
        Ok(MemoryRecord {
            id: row.try_get("id")?,
            kind: row.try_get("type")?,
            title: row.try_get("title")?,
            body: row.try_get("body")?,
            description: row.try_get("description")?,
            source_url: row.try_get("source_url")?,
            source_kind: row.try_get("source_kind")?,
            payload_json: row.try_get("payload_json")?,
            is_pinned: row.try_get::<i64, _>("is_pinned")? != 0,
            created_at: row.try_get("created_at")?,
            updated_at: row.try_get("updated_at")?,
            deleted_at: row.try_get("deleted_at")?,
            date_at: row.try_get("date_at")?,
            date_source: enum_value(
                &row.try_get::<String, _>("date_source")?,
                DateSource::parse,
                "date source",
            )?,
        })
    })
    .transpose()
}

async fn read_tags(conn: &mut SqliteConnection, memory_id: &str) -> ReadResult<Vec<TagRecord>> {
    let rows = sqlx::query(
        "SELECT tag_key, tag_name, added_by, explicit, confidence, source FROM memory_tags
         WHERE memory_id = $1 ORDER BY tag_key",
    )
    .bind(memory_id)
    .fetch_all(&mut *conn)
    .await?;
    rows.iter()
        .map(|row| {
            let added_by = enum_value(
                &row.try_get::<String, _>("added_by")?,
                TagOrigin::parse,
                "tag origin",
            )?;
            let carries_name = added_by == TagOrigin::Auto;
            Ok(TagRecord {
                tag_key: row.try_get("tag_key")?,
                tag_name: if carries_name {
                    Some(row.try_get("tag_name")?)
                } else {
                    None
                },
                added_by,
                explicit: row.try_get::<i64, _>("explicit")? == 1,
                confidence: row.try_get("confidence")?,
                source: row.try_get("source")?,
            })
        })
        .collect()
}

async fn read_removed_tags(
    conn: &mut SqliteConnection,
    memory_id: &str,
) -> ReadResult<Vec<RemovedTagRecord>> {
    let rows = sqlx::query(
        "SELECT tag_key, removed_at FROM memory_removed_tags WHERE memory_id = $1 ORDER BY tag_key",
    )
    .bind(memory_id)
    .fetch_all(&mut *conn)
    .await?;
    rows.iter()
        .map(|row| {
            Ok(RemovedTagRecord {
                tag_key: row.try_get("tag_key")?,
                removed_at: row.try_get("removed_at")?,
            })
        })
        .collect()
}

async fn read_attachments(
    conn: &mut SqliteConnection,
    memory_id: &str,
) -> ReadResult<Vec<AttachmentRecord>> {
    let rows = sqlx::query(
        "SELECT a.content_hash AS content_hash, ma.position AS position, ma.created_at AS created_at
         FROM memory_attachments ma JOIN attachments a ON a.id = ma.attachment_id
         WHERE ma.memory_id = $1 ORDER BY a.content_hash",
    )
    .bind(memory_id)
    .fetch_all(&mut *conn)
    .await?;
    rows.iter()
        .map(|row| {
            Ok(AttachmentRecord {
                content_hash: row.try_get("content_hash")?,
                position: row.try_get("position")?,
                created_at: row.try_get("created_at")?,
            })
        })
        .collect()
}

async fn read_voice(
    conn: &mut SqliteConnection,
    memory_id: &str,
) -> ReadResult<Option<VoiceRecord>> {
    let row = sqlx::query(
        "SELECT a.content_hash AS attachment_content_hash, v.duration_ms, v.sample_rate,
                v.channels, v.codec, v.source, v.transcript, v.transcript_status, v.waveform,
                v.created_at, v.updated_at
         FROM voice_meta v LEFT JOIN attachments a ON a.id = v.attachment_id
         WHERE v.memory_id = $1",
    )
    .bind(memory_id)
    .fetch_optional(&mut *conn)
    .await?;
    row.map(|row| {
        let source: String = row.try_get("source")?;
        Ok(VoiceRecord {
            attachment_content_hash: row.try_get("attachment_content_hash")?,
            duration_ms: row.try_get("duration_ms")?,
            sample_rate: row.try_get("sample_rate")?,
            channels: row.try_get("channels")?,
            codec: row.try_get("codec")?,
            source: enum_value(&source, VoiceSource::parse, "voice source")?,
            transcript: row.try_get("transcript")?,
            transcript_status: row.try_get("transcript_status")?,
            waveform: row.try_get("waveform")?,
            created_at: row.try_get("created_at")?,
            updated_at: row.try_get("updated_at")?,
        })
    })
    .transpose()
}

pub async fn read_file_by_attachment_id(
    conn: &mut SqliteConnection,
    attachment_id: &str,
) -> ReadResult<Option<FileRecord>> {
    read_file_where(conn, "a.id", attachment_id).await
}

async fn read_file_by_hash(
    conn: &mut SqliteConnection,
    content_hash: &str,
) -> ReadResult<Option<FileRecord>> {
    read_file_where(conn, "a.content_hash", content_hash).await
}

async fn read_file_where(
    conn: &mut SqliteConnection,
    column: &str,
    value: &str,
) -> ReadResult<Option<FileRecord>> {
    let sql = format!(
        "SELECT a.content_hash, a.mime_type, a.byte_size, a.width, a.height, a.original_name,
                a.created_at, t.mime_type AS thumb_mime_type, t.byte_size AS thumb_byte_size,
                t.width AS thumb_width, t.height AS thumb_height
         FROM attachments a LEFT JOIN attachment_thumbs t ON t.attachment_id = a.id
         WHERE {column} = $1"
    );
    let row = sqlx::query(&sql)
        .bind(value)
        .fetch_optional(&mut *conn)
        .await?;
    row.map(|row| file_from_row(&row)).transpose()
}

fn file_from_row(row: &SqliteRow) -> ReadResult<FileRecord> {
    let thumb_mime_type: Option<String> = row.try_get("thumb_mime_type")?;
    let thumbnail = match thumb_mime_type {
        Some(mime_type) => Some(FileThumbnailRecord {
            mime_type,
            byte_size: row.try_get("thumb_byte_size")?,
            width: row.try_get("thumb_width")?,
            height: row.try_get("thumb_height")?,
        }),
        None => None,
    };
    Ok(FileRecord {
        content_hash: row.try_get("content_hash")?,
        mime_type: row.try_get("mime_type")?,
        byte_size: row.try_get("byte_size")?,
        width: row.try_get("width")?,
        height: row.try_get("height")?,
        original_name: row.try_get("original_name")?,
        created_at: row.try_get("created_at")?,
        thumbnail,
    })
}

async fn read_files(
    conn: &mut SqliteConnection,
    attachments: &[AttachmentRecord],
    voice: Option<&VoiceRecord>,
    pdf_annotations: &[PdfAnnotationRecord],
) -> ReadResult<Vec<FileRecord>> {
    let mut hashes: Vec<&String> = attachments
        .iter()
        .map(|a| &a.content_hash)
        .chain(voice.and_then(|v| v.attachment_content_hash.as_ref()))
        .chain(
            pdf_annotations
                .iter()
                .map(|layer| &layer.layer_content_hash),
        )
        .collect();
    hashes.sort();
    hashes.dedup();
    let mut files = Vec::with_capacity(hashes.len());
    for hash in hashes {
        let file = read_file_by_hash(conn, hash)
            .await?
            .ok_or_else(|| AggregateError::invalid("attachment file row vanished during read"))?;
        files.push(file);
    }
    Ok(files)
}

async fn read_signals(
    conn: &mut SqliteConnection,
    memory_id: &str,
) -> ReadResult<Vec<SignalRecord>> {
    let rows = sqlx::query(
        "SELECT id, signal_type, producer, confidence, data_json, version, created_at
         FROM memory_signals WHERE memory_id = $1 AND signal_type != $2 ORDER BY id",
    )
    .bind(memory_id)
    .bind(EMBEDDING_SIGNAL_TYPE)
    .fetch_all(&mut *conn)
    .await?;
    let mut signals = Vec::with_capacity(rows.len());
    for row in &rows {
        let id: String = row.try_get("id")?;
        signals.push(SignalRecord {
            colors: read_colors(conn, memory_id, &id).await?,
            id,
            signal_type: row.try_get("signal_type")?,
            producer: row.try_get("producer")?,
            confidence: row.try_get("confidence")?,
            data_json: row.try_get("data_json")?,
            version: row.try_get("version")?,
            created_at: row.try_get("created_at")?,
        });
    }
    Ok(signals)
}

async fn read_colors(
    conn: &mut SqliteConnection,
    memory_id: &str,
    signal_id: &str,
) -> ReadResult<Vec<ColorRecord>> {
    let rows = sqlx::query(
        "SELECT lab_l, lab_a, lab_b, weight, hex_color FROM memory_colors
         WHERE memory_id = $1 AND signal_id = $2 ORDER BY lab_l, lab_a, lab_b",
    )
    .bind(memory_id)
    .bind(signal_id)
    .fetch_all(&mut *conn)
    .await?;
    rows.iter()
        .map(|row| {
            Ok(ColorRecord {
                lab_l: row.try_get("lab_l")?,
                lab_a: row.try_get("lab_a")?,
                lab_b: row.try_get("lab_b")?,
                weight: row.try_get("weight")?,
                hex_color: row.try_get("hex_color")?,
            })
        })
        .collect()
}

async fn read_todo(conn: &mut SqliteConnection, memory_id: &str) -> ReadResult<Option<TodoRecord>> {
    let row = sqlx::query(
        "SELECT last_reset_at, created_at, updated_at FROM todo_meta WHERE memory_id = $1",
    )
    .bind(memory_id)
    .fetch_optional(&mut *conn)
    .await?;
    row.map(|row| {
        Ok(TodoRecord {
            last_reset_at: row.try_get("last_reset_at")?,
            created_at: row.try_get("created_at")?,
            updated_at: row.try_get("updated_at")?,
        })
    })
    .transpose()
}

async fn read_task_items(
    conn: &mut SqliteConnection,
    memory_id: &str,
) -> ReadResult<Vec<TaskItemRecord>> {
    let rows = sqlx::query(
        "SELECT id, position, text, state, comment, deleted_at, last_transition_at,
                last_reset_at, completed_count, created_at, updated_at
         FROM memory_task_items WHERE memory_id = $1 ORDER BY position, id",
    )
    .bind(memory_id)
    .fetch_all(&mut *conn)
    .await?;
    rows.iter()
        .map(|row| {
            let state: String = row.try_get("state")?;
            Ok(TaskItemRecord {
                id: row.try_get("id")?,
                position: row.try_get("position")?,
                text: row.try_get("text")?,
                state: enum_value(&state, TaskState::parse, "task state")?,
                comment: row.try_get("comment")?,
                deleted_at: row.try_get("deleted_at")?,
                last_transition_at: row.try_get("last_transition_at")?,
                last_reset_at: row.try_get("last_reset_at")?,
                completed_count: row.try_get("completed_count")?,
                created_at: row.try_get("created_at")?,
                updated_at: row.try_get("updated_at")?,
            })
        })
        .collect()
}

async fn read_counter(
    conn: &mut SqliteConnection,
    memory_id: &str,
) -> ReadResult<Option<CounterRecord>> {
    let row = sqlx::query(
        "SELECT kind, start_date, target_date, total_count, days_count, current_streak,
                best_streak, last_increment_date, timezone, text_color, glow_color, scene,
                continue_as_since, origin_kind, origin_start_date, origin_target_date,
                converted_at, created_at, updated_at
         FROM counter_meta WHERE memory_id = $1",
    )
    .bind(memory_id)
    .fetch_optional(&mut *conn)
    .await?;
    row.map(|row| {
        let kind: String = row.try_get("kind")?;
        let origin_kind: Option<String> = row.try_get("origin_kind")?;
        Ok(CounterRecord {
            kind: enum_value(&kind, CounterKind::parse, "counter kind")?,
            origin_kind: origin_kind
                .map(|value| enum_value(&value, CounterKind::parse, "counter origin kind"))
                .transpose()?,
            start_date: row.try_get("start_date")?,
            target_date: row.try_get("target_date")?,
            total_count: row.try_get("total_count")?,
            days_count: row.try_get("days_count")?,
            current_streak: row.try_get("current_streak")?,
            best_streak: row.try_get("best_streak")?,
            last_increment_date: row.try_get("last_increment_date")?,
            timezone: row.try_get("timezone")?,
            text_color: row.try_get("text_color")?,
            glow_color: row.try_get("glow_color")?,
            scene: row.try_get("scene")?,
            continue_as_since: row.try_get("continue_as_since")?,
            origin_start_date: row.try_get("origin_start_date")?,
            origin_target_date: row.try_get("origin_target_date")?,
            converted_at: row.try_get("converted_at")?,
            created_at: row.try_get("created_at")?,
            updated_at: row.try_get("updated_at")?,
        })
    })
    .transpose()
}

async fn read_counter_entries(
    conn: &mut SqliteConnection,
    memory_id: &str,
) -> ReadResult<Vec<CounterEntryRecord>> {
    let rows = sqlx::query(
        "SELECT id, entry_date, increment_count, note, created_at, updated_at
         FROM counter_entries WHERE memory_id = $1 ORDER BY entry_date, id",
    )
    .bind(memory_id)
    .fetch_all(&mut *conn)
    .await?;
    rows.iter()
        .map(|row| {
            Ok(CounterEntryRecord {
                id: row.try_get("id")?,
                entry_date: row.try_get("entry_date")?,
                increment_count: row.try_get("increment_count")?,
                note: row.try_get("note")?,
                created_at: row.try_get("created_at")?,
                updated_at: row.try_get("updated_at")?,
            })
        })
        .collect()
}

async fn read_schedules(
    conn: &mut SqliteConnection,
    memory_id: &str,
) -> ReadResult<Vec<ScheduleRecord>> {
    let rows = sqlx::query(
        "SELECT id, kind, enabled, mode, once_at, freq, time_mode, hour, minute, day_section,
                timezone, content_mode, custom_title, custom_body, channel, action_set,
                horizon_until, repeat_unit, repeat_interval, anchor_at, monthly_mode, nth_week,
                nth_weekday, end_mode, end_at, end_count, remind_before_minutes,
                created_at, updated_at
         FROM memory_schedules WHERE memory_id = $1 ORDER BY id",
    )
    .bind(memory_id)
    .fetch_all(&mut *conn)
    .await?;
    let mut schedules = Vec::with_capacity(rows.len());
    for row in &rows {
        let id: String = row.try_get("id")?;
        let kind: String = row.try_get("kind")?;
        let mode: String = row.try_get("mode")?;
        let content_mode: String = row.try_get("content_mode")?;
        let end_mode: String = row.try_get("end_mode")?;
        schedules.push(ScheduleRecord {
            days: read_schedule_days(conn, &id).await?,
            targets: read_schedule_targets(conn, &id).await?,
            occurrences: read_referenced_occurrences(conn, memory_id, &id).await?,
            kind: enum_value(&kind, ScheduleKind::parse, "schedule kind")?,
            enabled: row.try_get::<i64, _>("enabled")? != 0,
            mode: enum_value(&mode, ScheduleMode::parse, "schedule mode")?,
            once_at: row.try_get("once_at")?,
            freq: optional_enum(row.try_get("freq")?, ScheduleFrequency::parse, "frequency")?,
            time_mode: optional_enum(row.try_get("time_mode")?, TimeMode::parse, "time mode")?,
            hour: row.try_get("hour")?,
            minute: row.try_get("minute")?,
            day_section: optional_enum(
                row.try_get("day_section")?,
                DaySection::parse,
                "day section",
            )?,
            timezone: row.try_get("timezone")?,
            content_mode: enum_value(&content_mode, ContentMode::parse, "content mode")?,
            custom_title: row.try_get("custom_title")?,
            custom_body: row.try_get("custom_body")?,
            channel: row.try_get("channel")?,
            action_set: row.try_get("action_set")?,
            horizon_until: row.try_get("horizon_until")?,
            repeat_unit: optional_enum(
                row.try_get("repeat_unit")?,
                RepeatUnit::parse,
                "repeat unit",
            )?,
            repeat_interval: row.try_get("repeat_interval")?,
            anchor_at: row.try_get("anchor_at")?,
            monthly_mode: optional_enum(
                row.try_get("monthly_mode")?,
                MonthlyMode::parse,
                "monthly mode",
            )?,
            nth_week: row.try_get("nth_week")?,
            nth_weekday: row.try_get("nth_weekday")?,
            end_mode: enum_value(&end_mode, EndMode::parse, "end mode")?,
            end_at: row.try_get("end_at")?,
            end_count: row.try_get("end_count")?,
            remind_before_minutes: row.try_get("remind_before_minutes")?,
            created_at: row.try_get("created_at")?,
            updated_at: row.try_get("updated_at")?,
            id,
        });
    }
    Ok(schedules)
}

async fn read_schedule_days(
    conn: &mut SqliteConnection,
    schedule_id: &str,
) -> ReadResult<Vec<ScheduleDayRecord>> {
    let rows = sqlx::query(
        "SELECT id, weekday, month, monthday FROM schedule_days WHERE schedule_id = $1
         ORDER BY weekday, month, monthday, id",
    )
    .bind(schedule_id)
    .fetch_all(&mut *conn)
    .await?;
    rows.iter()
        .map(|row| {
            Ok(ScheduleDayRecord {
                id: row.try_get("id")?,
                weekday: row.try_get("weekday")?,
                month: row.try_get("month")?,
                monthday: row.try_get("monthday")?,
            })
        })
        .collect()
}

async fn read_schedule_targets(
    conn: &mut SqliteConnection,
    schedule_id: &str,
) -> ReadResult<Vec<ScheduleTargetRecord>> {
    let rows = sqlx::query(
        "SELECT target_scope, task_item_id FROM schedule_targets WHERE schedule_id = $1
         ORDER BY target_scope, task_item_id",
    )
    .bind(schedule_id)
    .fetch_all(&mut *conn)
    .await?;
    rows.iter()
        .map(|row| {
            let scope: String = row.try_get("target_scope")?;
            Ok(ScheduleTargetRecord {
                target_scope: enum_value(&scope, TargetScope::parse, "target scope")?,
                task_item_id: row.try_get("task_item_id")?,
            })
        })
        .collect()
}

async fn read_referenced_occurrences(
    conn: &mut SqliteConnection,
    memory_id: &str,
    schedule_id: &str,
) -> ReadResult<Vec<OccurrenceRecord>> {
    let rows = sqlx::query(
        "SELECT o.id, o.kind, o.fire_at, o.created_at FROM schedule_occurrences o
         WHERE o.schedule_id = $1
           AND o.id IN (SELECT occurrence_id FROM todo_reset_events
                        WHERE memory_id = $2 AND occurrence_id IS NOT NULL)
         ORDER BY o.id",
    )
    .bind(schedule_id)
    .bind(memory_id)
    .fetch_all(&mut *conn)
    .await?;
    rows.iter()
        .map(|row| {
            Ok(OccurrenceRecord {
                id: row.try_get("id")?,
                kind: row.try_get("kind")?,
                fire_at: row.try_get("fire_at")?,
                created_at: row.try_get("created_at")?,
            })
        })
        .collect()
}

async fn read_reset_events(
    conn: &mut SqliteConnection,
    memory_id: &str,
) -> ReadResult<Vec<ResetEventRecord>> {
    let rows = sqlx::query(
        "SELECT id, target_scope, source, schedule_id, occurrence_id, reset_at, comment,
                created_at, updated_at
         FROM todo_reset_events WHERE memory_id = $1 ORDER BY reset_at, id",
    )
    .bind(memory_id)
    .fetch_all(&mut *conn)
    .await?;
    let mut events = Vec::with_capacity(rows.len());
    for row in &rows {
        let id: String = row.try_get("id")?;
        let scope: String = row.try_get("target_scope")?;
        let source: String = row.try_get("source")?;
        events.push(ResetEventRecord {
            tasks: read_reset_event_tasks(conn, &id).await?,
            target_scope: enum_value(&scope, TargetScope::parse, "target scope")?,
            source: enum_value(&source, ResetSource::parse, "reset source")?,
            schedule_id: row.try_get("schedule_id")?,
            occurrence_id: row.try_get("occurrence_id")?,
            reset_at: row.try_get("reset_at")?,
            comment: row.try_get("comment")?,
            created_at: row.try_get("created_at")?,
            updated_at: row.try_get("updated_at")?,
            id,
        });
    }
    Ok(events)
}

async fn read_reset_event_tasks(
    conn: &mut SqliteConnection,
    event_id: &str,
) -> ReadResult<Vec<ResetEventTaskRecord>> {
    let rows = sqlx::query(
        "SELECT task_item_id, previous_state, task_comment FROM todo_reset_event_tasks
         WHERE event_id = $1 ORDER BY task_item_id",
    )
    .bind(event_id)
    .fetch_all(&mut *conn)
    .await?;
    rows.iter()
        .map(|row| {
            let previous: String = row.try_get("previous_state")?;
            Ok(ResetEventTaskRecord {
                task_item_id: row.try_get("task_item_id")?,
                previous_state: enum_value(&previous, PreviousTaskState::parse, "previous state")?,
                task_comment: row.try_get("task_comment")?,
            })
        })
        .collect()
}

async fn read_outgoing_links(
    conn: &mut SqliteConnection,
    memory_id: &str,
) -> ReadResult<Vec<LinkRecord>> {
    let rows = sqlx::query(
        "SELECT id, target_memory_id, link_type, label, created_at, updated_at, deleted_at
         FROM memory_links WHERE source_memory_id = $1 ORDER BY target_memory_id",
    )
    .bind(memory_id)
    .fetch_all(&mut *conn)
    .await?;
    rows.iter()
        .map(|row| {
            Ok(LinkRecord {
                id: row.try_get("id")?,
                target_memory_id: row.try_get("target_memory_id")?,
                link_type: row.try_get("link_type")?,
                label: row.try_get("label")?,
                created_at: row.try_get("created_at")?,
                updated_at: row.try_get("updated_at")?,
                deleted_at: row.try_get("deleted_at")?,
            })
        })
        .collect()
}

async fn read_space_memberships(
    conn: &mut SqliteConnection,
    memory_id: &str,
) -> ReadResult<Vec<SpaceMembershipRecord>> {
    let rows = sqlx::query(
        "SELECT space_id, position, added_at FROM space_memories WHERE memory_id = $1
         ORDER BY space_id",
    )
    .bind(memory_id)
    .fetch_all(&mut *conn)
    .await?;
    rows.iter()
        .map(|row| {
            Ok(SpaceMembershipRecord {
                space_id: row.try_get("space_id")?,
                position: row.try_get("position")?,
                added_at: row.try_get("added_at")?,
            })
        })
        .collect()
}

async fn read_space_removals(
    conn: &mut SqliteConnection,
    memory_id: &str,
) -> ReadResult<Vec<SpaceRemovalRecord>> {
    let rows = sqlx::query("SELECT space_id, removed_at FROM space_memory_removals WHERE memory_id = ? ORDER BY space_id")
        .bind(memory_id).fetch_all(&mut *conn).await?;
    rows.iter()
        .map(|row| {
            Ok(SpaceRemovalRecord {
                space_id: row.try_get("space_id")?,
                removed_at: row.try_get("removed_at")?,
            })
        })
        .collect()
}

async fn read_space_layouts(
    conn: &mut SqliteConnection,
    memory_id: &str,
) -> ReadResult<Vec<SpaceLayoutRecord>> {
    let rows = sqlx::query(
        "SELECT space_id, x, y, is_pinned, updated_at FROM space_memory_layouts
         WHERE memory_id = $1 ORDER BY space_id",
    )
    .bind(memory_id)
    .fetch_all(&mut *conn)
    .await?;
    rows.iter()
        .map(|row| {
            Ok(SpaceLayoutRecord {
                space_id: row.try_get("space_id")?,
                x: row.try_get("x")?,
                y: row.try_get("y")?,
                is_pinned: row.try_get::<i64, _>("is_pinned")? != 0,
                updated_at: row.try_get("updated_at")?,
            })
        })
        .collect()
}

pub async fn read_space_descriptor(
    conn: &mut SqliteConnection,
    space_id: &str,
) -> ReadResult<Option<SpaceDescriptorV1>> {
    let row = sqlx::query(
        "SELECT id, name, slug, query_string, icon, image_attachment_id, created_at, updated_at, hide_from_dashboard, backdrop
         FROM spaces WHERE id = $1",
    )
    .bind(space_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let image_attachment_id: Option<String> = row.try_get("image_attachment_id")?;
    let image = match image_attachment_id {
        Some(attachment_id) => read_file_by_attachment_id(conn, &attachment_id).await?,
        None => None,
    };
    let locked_tags = sqlx::query_scalar(
        "SELECT tag_key FROM space_locked_tags WHERE space_id = $1 ORDER BY tag_key",
    )
    .bind(space_id)
    .fetch_all(&mut *conn)
    .await?;
    Ok(Some(SpaceDescriptorV1 {
        id: row.try_get("id")?,
        name: row.try_get("name")?,
        slug: row.try_get("slug")?,
        query_string: row.try_get("query_string")?,
        icon: row.try_get("icon")?,
        image,
        created_at: row.try_get("created_at")?,
        updated_at: row.try_get("updated_at")?,
        locked_tags,
        hide_from_dashboard: row.try_get("hide_from_dashboard")?,
        backdrop: match row.try_get::<String, _>("backdrop")? {
            value if value == "field" => None,
            value => Some(value),
        },
    }))
}

pub async fn read_tag_descriptor(
    conn: &mut SqliteConnection,
    tag_key: &str,
) -> ReadResult<Option<TagDescriptorV1>> {
    let row = sqlx::query(
        "SELECT tag_key, tag_name, color, icon, system_behavior FROM tag_meta WHERE tag_key = $1",
    )
    .bind(tag_key)
    .fetch_optional(&mut *conn)
    .await?;
    row.map(|row| {
        Ok(TagDescriptorV1 {
            tag_key: row.try_get("tag_key")?,
            tag_name: row.try_get("tag_name")?,
            color: row.try_get("color")?,
            icon: row.try_get("icon")?,
            system_behavior: row.try_get("system_behavior")?,
        })
    })
    .transpose()
}

async fn read_pdf_annotations(
    conn: &mut SqliteConnection,
    memory_id: &str,
) -> ReadResult<Vec<PdfAnnotationRecord>> {
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT original.content_hash, layer.content_hash FROM memory_pdf_annotations p
         JOIN attachments original ON original.id = p.original_attachment_id
         JOIN attachments layer ON layer.id = p.layer_attachment_id
         WHERE p.memory_id = $1 ORDER BY original.content_hash",
    )
    .bind(memory_id)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(original_content_hash, layer_content_hash)| PdfAnnotationRecord {
                original_content_hash,
                layer_content_hash,
            },
        )
        .collect())
}
