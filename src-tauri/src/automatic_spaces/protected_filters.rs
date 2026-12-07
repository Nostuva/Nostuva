use super::query::SpaceQuery;
use crate::aggregate::{MemoryAggregateV1, ScheduleMode, TaskState};
use crate::search::blocks::{BlockKind, HasName, TypeName};

pub(super) fn matches(query: &SpaceQuery, aggregate: &MemoryAggregateV1) -> bool {
    query.blocks.iter().enumerate().all(|(index, block)| {
        let found = match block.kind {
            BlockKind::Text => return true,
            BlockKind::Date => query
                .pinned_dates
                .iter()
                .find(|date| date.block_index == index)
                .is_some_and(|date| {
                    aggregate.memory.date_at >= date.from_ms
                        && aggregate.memory.date_at < date.to_ms
                }),
            BlockKind::Tag => aggregate
                .tags
                .iter()
                .any(|tag| tag.tag_key == crate::tags::tag_key(block.value())),
            BlockKind::Type => TypeName::parse(block.value()).is_some_and(|kind| {
                kind.memory_types()
                    .contains(&aggregate.memory.kind.as_str())
                    || kind.attachment_mime().is_some_and(|mime| {
                        aggregate.files.iter().any(|file| file.mime_type == mime)
                    })
            }),
            BlockKind::Has => match HasName::parse(block.value()) {
                Some(HasName::Tasks) => aggregate
                    .task_items
                    .iter()
                    .any(|task| task.deleted_at.is_none()),
                Some(HasName::OpenTasks) => aggregate
                    .task_items
                    .iter()
                    .any(|task| task.deleted_at.is_none() && task.state == TaskState::Pending),
                Some(HasName::Repeat) => aggregate
                    .schedules
                    .iter()
                    .any(|schedule| schedule.enabled && schedule.mode == ScheduleMode::Recurring),
                None => false,
            },
        };
        found != block.negated
    }) && query.color.as_deref().is_none_or(|color| {
        use crate::media::color::{hex_to_rgb, named_color_to_rgb, quantize_lab, rgb_to_lab};
        let Some(rgb) = hex_to_rgb(color).or_else(|| named_color_to_rgb(color)) else {
            return false;
        };
        let (l, a, b) = quantize_lab(&rgb_to_lab(rgb));
        let tolerance = i64::from(crate::search::memory_search::COLOR_TOLERANCE);
        aggregate
            .signals
            .iter()
            .flat_map(|signal| &signal.colors)
            .any(|color| {
                (color.lab_l - i64::from(l)).abs() <= tolerance
                    && (color.lab_a - i64::from(a)).abs() <= tolerance
                    && (color.lab_b - i64::from(b)).abs() <= tolerance
            })
    })
}
