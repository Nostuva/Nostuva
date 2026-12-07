use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleDayInput {
    pub weekday: Option<i32>,
    pub month: Option<i32>,
    pub monthday: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpsertMemoryScheduleInput {
    pub id: Option<String>,
    pub memory_id: String,
    pub kind: String,
    pub enabled: Option<bool>,
    pub mode: String,
    pub once_at: Option<i64>,
    pub freq: Option<String>,
    pub time_mode: Option<String>,
    pub hour: Option<i32>,
    pub minute: Option<i32>,
    pub day_section: Option<String>,
    pub timezone: Option<String>,
    pub content_mode: Option<String>,
    pub custom_title: Option<String>,
    pub custom_body: Option<String>,
    pub channel: String,
    pub action_set: Option<String>,
    pub target_scope: Option<String>,
    pub task_item_ids: Option<Vec<String>>,
    pub days: Vec<ScheduleDayInput>,
    pub repeat_unit: Option<String>,
    pub repeat_interval: Option<i64>,
    pub anchor_at: Option<i64>,
    pub monthly_mode: Option<String>,
    pub nth_week: Option<i32>,
    pub nth_weekday: Option<i32>,
    pub end_mode: Option<String>,
    pub end_at: Option<i64>,
    pub end_count: Option<i64>,
    pub remind_before_minutes: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryScheduleRow {
    pub id: String,
    pub memory_id: String,
    pub kind: String,
    pub enabled: bool,
    pub mode: String,
    pub once_at: Option<i64>,
    pub freq: Option<String>,
    pub time_mode: Option<String>,
    pub hour: Option<i32>,
    pub minute: Option<i32>,
    pub day_section: Option<String>,
    pub timezone: Option<String>,
    pub content_mode: String,
    pub custom_title: Option<String>,
    pub custom_body: Option<String>,
    pub channel: String,
    pub action_set: Option<String>,
    pub horizon_until: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
    pub days: Vec<ScheduleDayInput>,
    pub repeat_unit: Option<String>,
    pub repeat_interval: i64,
    pub anchor_at: Option<i64>,
    pub monthly_mode: Option<String>,
    pub nth_week: Option<i32>,
    pub nth_weekday: Option<i32>,
    pub end_mode: String,
    pub end_at: Option<i64>,
    pub end_count: Option<i64>,
    pub remind_before_minutes: Option<i64>,
    pub target_scope: String,
    pub task_item_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleOccurrenceRow {
    pub id: String,
    pub schedule_id: String,
    pub memory_id: String,
    pub kind: String,
    pub fire_at: i64,
    pub status: String,
    pub attempts: i32,
    pub last_error: Option<String>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioDeviceInfo {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceRecordingResult {
    pub memory_id: String,
    pub attachment_id: String,
    pub duration_ms: i64,
}
