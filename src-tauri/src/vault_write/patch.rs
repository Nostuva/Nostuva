use serde::{Deserialize, Deserializer};

use super::context::WriteContext;
use super::files::PortableFile;
use super::save::{open_write, save_opened, MemoryDraft, WriteOutcome};
use super::{fresh_id, now_ms};
use crate::aggregate::{
    CounterEntryRecord, CounterRecord, DateSource, MemoryAggregateV1, RemovedTagRecord, TagOrigin,
    TagRecord, TaskItemRecord, TaskState, TodoRecord,
};
use crate::tags::tag_key;
use crate::todos::{extract_task_items, normalize_task_body};
use crate::vault_session::{SessionEpoch, SessionError, SessionResult, Sessions};

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MemoryPatch {
    #[serde(default, deserialize_with = "present")]
    pub title: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    pub body: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    pub description: Option<Option<String>>,
    #[serde(default)]
    pub is_pinned: Option<bool>,
    #[serde(default, deserialize_with = "present")]
    pub date_at: Option<Option<i64>>,
    #[serde(default)]
    pub tags: Option<TagEdit>,
    #[serde(default)]
    pub counter: Option<CounterRecord>,
    #[serde(default)]
    pub counter_entries: Option<Vec<CounterEntryRecord>>,
    #[serde(default)]
    pub source_url: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TagEdit {
    #[serde(default)]
    pub add: Vec<String>,
    #[serde(default)]
    pub remove: Vec<String>,
    #[serde(default)]
    pub placement: TagPlacement,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TagPlacement {
    #[default]
    Row,
    Chip,
}

fn present<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

pub async fn patch_memory(
    ctx: &WriteContext<'_>,
    sessions: &Sessions,
    space_id: &str,
    epoch: Option<SessionEpoch>,
    memory_id: &str,
    patch: MemoryPatch,
    new_files: Vec<PortableFile>,
    expected_heads: Option<Vec<String>>,
) -> SessionResult<WriteOutcome> {
    let open = open_write(sessions, space_id, epoch).await?;
    let existing = open
        .session
        .projection
        .get(memory_id)
        .ok_or(SessionError::NotFound("memory"))?;
    if existing.conflicted {
        return Err(SessionError::Invalid(
            "Resolve this memory's sync conflict before editing it".into(),
        ));
    }
    if let Some(expected) = &expected_heads {
        if !same_heads(expected, &existing.lineage.versions) {
            return Err(SessionError::Invalid(
                "This memory changed on another device since these edits were made".into(),
            ));
        }
    }
    let before = existing.aggregate.clone();
    let mut aggregate = before.clone();
    let spellings = patch
        .tags
        .as_ref()
        .map(|edit| edit.add.clone())
        .unwrap_or_default();
    apply_patch(&mut aggregate, patch, now_ms())?;
    attach_new_files(&mut aggregate, &new_files, now_ms());
    if new_files.is_empty() && aggregate == before {
        return Ok(WriteOutcome {
            memory_ids: vec![memory_id.to_string()],
            session: None,
        });
    }
    let draft = MemoryDraft {
        aggregate,
        new_files,
        tag_spellings: spellings,
    };
    save_opened(ctx, sessions, space_id, &open, draft).await
}

pub fn apply_patch(
    aggregate: &mut MemoryAggregateV1,
    patch: MemoryPatch,
    now: i64,
) -> SessionResult<()> {
    let memory = &mut aggregate.memory;
    if let Some(url) = patch.source_url {
        if memory.kind != "link" {
            return Err(SessionError::Invalid("Only a link has an address".into()));
        }
        let page = crate::links::validation::page_url(&url).map_err(SessionError::Invalid)?;
        memory.source_url = Some(page.to_string());
    }
    if let Some(title) = patch.title {
        memory.title = title.filter(|text| !text.trim().is_empty());
    }
    if let Some(description) = patch.description {
        memory.description = description;
    }
    if let Some(pinned) = patch.is_pinned {
        memory.is_pinned = pinned;
    }
    match patch.date_at {
        Some(Some(date_at)) => {
            memory.date_at = date_at;
            memory.date_source = DateSource::Hand;
        }
        Some(None) => {
            memory.date_at = memory.created_at;
            memory.date_source = DateSource::Saved;
        }
        None => {}
    }
    if let Some(body) = patch.body {
        set_body(aggregate, body, now);
    }
    if let Some(edit) = patch.tags {
        apply_tag_edit(aggregate, &edit, now);
    }
    if let Some(counter) = patch.counter {
        set_counter(aggregate, counter)?;
    }
    if let Some(entries) = patch.counter_entries {
        set_counter_entries(aggregate, entries)?;
    }
    ensure_todo(aggregate, now);
    Ok(())
}

fn set_body(aggregate: &mut MemoryAggregateV1, body: Option<String>, now: i64) {
    let Some(body) = body.filter(|text| !text.is_empty()) else {
        aggregate.memory.body = None;
        retire_missing_tasks(aggregate, &[], now);
        return;
    };
    let (normalized, _) = normalize_task_body(&body);
    let found = extract_task_items(&normalized);
    let ids: Vec<String> = found.iter().map(|item| item.id.clone()).collect();
    for item in found {
        let state = TaskState::parse(&item.state).unwrap_or(TaskState::Pending);
        match aggregate
            .task_items
            .iter_mut()
            .find(|known| known.id == item.id)
        {
            Some(known) => {
                if known.state != state {
                    known.last_transition_at = Some(now);
                }
                known.position = i64::from(item.position);
                known.text = Some(item.text);
                known.state = state;
                known.comment = item.comment;
                known.completed_count = item.completed_count;
                known.deleted_at = None;
                known.updated_at = now;
            }
            None => aggregate.task_items.push(TaskItemRecord {
                id: item.id,
                position: i64::from(item.position),
                text: Some(item.text),
                state,
                comment: item.comment,
                deleted_at: None,
                last_transition_at: Some(now),
                last_reset_at: None,
                completed_count: item.completed_count,
                created_at: now,
                updated_at: now,
            }),
        }
    }
    retire_missing_tasks(aggregate, &ids, now);
    aggregate.memory.body = Some(normalized);
}

fn retire_missing_tasks(aggregate: &mut MemoryAggregateV1, kept: &[String], now: i64) {
    for task in &mut aggregate.task_items {
        if task.deleted_at.is_none() && !kept.contains(&task.id) {
            task.deleted_at = Some(now);
            task.updated_at = now;
        }
    }
}

pub fn apply_tag_edit(aggregate: &mut MemoryAggregateV1, edit: &TagEdit, now: i64) {
    let chip = edit.placement == TagPlacement::Chip;
    for name in edit.remove.iter().map(|name| name.trim()) {
        let key = tag_key(name);
        let Some(at) = aggregate.tags.iter().position(|tag| tag.tag_key == key) else {
            continue;
        };
        let tag = &aggregate.tags[at];
        if chip && (tag.explicit || tag.added_by != TagOrigin::User) {
            continue;
        }
        aggregate.tags.remove(at);
        if !aggregate.removed_tags.iter().any(|gone| gone.tag_key == key) {
            aggregate.removed_tags.push(RemovedTagRecord {
                tag_key: key,
                removed_at: now,
            });
        }
    }
    for name in edit.add.iter().map(|name| name.trim()) {
        let key = tag_key(name);
        if key.is_empty() {
            continue;
        }
        aggregate.removed_tags.retain(|gone| gone.tag_key != key);
        match aggregate.tags.iter_mut().find(|tag| tag.tag_key == key) {
            Some(tag) if tag.added_by == TagOrigin::User => tag.explicit |= !chip,
            Some(tag) => *tag = user_tag(key, !chip),
            None => aggregate.tags.push(user_tag(key, !chip)),
        }
    }
}

fn user_tag(key: String, explicit: bool) -> TagRecord {
    TagRecord {
        explicit,
        ..TagRecord::user(key)
    }
}

pub fn explicit_among(aggregate: &MemoryAggregateV1, names: &[String]) -> Vec<String> {
    names
        .iter()
        .filter(|name| {
            let key = tag_key(name.trim());
            aggregate
                .tags
                .iter()
                .any(|tag| tag.tag_key == key && tag.explicit)
        })
        .cloned()
        .collect()
}

fn set_counter(aggregate: &mut MemoryAggregateV1, counter: CounterRecord) -> SessionResult<()> {
    if aggregate.memory.kind != "counter" {
        return Err(SessionError::Invalid("only a counter has counter fields".into()));
    }
    aggregate.counter = Some(counter);
    Ok(())
}

fn set_counter_entries(
    aggregate: &mut MemoryAggregateV1,
    mut entries: Vec<CounterEntryRecord>,
) -> SessionResult<()> {
    if aggregate.memory.kind != "counter" {
        return Err(SessionError::Invalid("only a counter has day entries".into()));
    }
    entries.sort_by(|a, b| a.entry_date.cmp(&b.entry_date));
    if entries
        .windows(2)
        .any(|pair| pair[0].entry_date == pair[1].entry_date)
    {
        return Err(SessionError::Invalid("a counter day appears twice".into()));
    }
    for entry in &mut entries {
        if entry.id.is_empty() {
            entry.id = fresh_id();
        }
    }
    aggregate.counter_entries = entries;
    Ok(())
}

fn ensure_todo(aggregate: &mut MemoryAggregateV1, now: i64) {
    let tagged = aggregate.tags.iter().any(|tag| tag.tag_key == "todo");
    if tagged && aggregate.todo.is_none() {
        aggregate.todo = Some(TodoRecord {
            last_reset_at: None,
            created_at: now,
            updated_at: now,
        });
    }
}

fn attach_new_files(aggregate: &mut MemoryAggregateV1, files: &[PortableFile], now: i64) {
    for file in files {
        if aggregate
            .files
            .iter()
            .any(|known| known.content_hash == file.record.content_hash)
        {
            continue;
        }
        aggregate.files.push(file.record.clone());
        aggregate
            .attachments
            .push(crate::aggregate::AttachmentRecord {
                content_hash: file.record.content_hash.clone(),
                position: Some(aggregate.attachments.len() as i64),
                created_at: now,
            });
    }
}

fn same_heads(expected: &[String], versions: &[(String, crate::sync::versions::VersionVector)]) -> bool {
    let mut expected: Vec<&str> = expected.iter().map(String::as_str).collect();
    let mut current: Vec<&str> = versions.iter().map(|(id, _)| id.as_str()).collect();
    expected.sort_unstable();
    current.sort_unstable();
    expected == current
}
