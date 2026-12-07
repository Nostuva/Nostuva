use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "TEXT", rename_all = "snake_case")]
pub enum JobType {
    Color,
    Embedding,
    Ocr,
    Vlm,
    VlmTagging,
    Transcription,
}

impl fmt::Display for JobType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            JobType::Color => write!(f, "color"),
            JobType::Embedding => write!(f, "embedding"),
            JobType::Ocr => write!(f, "ocr"),
            JobType::Vlm => write!(f, "vlm"),
            JobType::VlmTagging => write!(f, "vlm_tagging"),
            JobType::Transcription => write!(f, "transcription"),
        }
    }
}

impl TryFrom<&str> for JobType {
    type Error = String;

    fn try_from(s: &str) -> Result<Self, Self::Error> {
        match s {
            "color" => Ok(JobType::Color),
            "embedding" => Ok(JobType::Embedding),
            "ocr" => Ok(JobType::Ocr),
            "vlm" => Ok(JobType::Vlm),
            "vlm_tagging" => Ok(JobType::VlmTagging),
            "transcription" => Ok(JobType::Transcription),
            other => Err(format!("Unknown job type: {}", other)),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct EnrichmentJob {
    pub id: String,
    pub memory_id: String,
    pub job_type: JobType,
    pub status: String,
    pub priority: Option<i32>,
    pub error: Option<String>,
    pub created_at: i64,
    pub started_at: Option<i64>,
    pub completed_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnrichmentStats {
    pub pending: i64,
    pub running: i64,
    pub completed: i64,
    pub failed: i64,
    pub total: i64,
}
