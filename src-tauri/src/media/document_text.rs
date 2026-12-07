use serde_json::Value;

const BLOCK_BREAK_NODES: &[&str] = &[
    "paragraph",
    "heading",
    "listItem",
    "taskItem",
    "blockquote",
    "codeBlock",
    "hardBreak",
    "horizontalRule",
];

pub fn document_text(title: Option<&str>, body: Option<&str>) -> String {
    let title = title.map(str::trim).unwrap_or_default();
    let body = body.map(plain_text).unwrap_or_default();
    [title, body.as_str()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn plain_text(body: &str) -> String {
    let text = match serde_json::from_str::<Value>(body) {
        Ok(document) if document.get("type").and_then(Value::as_str) == Some("doc") => {
            let mut text = String::new();
            collect(&document, &mut text);
            text
        }
        _ => body.to_string(),
    };
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn collect(node: &Value, text: &mut String) {
    if let Some(leaf) = node.get("text").and_then(Value::as_str) {
        text.push_str(leaf);
    }
    if let Some(children) = node.get("content").and_then(Value::as_array) {
        for child in children {
            collect(child, text);
        }
    }
    let kind = node.get("type").and_then(Value::as_str).unwrap_or_default();
    if BLOCK_BREAK_NODES.contains(&kind) {
        text.push('\n');
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rich_text_documents_become_lines_of_plain_text() {
        let body = r##"{"type":"doc","content":[
            {"type":"heading","content":[{"type":"text","text":"Trip plan"}]},
            {"type":"paragraph","content":[{"type":"text","text":"Book the "},{"type":"text","marks":[{"type":"bold"}],"text":"night train"}]},
            {"type":"bulletList","content":[{"type":"listItem","content":[{"type":"paragraph","content":[{"type":"text","text":"passports"}]}]}]}
        ]}"##;

        assert_eq!(
            document_text(None, Some(body)),
            "Trip plan\nBook the night train\npassports"
        );
    }

    #[test]
    fn the_title_leads_and_blank_parts_are_dropped() {
        assert_eq!(
            document_text(Some(" Groceries "), Some("milk\n\n eggs ")),
            "Groceries\nmilk\neggs"
        );
        assert_eq!(document_text(Some("  "), Some("")), "");
        assert_eq!(document_text(None, None), "");
    }

    #[test]
    fn a_document_without_text_is_empty() {
        assert_eq!(
            document_text(
                None,
                Some(r#"{"type":"doc","content":[{"type":"paragraph"}]}"#)
            ),
            ""
        );
    }
}
