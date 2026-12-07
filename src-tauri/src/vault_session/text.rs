use serde_json::{Map, Value};
use unicode_normalization::UnicodeNormalization;

pub fn plain_text_of_body(body: &str) -> String {
    match serde_json::from_str::<Value>(body) {
        Ok(document @ (Value::Object(_) | Value::Array(_))) => {
            let mut out = String::new();
            collect_text(&document, &mut out);
            out
        }
        _ => body.to_string(),
    }
}

fn collect_text(node: &Value, out: &mut String) {
    match node {
        Value::Object(map) => {
            if let Some(Value::String(text)) = map.get("text") {
                out.push_str(text);
            } else if let Some(words) = chip_words(map) {
                out.push_str(words);
                out.push(' ');
            }
            if let Some(content) = map.get("content") {
                collect_text(content, out);
            }
            out.push(' ');
        }
        Value::Array(items) => items.iter().for_each(|item| collect_text(item, out)),
        _ => {}
    }
}

fn chip_words(node: &Map<String, Value>) -> Option<&str> {
    let attribute = |name: &str| node.get("attrs")?.get(name)?.as_str();
    match node.get("type")?.as_str()? {
        "fileAttachment" => attribute("fileName"),
        "tagChip" => attribute("name"),
        "dateChip" => attribute("label")
            .filter(|label| !label.is_empty())
            .or_else(|| attribute("date")),
        _ => None,
    }
}

pub fn tokenize(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    for ch in text.nfkd() {
        if ('\u{0300}'..='\u{036f}').contains(&ch) {
            continue;
        }
        if ch.is_alphanumeric() {
            current.extend(ch.to_lowercase());
        } else if !current.is_empty() {
            tokens.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

#[cfg(test)]
mod tests {
    use super::plain_text_of_body;
    use crate::testing::{insert_memory, migrated_pool};

    #[test]
    fn plain_text_keeps_the_words_of_every_formatting_mark() {
        let body = r##"{"type":"doc","attrs":{"fontFamily":"serif","fontSize":19,"lineHeight":1.7,"paragraphSpacing":1.2,"lineWidth":null},"content":[{"type":"paragraph","attrs":{"textAlign":"justify"},"content":[
            {"type":"text","text":"lit","marks":[{"type":"highlight","attrs":{"color":"#f0a64e"}}]},
            {"type":"text","text":"low","marks":[{"type":"subscript"}]},
            {"type":"text","text":"high","marks":[{"type":"superscript"}]},
            {"type":"text","text":"big","marks":[{"type":"textStyle","attrs":{"fontSize":"1.75em","color":"#7fd0f0"}}]}
        ]}]}"##;
        let text = plain_text_of_body(body);
        for word in ["lit", "low", "high", "big"] {
            assert!(text.contains(word), "missing {word} in {text:?}");
        }
        assert!(!text.contains("serif"));
        assert!(!text.contains("justify"));
    }

    #[test]
    fn plain_text_keeps_the_visible_words_of_file_tag_and_date_chips_only() {
        let body = r##"{"type":"doc","content":[{"type":"paragraph","content":[
            {"type":"text","text":"before"},
            {"type":"tagChip","attrs":{"name":"dentist-visit"}},
            {"type":"dateChip","attrs":{"label":"Oct 27, 2026","date":"2026-10-27"}},
            {"type":"dateChip","attrs":{"label":null,"date":"2031-02-14"}},
            {"type":"dateChip","attrs":{"label":"","date":"2032-03-15"}},
            {"type":"fileAttachment","attrs":{"attachmentId":"9f2c41d0","fileName":"tax-return.pdf","fileSize":48213,"mimeType":"application/pdf"}},
            {"type":"text","text":"after"}
        ]}]}"##;
        let words = plain_text_of_body(body);
        assert_eq!(
            words.split_whitespace().collect::<Vec<_>>(),
            [
                "before", "dentist-visit", "Oct", "27,", "2026", "2031-02-14", "2032-03-15",
                "tax-return.pdf", "after"
            ]
        );
    }

    #[tokio::test]
    async fn the_library_index_holds_the_same_words_as_the_protected_space_index() {
        let dir = tempfile::tempdir().unwrap();
        let pool = migrated_pool(&dir.path().join("memories.db")).await;
        let bodies = [
            r##"{"type":"doc","attrs":{"fontFamily":"serif"},"content":[{"type":"paragraph","attrs":{"textAlign":"left"},"content":[{"type":"text","text":"lit","marks":[{"type":"highlight","attrs":{"color":"#f0a64e"}}]},{"type":"text","text":"big"}]},{"type":"bulletList","content":[{"type":"listItem","content":[{"type":"paragraph","content":[{"type":"text","text":"deep item"}]}]}]}]}"##,
            r#"[{"type":"text","text":"first"},{"type":"text","text":"second"}]"#,
            r#"{"type":"doc","content":[]}"#,
            "Set an alarm for seven",
            r##"{"type":"doc","attrs":{"fontFamily":"serif"},"content":[{"type":"paragraph","content":[{"type":"text","text":"call"},{"type":"tagChip","attrs":{"name":"dentist-visit"}},{"type":"dateChip","attrs":{"label":"Oct 27, 2026","date":"2026-10-27"}},{"type":"dateChip","attrs":{"label":null,"date":"2031-02-14"}},{"type":"text","text":"after","marks":[{"type":"link","attrs":{"name":"markname"}}]}]},{"type":"bulletList","content":[{"type":"listItem","content":[{"type":"fileAttachment","attrs":{"attachmentId":"9f2c41d0-7b1e-4c55-8a3d-0e6b2f4a1c77","fileName":"tax-return.pdf","fileSize":48213,"mimeType":"application/pdf"}}]}]},{"type":"fileAttachment","attrs":{"fileName":"packing.csv"}},{"type":"tagChip","attrs":{"name":9}},{"type":"mention","attrs":{"name":"nobody"}}]}"##,
            r#"{"type":"fileAttachment","attrs":{"fileName":"root.txt"},"content":[{"type":"tagChip","attrs":{"name":"below-chip"}}]}"#,
            r#"{"type":"doc","content":"#,
        ];
        for (position, body) in bodies.iter().enumerate() {
            let id = format!("note-{position}");
            insert_memory(&pool, &id, None, Some(body)).await;
            let indexed: String =
                sqlx::query_scalar("SELECT body FROM memories_fts WHERE memory_id = ?")
                    .bind(&id)
                    .fetch_one(&pool)
                    .await
                    .unwrap();
            assert_eq!(
                indexed.split_whitespace().collect::<Vec<_>>(),
                plain_text_of_body(body).split_whitespace().collect::<Vec<_>>(),
                "{body}"
            );
        }
    }
}
