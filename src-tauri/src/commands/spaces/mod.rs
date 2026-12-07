mod attempts;
pub mod automatic;
pub mod dashboard;
pub mod ordinary;
pub mod protect;
pub mod protected_automatic;
pub(crate) mod session_commands;
mod types;
mod upload_chunk;
pub mod vault_commands;

pub use attempts::init_attempt_state;
pub use protect::command::recover_interrupted_protections;

use std::collections::HashSet;

pub(crate) fn collect_attachment_ids_from_json_value(
    value: &serde_json::Value,
    out: &mut HashSet<String>,
) {
    match value {
        serde_json::Value::Object(map) => {
            if map.get("type").and_then(|v| v.as_str()) == Some("image") {
                if let Some(src) = map
                    .get("attrs")
                    .and_then(|attrs| attrs.get("src"))
                    .and_then(|v| v.as_str())
                {
                    if let Some(id) = crate::attachment_url::attachment_id_from_url(src) {
                        out.insert(id.to_string());
                    }
                }
            }

            for child in map.values() {
                collect_attachment_ids_from_json_value(child, out);
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                collect_attachment_ids_from_json_value(item, out);
            }
        }
        _ => {}
    }
}
