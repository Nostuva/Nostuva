use serde::{Deserialize, Serialize};

macro_rules! wire_enum {
    ($name:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
        pub enum $name {
            $(#[serde(rename = $text)] $variant),+
        }

        impl $name {
            pub fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $text),+
                }
            }

            pub fn parse(text: &str) -> Option<Self> {
                match text {
                    $($text => Some(Self::$variant),)+
                    _ => None,
                }
            }
        }
    };
}

wire_enum!(TagOrigin {
    User => "user",
    Auto => "auto",
});

wire_enum!(DateSource {
    Saved => "saved",
    Capture => "capture",
    Hand => "hand",
});

wire_enum!(TaskState {
    Pending => "pending",
    Completed => "completed",
    Canceled => "canceled",
});

wire_enum!(PreviousTaskState {
    Completed => "completed",
    Canceled => "canceled",
});

wire_enum!(CounterKind {
    IncreaseAuto => "increase_auto",
    IncreaseManual => "increase_manual",
    Decrease => "decrease",
});

wire_enum!(ScheduleKind {
    Reminder => "reminder",
    TodoReset => "todo_reset",
});

wire_enum!(ScheduleMode {
    Once => "once",
    Recurring => "recurring",
});

wire_enum!(ScheduleFrequency {
    Weekly => "weekly",
    Monthly => "monthly",
    Yearly => "yearly",
});

wire_enum!(TimeMode {
    Exact => "exact",
    Random => "random",
});

wire_enum!(DaySection {
    Morning => "morning",
    Afternoon => "afternoon",
    Night => "night",
});

wire_enum!(ContentMode {
    Auto => "auto",
    MediaThumbnail => "media_thumbnail",
    NoteExcerpt => "note_excerpt",
    Custom => "custom",
});

wire_enum!(RepeatUnit {
    Day => "day",
    Week => "week",
    Month => "month",
    Year => "year",
});

wire_enum!(MonthlyMode {
    Monthdays => "monthdays",
    NthWeekday => "nth_weekday",
});

wire_enum!(EndMode {
    Never => "never",
    Date => "date",
    Count => "count",
});

wire_enum!(TargetScope {
    Memory => "memory",
    Tasks => "tasks",
});

wire_enum!(ResetSource {
    Manual => "manual",
    Scheduled => "scheduled",
});

