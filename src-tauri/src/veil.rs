use serde_json::{Map, Value};

pub const MASK: &str = "\u{2592}\u{2592}\u{2592}";

pub fn is_veiled(node: &Map<String, Value>) -> bool {
    node.get("marks")
        .and_then(Value::as_array)
        .is_some_and(|marks| {
            marks
                .iter()
                .any(|mark| mark.get("type").and_then(Value::as_str) == Some("veil"))
        })
}

fn is_veiled_text(node: &Value) -> bool {
    node.as_object()
        .is_some_and(|map| map.contains_key("text") && is_veiled(map))
}

fn mask_node(node: &mut Value) {
    let Some(content) = node.get_mut("content").and_then(Value::as_array_mut) else {
        return;
    };
    let mut masked: Vec<Value> = Vec::with_capacity(content.len());
    for mut child in content.drain(..) {
        if is_veiled_text(&child) {
            let after_mask = masked.last().is_some_and(is_veiled_text);
            if !after_mask {
                masked.push(serde_json::json!({ "type": "text", "text": MASK, "marks": [{ "type": "veil" }] }));
            }
            continue;
        }
        mask_node(&mut child);
        masked.push(child);
    }
    *content = masked;
}

pub fn mask_body(body: &str) -> String {
    match serde_json::from_str::<Value>(body) {
        Ok(mut document @ Value::Object(_)) => {
            mask_node(&mut document);
            document.to_string()
        }
        _ => body.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BODY: &str = r#"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"Pay "},{"type":"text","text":"the landlord","marks":[{"type":"veil","attrs":{"id":"a"}}]},{"type":"text","text":" soon","marks":[{"type":"bold"}]}]}]}"#;

    #[test]
    fn masked_body_never_carries_the_veiled_words() {
        let masked = mask_body(BODY);
        assert!(!masked.contains("landlord"));
        assert!(masked.contains(MASK));
        assert!(masked.contains("Pay "));
        assert!(masked.contains(" soon"));
    }

    #[test]
    fn adjacent_veiled_runs_collapse_into_one_mask() {
        let body = r#"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"one","marks":[{"type":"veil","attrs":{"id":"a"}},{"type":"bold"}]},{"type":"text","text":"two","marks":[{"type":"veil","attrs":{"id":"a"}}]}]}]}"#;
        assert_eq!(mask_body(body).matches(MASK).count(), 1);
    }

    #[test]
    fn plain_text_bodies_pass_through() {
        assert_eq!(mask_body("not json"), "not json");
    }

    #[test]
    fn a_text_node_without_a_veil_mark_is_not_veiled() {
        let node =
            serde_json::json!({ "type": "text", "text": "x", "marks": [{ "type": "bold" }] });
        assert!(!is_veiled(node.as_object().unwrap()));
    }
}
