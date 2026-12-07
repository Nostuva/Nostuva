use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct LockedSpaceCandidate {
    pub id: String,
    pub slug: String,
    pub name: Option<String>,
    pub icon: Option<String>,
    pub image_attachment_id: Option<String>,
    pub memory_count: i64,
}
