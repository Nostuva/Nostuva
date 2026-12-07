use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkJobState {
    Pending,
    Ready,
    Retry,
    Disabled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkDisabledReason {
    Privacy,
    PrivateAddress,
    NonHtml,
    TooLarge,
    UnsupportedPlatform,
}

impl LinkDisabledReason {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "privacy" => Ok(Self::Privacy),
            "private_address" => Ok(Self::PrivateAddress),
            "non_html" => Ok(Self::NonHtml),
            "too_large" => Ok(Self::TooLarge),
            "unsupported_platform" => Ok(Self::UnsupportedPlatform),
            _ => Err("Invalid link disabled reason".to_string()),
        }
    }
}

impl LinkJobState {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "pending" => Ok(Self::Pending),
            "ready" => Ok(Self::Ready),
            "retry" => Ok(Self::Retry),
            "disabled" => Ok(Self::Disabled),
            _ => Err("Invalid link job state".into()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptureMode {
    Automatic,
    Manual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScreenshotRole {
    Phone,
    Desktop,
}

impl ScreenshotRole {
    pub const ALL: [Self; 2] = [Self::Phone, Self::Desktop];

    pub fn css_size(self) -> (u32, u32) {
        match self {
            Self::Phone => (390, 844),
            Self::Desktop => (1440, 900),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkImage {
    pub content_hash: String,
    pub source_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenshotReference {
    pub role: ScreenshotRole,
    pub content_hash: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkDetails {
    pub schema_version: u32,
    pub resolved_url: Option<String>,
    pub title: Option<String>,
    pub description: Option<String>,
    pub readable_text: String,
    pub main_image: Option<LinkImage>,
    pub icon: Option<LinkImage>,
    pub screenshots: Vec<ScreenshotReference>,
    pub fetched_at: Option<i64>,
    pub captured_at: Option<i64>,
    pub site: Option<serde_json::Value>,
    #[serde(flatten)]
    pub extra: std::collections::BTreeMap<String, serde_json::Value>,
}

impl Default for LinkDetails {
    fn default() -> Self {
        Self {
            schema_version: 1,
            resolved_url: None,
            title: None,
            description: None,
            readable_text: String::new(),
            main_image: None,
            icon: None,
            screenshots: Vec::new(),
            fetched_at: None,
            captured_at: None,
            site: None,
            extra: std::collections::BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkJob {
    pub job_id: String,
    pub memory_id: String,
    pub source_url: String,
    pub fetch_generation: String,
    pub capture_generation: String,
    pub fetch_state: LinkJobState,
    pub capture_state: LinkJobState,
    pub attempts: u32,
    pub retry_at: Option<i64>,
    pub last_error: Option<String>,
    pub disabled_reason: Option<LinkDisabledReason>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkMemory {
    pub memory_id: String,
    pub source_url: String,
    pub title: Option<String>,
    pub description: Option<String>,
    pub details: LinkDetails,
    pub job: Option<LinkJob>,
    pub mode: CaptureMode,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreateLinkInput {
    pub url: String,
    pub request_id: Option<String>,
    pub space_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdateLinkInput {
    pub memory_id: String,
    pub expected_source_url: String,
    pub expected_title: Option<String>,
    pub expected_description: Option<String>,
    pub url: String,
    pub title: Option<String>,
    pub description: Option<String>,
}
