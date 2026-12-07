use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResultItem {
    pub memory_id: String,
    pub score: f32,
    pub match_sources: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColorSearchResult {
    pub memory_id: String,
    pub total_weight: f32,
    pub hex_colors: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SearchedMemory {
    pub id: String,
    #[serde(rename = "type")]
    pub memory_type: String,
    pub title: Option<String>,
    pub body: Option<String>,
    pub description: Option<String>,
    pub source_url: Option<String>,
    pub source_kind: Option<String>,
    pub payload_json: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    pub is_pinned: i64,
    pub date_at: i64,
    pub attachments: serde_json::Value,
    /// A voice memory's `{ duration_ms, waveform }` for its card.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice_card: Option<serde_json::Value>,
    pub score: f32,
    pub match_sources: Vec<String>,
}
