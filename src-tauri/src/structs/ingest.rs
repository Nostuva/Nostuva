use crate::privacy::LocationChoice;
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct IngestInput {
    pub bytes_base64: String,
    pub original_name: Option<String>,
    pub mime_type: String,
    pub create_memory: bool,
    #[serde(default)]
    pub space_id: Option<String>,
    #[serde(default)]
    pub location_choice: Option<LocationChoice>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct IngestResult {
    pub attachment_id: String,
    pub hash: String,
    pub mime_type: String,
    pub byte_size: u64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub memory_id: Option<String>,
}
