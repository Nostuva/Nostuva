use std::collections::BTreeSet;

use super::codec::Package;
use super::error::AggregateError;
use super::model::*;
use crate::tags::tag_key;

pub const MAX_ITEMS_PER_LIST: usize = 100_000;
pub const EMBEDDING_SIGNAL_TYPE: &str = "embedding";

pub fn is_content_hash(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn non_empty(value: &str, what: &str) -> Result<(), AggregateError> {
    if value.is_empty() {
        return Err(AggregateError::invalid(format!("{what} is empty")));
    }
    Ok(())
}

fn bounded<T>(items: &[T], what: &str) -> Result<(), AggregateError> {
    if items.len() > MAX_ITEMS_PER_LIST {
        return Err(AggregateError::invalid(format!(
            "{what} holds {} items, limit is {MAX_ITEMS_PER_LIST}",
            items.len()
        )));
    }
    Ok(())
}

fn unique<'a, K: Ord + 'a>(
    keys: impl Iterator<Item = K>,
    what: &str,
) -> Result<BTreeSet<K>, AggregateError> {
    let mut seen = BTreeSet::new();
    for key in keys {
        if !seen.insert(key) {
            return Err(AggregateError::invalid(format!("duplicate {what}")));
        }
    }
    Ok(seen)
}

fn within(value: Option<i64>, low: i64, high: i64, what: &str) -> Result<(), AggregateError> {
    match value {
        Some(number) if number < low || number > high => Err(AggregateError::invalid(format!(
            "{what} {number} is outside {low}..={high}"
        ))),
        _ => Ok(()),
    }
}

fn finite(value: Option<f64>, what: &str) -> Result<(), AggregateError> {
    match value {
        Some(number) if !number.is_finite() => {
            Err(AggregateError::invalid(format!("{what} is not finite")))
        }
        _ => Ok(()),
    }
}

fn validate_file(file: &FileRecord) -> Result<(), AggregateError> {
    if !is_content_hash(&file.content_hash) {
        return Err(AggregateError::invalid(
            "file content hash is not sha-256 hex",
        ));
    }
    non_empty(&file.mime_type, "file mime type")
}

fn validate_tag(tag: &TagRecord) -> Result<(), AggregateError> {
    non_empty(&tag.tag_key, "tag key")?;
    finite(tag.confidence, "tag confidence")?;
    match (tag.added_by, &tag.tag_name) {
        (TagOrigin::Auto, Some(name)) => {
            non_empty(name, "auto tag name")?;
            if tag_key(name) != tag.tag_key {
                return Err(AggregateError::invalid(
                    "auto tag name does not belong to its key",
                ));
            }
            Ok(())
        }
        (TagOrigin::Auto, None) => Err(AggregateError::invalid("auto tag has no name")),
        (TagOrigin::User, None) if tag.confidence.is_none() && tag.source.is_none() => Ok(()),
        (TagOrigin::User, _) => Err(AggregateError::invalid(
            "a user tag carries only its key; its spelling is a tag descriptor",
        )),
    }
}

fn validate_removed_tag(tag: &RemovedTagRecord) -> Result<(), AggregateError> {
    non_empty(&tag.tag_key, "removed tag key")
}

fn validate_signal(signal: &SignalRecord) -> Result<(), AggregateError> {
    non_empty(&signal.id, "signal id")?;
    if signal.signal_type == EMBEDDING_SIGNAL_TYPE {
        return Err(AggregateError::invalid(
            "embedding signals are rebuilt by each device",
        ));
    }
    finite(signal.confidence, "signal confidence")?;
    bounded(&signal.colors, "colors")?;
    unique(
        signal.colors.iter().map(|c| (c.lab_l, c.lab_a, c.lab_b)),
        "color",
    )?;
    for color in &signal.colors {
        finite(Some(color.weight), "color weight")?;
    }
    Ok(())
}

fn validate_schedule(
    schedule: &ScheduleRecord,
    task_ids: &BTreeSet<&String>,
) -> Result<(), AggregateError> {
    non_empty(&schedule.id, "schedule id")?;
    non_empty(&schedule.channel, "schedule channel")?;
    within(schedule.nth_week, -1, 4, "nth week")?;
    within(schedule.nth_weekday, 1, 7, "nth weekday")?;
    bounded(&schedule.days, "schedule days")?;
    bounded(&schedule.targets, "schedule targets")?;
    unique(schedule.days.iter().map(|d| &d.id), "schedule day id")?;
    unique(
        schedule
            .targets
            .iter()
            .map(|t| (t.target_scope.as_str(), &t.task_item_id)),
        "schedule target",
    )?;
    for day in &schedule.days {
        within(day.weekday, 1, 7, "weekday")?;
        within(day.month, 1, 12, "month")?;
        within(day.monthday, 1, 31, "monthday")?;
    }
    for target in &schedule.targets {
        if let Some(task_id) = &target.task_item_id {
            if !task_ids.contains(task_id) {
                return Err(AggregateError::invalid(
                    "schedule target names an unknown task",
                ));
            }
        }
    }
    Ok(())
}

fn validate_reset_events(
    events: &[ResetEventRecord],
    schedule_ids: &BTreeSet<&String>,
    occurrence_ids: &BTreeSet<&String>,
    task_ids: &BTreeSet<&String>,
) -> Result<(), AggregateError> {
    bounded(events, "reset events")?;
    unique(events.iter().map(|e| &e.id), "reset event id")?;
    for event in events {
        non_empty(&event.id, "reset event id")?;
        if event
            .schedule_id
            .as_ref()
            .is_some_and(|id| !schedule_ids.contains(id))
        {
            return Err(AggregateError::invalid(
                "reset event names an unknown schedule",
            ));
        }
        if event
            .occurrence_id
            .as_ref()
            .is_some_and(|id| !occurrence_ids.contains(id))
        {
            return Err(AggregateError::invalid(
                "reset event names an unknown occurrence",
            ));
        }
        bounded(&event.tasks, "reset event tasks")?;
        unique(
            event.tasks.iter().map(|t| &t.task_item_id),
            "reset event task",
        )?;
        if event
            .tasks
            .iter()
            .any(|t| !task_ids.contains(&t.task_item_id))
        {
            return Err(AggregateError::invalid("reset event names an unknown task"));
        }
    }
    Ok(())
}

impl Package for MemoryAggregateV1 {
    const KIND: &'static str = "memory_aggregate";

    fn canonicalize(&mut self) {
        self.tags.sort_by(|a, b| a.tag_key.cmp(&b.tag_key));
        self.removed_tags.sort_by(|a, b| a.tag_key.cmp(&b.tag_key));
        self.files
            .sort_by(|a, b| a.content_hash.cmp(&b.content_hash));
        self.attachments
            .sort_by(|a, b| a.content_hash.cmp(&b.content_hash));
        self.pdf_annotations
            .sort_by(|a, b| a.original_content_hash.cmp(&b.original_content_hash));
        self.signals.sort_by(|a, b| a.id.cmp(&b.id));
        for signal in &mut self.signals {
            signal.colors.sort_by_key(|c| (c.lab_l, c.lab_a, c.lab_b));
        }
        self.task_items
            .sort_by(|a, b| (a.position, &a.id).cmp(&(b.position, &b.id)));
        self.counter_entries
            .sort_by(|a, b| (&a.entry_date, &a.id).cmp(&(&b.entry_date, &b.id)));
        self.schedules.sort_by(|a, b| a.id.cmp(&b.id));
        for schedule in &mut self.schedules {
            schedule.days.sort_by(|a, b| {
                (a.weekday, a.month, a.monthday, &a.id)
                    .cmp(&(b.weekday, b.month, b.monthday, &b.id))
            });
            schedule.targets.sort_by(|a, b| {
                (a.target_scope.as_str(), &a.task_item_id)
                    .cmp(&(b.target_scope.as_str(), &b.task_item_id))
            });
            schedule.occurrences.sort_by(|a, b| a.id.cmp(&b.id));
        }
        self.reset_events
            .sort_by(|a, b| (a.reset_at, &a.id).cmp(&(b.reset_at, &b.id)));
        for event in &mut self.reset_events {
            event
                .tasks
                .sort_by(|a, b| a.task_item_id.cmp(&b.task_item_id));
        }
        self.outgoing_links
            .sort_by(|a, b| a.target_memory_id.cmp(&b.target_memory_id));
        self.space_memberships
            .sort_by(|a, b| a.space_id.cmp(&b.space_id));
        self.space_removals
            .sort_by(|a, b| a.space_id.cmp(&b.space_id));
        self.space_layouts
            .sort_by(|a, b| a.space_id.cmp(&b.space_id));
    }

    fn validate(&self) -> Result<(), AggregateError> {
        non_empty(&self.memory.id, "memory id")?;
        non_empty(&self.memory.kind, "memory kind")?;
        bounded(&self.tags, "tags")?;
        bounded(&self.removed_tags, "removed tags")?;
        bounded(&self.files, "files")?;
        bounded(&self.attachments, "attachments")?;
        bounded(&self.pdf_annotations, "PDF annotation layers")?;
        bounded(&self.signals, "signals")?;
        bounded(&self.task_items, "task items")?;
        bounded(&self.counter_entries, "counter entries")?;
        bounded(&self.schedules, "schedules")?;
        bounded(&self.outgoing_links, "links")?;
        bounded(&self.space_memberships, "space memberships")?;
        bounded(&self.space_removals, "space removals")?;
        unique(
            self.space_removals.iter().map(|r| &r.space_id),
            "space removal",
        )?;
        for removal in &self.space_removals {
            non_empty(&removal.space_id, "removed space id")?;
        }
        bounded(&self.space_layouts, "space layouts")?;

        unique(self.tags.iter().map(|t| &t.tag_key), "tag")?;
        self.tags.iter().try_for_each(validate_tag)?;
        unique(self.removed_tags.iter().map(|t| &t.tag_key), "removed tag")?;
        self.removed_tags
            .iter()
            .try_for_each(validate_removed_tag)?;

        self.files.iter().try_for_each(validate_file)?;
        let file_hashes = unique(self.files.iter().map(|f| &f.content_hash), "file")?;
        unique(
            self.attachments.iter().map(|a| &a.content_hash),
            "attachment",
        )?;
        unique(
            self.pdf_annotations
                .iter()
                .map(|p| &p.original_content_hash),
            "PDF annotation original",
        )?;
        for layer in &self.pdf_annotations {
            if !self
                .attachments
                .iter()
                .any(|a| a.content_hash == layer.original_content_hash)
                || !self.files.iter().any(|f| {
                    f.content_hash == layer.original_content_hash
                        && f.mime_type == "application/pdf"
                })
                || !self.files.iter().any(|f| {
                    f.content_hash == layer.layer_content_hash
                        && f.mime_type == crate::pdf_annotations::LAYER_MIME
                })
            {
                return Err(AggregateError::invalid(
                    "PDF annotation layer has no matching PDF or layer file",
                ));
            }
        }
        let referenced_hashes: BTreeSet<&String> = self
            .attachments
            .iter()
            .map(|a| &a.content_hash)
            .chain(
                self.voice
                    .iter()
                    .filter_map(|v| v.attachment_content_hash.as_ref()),
            )
            .chain(self.pdf_annotations.iter().map(|p| &p.layer_content_hash))
            .collect();
        if referenced_hashes != file_hashes {
            return Err(AggregateError::invalid(
                "files must be exactly the files the memory references",
            ));
        }

        unique(self.signals.iter().map(|s| &s.id), "signal id")?;
        self.signals.iter().try_for_each(validate_signal)?;

        let task_ids = unique(self.task_items.iter().map(|t| &t.id), "task id")?;
        self.task_items
            .iter()
            .try_for_each(|t| non_empty(&t.id, "task id"))?;

        unique(
            self.counter_entries.iter().map(|e| &e.id),
            "counter entry id",
        )?;
        unique(
            self.counter_entries.iter().map(|e| &e.entry_date),
            "counter entry date",
        )?;

        let schedule_ids = unique(self.schedules.iter().map(|s| &s.id), "schedule id")?;
        for schedule in &self.schedules {
            validate_schedule(schedule, &task_ids)?;
        }
        let occurrence_ids = unique(
            self.schedules
                .iter()
                .flat_map(|s| s.occurrences.iter().map(|o| &o.id)),
            "occurrence id",
        )?;
        validate_reset_events(
            &self.reset_events,
            &schedule_ids,
            &occurrence_ids,
            &task_ids,
        )?;
        let referenced_occurrences: BTreeSet<&String> = self
            .reset_events
            .iter()
            .filter_map(|e| e.occurrence_id.as_ref())
            .collect();
        if referenced_occurrences != occurrence_ids {
            return Err(AggregateError::invalid(
                "occurrences must be exactly the ones reset history references",
            ));
        }

        unique(self.outgoing_links.iter().map(|l| &l.id), "link id")?;
        unique(
            self.outgoing_links.iter().map(|l| &l.target_memory_id),
            "link target",
        )?;
        unique(
            self.space_memberships.iter().map(|m| &m.space_id),
            "space membership",
        )?;
        unique(
            self.space_layouts.iter().map(|l| &l.space_id),
            "space layout",
        )?;
        for layout in &self.space_layouts {
            finite(Some(layout.x), "layout x")?;
            finite(Some(layout.y), "layout y")?;
        }
        Ok(())
    }
}

impl Package for SpaceDescriptorV1 {
    const KIND: &'static str = "space_descriptor";

    fn canonicalize(&mut self) {
        self.locked_tags.sort();
    }

    fn validate(&self) -> Result<(), AggregateError> {
        non_empty(&self.id, "space id")?;
        non_empty(&self.slug, "space slug")?;
        if let Some(image) = &self.image {
            validate_file(image)?;
        }
        bounded(&self.locked_tags, "locked tags")?;
        unique(self.locked_tags.iter(), "locked tag")?;
        Ok(())
    }
}

impl Package for TagDescriptorV1 {
    const KIND: &'static str = "tag_descriptor";

    fn canonicalize(&mut self) {}

    fn validate(&self) -> Result<(), AggregateError> {
        non_empty(&self.tag_key, "tag descriptor key")?;
        non_empty(&self.tag_name, "tag descriptor spelling")?;
        if tag_key(&self.tag_name) != self.tag_key {
            return Err(AggregateError::invalid(
                "tag descriptor spelling does not belong to its key",
            ));
        }
        Ok(())
    }
}