wire_enum!(VoiceSource {
    Microphone => "microphone",
    System => "system",
});

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MemoryRecord {
    pub id: String,
    pub kind: String,
    pub title: Option<String>,
    pub body: Option<String>,
    pub description: Option<String>,
    pub source_url: Option<String>,
    pub source_kind: Option<String>,
    pub payload_json: Option<String>,
    pub is_pinned: bool,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    pub date_at: i64,
    pub date_source: DateSource,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TagRecord {
    pub tag_key: String,
    pub tag_name: Option<String>,
    pub added_by: TagOrigin,
    pub explicit: bool,
    pub confidence: Option<f64>,
    pub source: Option<String>,
}

impl TagRecord {
    pub fn user(tag_key: impl Into<String>) -> Self {
        Self {
            tag_key: tag_key.into(),
            tag_name: None,
            added_by: TagOrigin::User,
            explicit: true,
            confidence: None,
            source: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemovedTagRecord {
    pub tag_key: String,
    pub removed_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileThumbnailRecord {
    pub mime_type: String,
    pub byte_size: i64,
    pub width: Option<i64>,
    pub height: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileRecord {
    pub content_hash: String,
    pub mime_type: String,
    pub byte_size: i64,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub original_name: Option<String>,
    pub created_at: i64,
    pub thumbnail: Option<FileThumbnailRecord>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AttachmentRecord {
    pub content_hash: String,
    pub position: Option<i64>,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PdfAnnotationRecord {
    pub original_content_hash: String,
    pub layer_content_hash: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VoiceRecord {
    pub attachment_content_hash: Option<String>,
    pub duration_ms: i64,
    pub sample_rate: i64,
    pub channels: i64,
    pub codec: String,
    pub source: VoiceSource,
    pub transcript: Option<String>,
    pub transcript_status: String,
    pub waveform: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ColorRecord {
    pub lab_l: i64,
    pub lab_a: i64,
    pub lab_b: i64,
    pub weight: f64,
    pub hex_color: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignalRecord {
    pub id: String,
    pub signal_type: String,
    pub producer: String,
    pub confidence: Option<f64>,
    pub data_json: String,
    pub version: Option<String>,
    pub created_at: i64,
    pub colors: Vec<ColorRecord>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TodoRecord {
    pub last_reset_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskItemRecord {
    pub id: String,
    pub position: i64,
    pub text: Option<String>,
    pub state: TaskState,
    pub comment: Option<String>,
    pub deleted_at: Option<i64>,
    pub last_transition_at: Option<i64>,
    pub last_reset_at: Option<i64>,
    pub completed_count: i64,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CounterRecord {
    pub kind: CounterKind,
    pub start_date: String,
    pub target_date: Option<String>,
    pub total_count: i64,
    pub days_count: i64,
    pub current_streak: i64,
    pub best_streak: i64,
    pub last_increment_date: Option<String>,
    pub timezone: Option<String>,
    pub text_color: Option<String>,
    pub glow_color: Option<String>,
    pub scene: Option<String>,
    pub continue_as_since: i64,
    pub origin_kind: Option<CounterKind>,
    pub origin_start_date: Option<String>,
    pub origin_target_date: Option<String>,
    pub converted_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CounterEntryRecord {
    pub id: String,
    pub entry_date: String,
    pub increment_count: i64,
    pub note: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScheduleDayRecord {
    pub id: String,
    pub weekday: Option<i64>,
    pub month: Option<i64>,
    pub monthday: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScheduleTargetRecord {
    pub target_scope: TargetScope,
    pub task_item_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OccurrenceRecord {
    pub id: String,
    pub kind: String,
    pub fire_at: i64,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScheduleRecord {
    pub id: String,
    pub kind: ScheduleKind,
    pub enabled: bool,
    pub mode: ScheduleMode,
    pub once_at: Option<i64>,
    pub freq: Option<ScheduleFrequency>,
    pub time_mode: Option<TimeMode>,
    pub hour: Option<i64>,
    pub minute: Option<i64>,
    pub day_section: Option<DaySection>,
    pub timezone: Option<String>,
    pub content_mode: ContentMode,
    pub custom_title: Option<String>,
    pub custom_body: Option<String>,
    pub channel: String,
    pub action_set: Option<String>,
    pub horizon_until: Option<i64>,
    pub repeat_unit: Option<RepeatUnit>,
    pub repeat_interval: i64,
    pub anchor_at: Option<i64>,
    pub monthly_mode: Option<MonthlyMode>,
    pub nth_week: Option<i64>,
    pub nth_weekday: Option<i64>,
    pub end_mode: EndMode,
    pub end_at: Option<i64>,
    pub end_count: Option<i64>,
    pub remind_before_minutes: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
    pub days: Vec<ScheduleDayRecord>,
    pub targets: Vec<ScheduleTargetRecord>,
    pub occurrences: Vec<OccurrenceRecord>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResetEventTaskRecord {
    pub task_item_id: String,
    pub previous_state: PreviousTaskState,
    pub task_comment: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResetEventRecord {
    pub id: String,
    pub target_scope: TargetScope,
    pub source: ResetSource,
    pub schedule_id: Option<String>,
    pub occurrence_id: Option<String>,
    pub reset_at: i64,
    pub comment: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub tasks: Vec<ResetEventTaskRecord>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkRecord {
    pub id: String,
    pub target_memory_id: String,
    pub link_type: String,
    pub label: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpaceMembershipRecord {
    pub space_id: String,
    pub position: Option<i64>,
    pub added_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpaceLayoutRecord {
    pub space_id: String,
    pub x: f64,
    pub y: f64,
    pub is_pinned: bool,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpaceRemovalRecord {
    pub space_id: String,
    pub removed_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MemoryAggregateV1 {
    pub memory: MemoryRecord,
    pub tags: Vec<TagRecord>,
    pub removed_tags: Vec<RemovedTagRecord>,
    pub files: Vec<FileRecord>,
    pub attachments: Vec<AttachmentRecord>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pdf_annotations: Vec<PdfAnnotationRecord>,
    pub voice: Option<VoiceRecord>,
    pub signals: Vec<SignalRecord>,
    pub todo: Option<TodoRecord>,
    pub task_items: Vec<TaskItemRecord>,
    pub counter: Option<CounterRecord>,
    pub counter_entries: Vec<CounterEntryRecord>,
    pub schedules: Vec<ScheduleRecord>,
    pub reset_events: Vec<ResetEventRecord>,
    pub outgoing_links: Vec<LinkRecord>,
    pub space_memberships: Vec<SpaceMembershipRecord>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub space_removals: Vec<SpaceRemovalRecord>,
    pub space_layouts: Vec<SpaceLayoutRecord>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpaceDescriptorV1 {
    pub id: String,
    pub name: Option<String>,
    pub slug: String,
    pub query_string: String,
    pub icon: Option<String>,
    pub image: Option<FileRecord>,
    pub created_at: i64,
    pub updated_at: i64,
    pub locked_tags: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hide_from_dashboard: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backdrop: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TagDescriptorV1 {
    pub tag_key: String,
    pub tag_name: String,
    pub color: Option<String>,
    pub icon: Option<String>,
    pub system_behavior: Option<String>,
}
