use std::collections::HashMap;

use crate::aggregate::MemoryAggregateV1;

pub fn remap_memory_ids(
    source: &MemoryAggregateV1,
    new_memory_id: &str,
    mut fresh_id: impl FnMut() -> String,
) -> MemoryAggregateV1 {
    let mut copy = source.clone();
    copy.memory.id = new_memory_id.to_string();

    let mut task_items = HashMap::new();
    let mut schedules = HashMap::new();
    let mut occurrences = HashMap::new();

    for task in &mut copy.task_items {
        task_items.insert(task.id.clone(), replace(&mut task.id, &mut fresh_id));
    }
    for entry in &mut copy.counter_entries {
        entry.id = fresh_id();
    }
    for signal in &mut copy.signals {
        signal.id = fresh_id();
    }
    for link in &mut copy.outgoing_links {
        link.id = fresh_id();
    }
    for schedule in &mut copy.schedules {
        schedules.insert(
            schedule.id.clone(),
            replace(&mut schedule.id, &mut fresh_id),
        );
        for day in &mut schedule.days {
            day.id = fresh_id();
        }
        for occurrence in &mut schedule.occurrences {
            occurrences.insert(
                occurrence.id.clone(),
                replace(&mut occurrence.id, &mut fresh_id),
            );
        }
        for target in &mut schedule.targets {
            follow(&mut target.task_item_id, &task_items);
        }
    }
    for event in &mut copy.reset_events {
        event.id = fresh_id();
        follow(&mut event.schedule_id, &schedules);
        follow(&mut event.occurrence_id, &occurrences);
        for task in &mut event.tasks {
            if let Some(renamed) = task_items.get(&task.task_item_id) {
                task.task_item_id = renamed.clone();
            }
        }
    }
    copy
}

fn replace(slot: &mut String, fresh_id: &mut impl FnMut() -> String) -> String {
    *slot = fresh_id();
    slot.clone()
}

fn follow(reference: &mut Option<String>, renamed: &HashMap<String, String>) {
    if let Some(new_id) = reference.as_ref().and_then(|old| renamed.get(old)) {
        *reference = Some(new_id.clone());
    }
}
