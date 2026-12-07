use serde_json::Value;

use super::model::ContentSummary;
use crate::aggregate::{MemoryAggregateV1, TaskState};
use crate::veil;

const EXCERPT_CHARS: usize = 240;
const BLOCK_NODES: [&str; 7] = [
    "paragraph",
    "heading",
    "listItem",
    "taskItem",
    "blockquote",
    "codeBlock",
    "tableRow",
];

pub fn summarize(aggregate: &MemoryAggregateV1) -> ContentSummary {
    let live_tasks = aggregate
        .task_items
        .iter()
        .filter(|task| task.deleted_at.is_none());
    ContentSummary {
        kind: aggregate.memory.kind.clone(),
        title: aggregate.memory.title.clone(),
        excerpt: aggregate.memory.body.as_deref().map(excerpt),
        tasks_total: live_tasks.clone().count(),
        tasks_done: live_tasks
            .filter(|task| task.state == TaskState::Completed)
            .count(),
        counter_total: aggregate
            .counter
            .as_ref()
            .map(|counter| counter.total_count),
        attachments: aggregate.attachments.len(),
        tags: aggregate.tags.len(),
    }
}

fn readable_text(body: &str) -> String {
    match serde_json::from_str::<Value>(body) {
        Ok(document @ (Value::Object(_) | Value::Array(_))) => {
            let mut text = String::new();
            collect_text(&document, &mut text);
            text
        }
        _ => body.to_string(),
    }
}

fn collect_text(node: &Value, out: &mut String) {
    match node {
        Value::Array(items) => items.iter().for_each(|item| collect_text(item, out)),
        Value::Object(map) => {
            if let Some(Value::String(text)) = map.get("text") {
                if !veil::is_veiled(map) {
                    out.push_str(text);
                } else if !out.ends_with(veil::MASK) {
                    out.push_str(veil::MASK);
                }
            }
            if let Some(content) = map.get("content") {
                collect_text(content, out);
            }
            let is_block = map
                .get("type")
                .and_then(Value::as_str)
                .is_some_and(|kind| BLOCK_NODES.contains(&kind));
            if is_block {
                out.push('\n');
            }
        }
        _ => {}
    }
}

fn tidy_blank_lines(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut blank_run = 0;
    for line in text.lines() {
        if line.trim().is_empty() {
            blank_run += 1;
            if blank_run > 1 {
                continue;
            }
        } else {
            blank_run = 0;
        }
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}

fn excerpt(body: &str) -> String {
    let readable = tidy_blank_lines(&readable_text(body));
    let trimmed = readable.trim();
    match trimmed.char_indices().nth(EXCERPT_CHARS) {
        Some((cut, _)) => format!("{}…", trimmed[..cut].trim_end()),
        None => trimmed.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::excerpt;

    fn document(paragraphs: &[&str]) -> String {
        let content: Vec<String> = paragraphs
            .iter()
            .map(|text| {
                format!(r#"{{"type":"paragraph","content":[{{"type":"text","text":"{text}"}}]}}"#)
            })
            .collect();
        format!(r#"{{"type":"doc","content":[{}]}}"#, content.join(","))
    }

    #[test]
    fn a_note_document_reads_as_lines_of_text() {
        let body = document(&["Milk and eggs", "Call the bakery"]);
        assert_eq!(excerpt(&body), "Milk and eggs\nCall the bakery");
    }

    #[test]
    fn plain_text_bodies_pass_through() {
        assert_eq!(excerpt("  just words  "), "just words");
    }

    #[test]
    fn a_long_document_is_cut_on_the_text_not_on_the_json() {
        let body = document(&[&"word ".repeat(100)]);
        let cut = excerpt(&body);
        assert!(cut.ends_with('…'));
        assert!(!cut.contains('{'));
        assert!(cut.chars().count() <= 241);
    }

    #[test]
    fn empty_paragraphs_do_not_stack_blank_lines() {
        let body = r#"{"type":"doc","content":[{"type":"paragraph"},{"type":"paragraph"},{"type":"paragraph","content":[{"type":"text","text":"a"}]},{"type":"paragraph"},{"type":"paragraph"},{"type":"paragraph","content":[{"type":"text","text":"b"}]}]}"#;
        assert_eq!(excerpt(body), "a\n\nb");
    }
}
