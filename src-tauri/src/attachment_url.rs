pub(crate) fn attachment_id_from_url(src: &str) -> Option<&str> {
    let candidate = src
        .strip_prefix("attachment://localhost/")
        .or_else(|| src.strip_prefix("attachment://"))
        .or_else(|| src.strip_prefix("http://attachment.localhost/"))?;
    let id = candidate.split('?').next()?;
    (!id.is_empty() && id.bytes().all(|c| c.is_ascii_hexdigit())).then_some(id)
}

pub(crate) fn rewrite_attachment_refs(
    body: &str,
    swap: impl Fn(&str) -> Option<String>,
) -> Option<String> {
    let mut json: serde_json::Value = serde_json::from_str(body).ok()?;
    let changed = rewrite_node(&mut json, &swap);
    changed.then(|| json.to_string())
}

fn rewrite_node(node: &mut serde_json::Value, swap: &impl Fn(&str) -> Option<String>) -> bool {
    let mut changed = false;
    match node {
        serde_json::Value::Object(map) => {
            let is_image = map.get("type").and_then(|kind| kind.as_str()) == Some("image");
            if let Some(serde_json::Value::Object(attrs)) = map.get_mut("attrs") {
                if is_image {
                    if let Some(src) = attrs.get("src").and_then(|src| src.as_str()) {
                        let suffix = src.split_once('?').map(|(_, query)| format!("?{query}"));
                        if let Some(next) = attachment_id_from_url(src).and_then(swap) {
                            attrs.insert(
                                "src".to_string(),
                                format!("attachment://{next}{}", suffix.unwrap_or_default()).into(),
                            );
                            changed = true;
                        }
                    }
                }
                if let Some(next) = attrs
                    .get("attachmentId")
                    .and_then(|id| id.as_str())
                    .and_then(swap)
                {
                    attrs.insert("attachmentId".to_string(), next.into());
                    changed = true;
                }
            }
            for child in map.values_mut() {
                changed |= rewrite_node(child, swap);
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                changed |= rewrite_node(item, swap);
            }
        }
        _ => {}
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::attachment_id_from_url;

    #[test]
    fn note_image_addresses_share_one_id_parser() {
        for prefix in [
            "attachment://localhost/",
            "attachment://",
            "http://attachment.localhost/",
        ] {
            for query in ["", "?thumb=7", "?playback=wav&v=2"] {
                let src = format!("{prefix}abc123DEF{query}");
                assert_eq!(attachment_id_from_url(&src), Some("abc123DEF"));
            }
        }
        for src in [
            "https://example.com/abc123",
            "data:image/png;base64,abc123",
            "blob:abc123",
            "attachment://localhost/",
            "attachment://",
            "attachment://localhost/not-an-id",
            "attachment://localhost/abc123/def",
            "attachment://localhost/?thumb=7",
            "http://attachment.localhost.evil/abc123",
        ] {
            assert_eq!(attachment_id_from_url(src), None, "{src}");
        }
    }

    #[test]
    fn attachment_refs_are_swapped_in_images_and_file_blocks() {
        let body = r#"{"type":"doc","content":[{"type":"image","attrs":{"src":"attachment://localhost/aa11?thumb=7"}},{"type":"fileAttachment","attrs":{"attachmentId":"bb22","fileName":"x"}},{"type":"paragraph","content":[{"type":"text","text":"attachment://aa11"}]}]}"#;
        let swapped = super::rewrite_attachment_refs(body, |id| match id {
            "aa11" => Some("cc33".to_string()),
            "bb22" => Some("dd44".to_string()),
            _ => None,
        })
        .unwrap();
        assert!(swapped.contains(r#""src":"attachment://cc33?thumb=7""#));
        assert!(swapped.contains(r#""attachmentId":"dd44""#));
        assert!(swapped.contains(r#""text":"attachment://aa11""#));
        assert_eq!(super::rewrite_attachment_refs(body, |_| None), None);
    }
}
