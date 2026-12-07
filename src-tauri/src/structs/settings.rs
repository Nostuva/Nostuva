use serde::{Deserialize, Serialize};

/// An OpenRouter model with the inputs it reads, as listed when it was chosen.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CloudModel {
    pub id: String,
    #[serde(default)]
    pub inputs: Vec<String>,
    /// Supports strict `json_schema` answers; otherwise the request asks for a JSON object.
    #[serde(default)]
    pub json_schema: bool,
}

impl CloudModel {
    pub fn reads(&self, input: &str) -> bool {
        !self.id.trim().is_empty() && self.inputs.iter().any(|known| known == input)
    }
}

/// A memory kind with its own Cloud AI row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CloudKind {
    Photos,
    NotesLinks,
    Pdfs,
    Voice,
    Video,
}

impl CloudKind {
    pub const ALL: [CloudKind; 5] = [
        CloudKind::Photos,
        CloudKind::NotesLinks,
        CloudKind::Pdfs,
        CloudKind::Voice,
        CloudKind::Video,
    ];

    /// The input a model must read to analyse this kind.
    pub fn input(self) -> &'static str {
        match self {
            // A video is sent as a few still frames, never the file.
            CloudKind::Photos | CloudKind::Video => "image",
            // OpenRouter turns a PDF into text first, so any model that reads text can describe it.
            CloudKind::NotesLinks | CloudKind::Pdfs => "text",
            CloudKind::Voice => "audio",
        }
    }
}

/// One memory kind's row: its switch and its model (`None` is "Same as main").
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CloudKindSetting {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub model: Option<CloudModel>,
    /// Memories saved at or after this time (ms) are analysed on their own; set by Rust, never by the page.
    #[serde(default)]
    pub since: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CloudAiConfig {
    #[serde(default, skip_serializing)]
    pub api_key: Option<String>,
    #[serde(default)]
    pub main_model: Option<CloudModel>,
    #[serde(default)]
    pub allow_data_collection: bool,
    #[serde(default)]
    pub photos: CloudKindSetting,
    #[serde(default)]
    pub notes_links: CloudKindSetting,
    #[serde(default)]
    pub pdfs: CloudKindSetting,
    #[serde(default)]
    pub voice: CloudKindSetting,
    #[serde(default)]
    pub video: CloudKindSetting,
    /// Read PDFs with Mistral OCR ($2 per 1,000 pages) instead of the free converter.
    #[serde(default)]
    pub pdf_ocr: bool,
}

impl CloudAiConfig {
    pub fn row(&self, kind: CloudKind) -> &CloudKindSetting {
        match kind {
            CloudKind::Photos => &self.photos,
            CloudKind::NotesLinks => &self.notes_links,
            CloudKind::Pdfs => &self.pdfs,
            CloudKind::Voice => &self.voice,
            CloudKind::Video => &self.video,
        }
    }

    pub fn row_mut(&mut self, kind: CloudKind) -> &mut CloudKindSetting {
        match kind {
            CloudKind::Photos => &mut self.photos,
            CloudKind::NotesLinks => &mut self.notes_links,
            CloudKind::Pdfs => &mut self.pdfs,
            CloudKind::Voice => &mut self.voice,
            CloudKind::Video => &mut self.video,
        }
    }

    /// The model that analyses `kind`, or `None` when its row is off or its model can't read that kind.
    pub fn model_for(&self, kind: CloudKind) -> Option<&CloudModel> {
        let row = self.row(kind);
        if !row.enabled {
            return None;
        }
        row.model
            .as_ref()
            .or(self.main_model.as_ref())
            .filter(|model| model.reads(kind.input()))
    }

    /// Keeps each row's `since` from `before`, starting it at `now` when the row is switched on.
    pub fn keep_since(&mut self, before: &CloudAiConfig, now: i64) {
        for kind in CloudKind::ALL {
            let old = before.row(kind);
            let row = self.row_mut(kind);
            row.since = match (row.enabled, old.enabled) {
                (false, _) => None,
                (true, true) => old.since.or(Some(now)),
                (true, false) => Some(now),
            };
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnrichmentSettings {
    pub auto_enrich_on_import: bool,
    pub enabled_producers: Vec<String>,
    pub max_concurrent_jobs: usize,
    #[serde(default)]
    pub cloud_ai: CloudAiConfig,
}

impl Default for EnrichmentSettings {
    fn default() -> Self {
        Self {
            auto_enrich_on_import: true,
            enabled_producers: vec![
                "color".to_string(),
                "embedding".to_string(),
                "ocr".to_string(),
                "tag_synthesis".to_string(),
            ],
            max_concurrent_jobs: 2,
            cloud_ai: CloudAiConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct EnrichmentSettingsView {
    #[serde(flatten)]
    pub settings: EnrichmentSettings,
    pub has_openrouter_key: bool,
    pub cloud_pause: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(id: &str, inputs: &[&str]) -> CloudModel {
        CloudModel {
            id: id.into(),
            inputs: inputs.iter().map(|input| input.to_string()).collect(),
            json_schema: false,
        }
    }

    #[test]
    fn api_key_is_read_but_never_written() {
        let settings: EnrichmentSettings = serde_json::from_str(
            r#"{"auto_enrich_on_import":true,"enabled_producers":[],"max_concurrent_jobs":2,
                "cloud_ai":{"api_key":"sk-or-secret"}}"#,
        )
        .unwrap();
        assert_eq!(settings.cloud_ai.api_key.as_deref(), Some("sk-or-secret"));

        let written = serde_json::to_string(&settings).unwrap();
        assert!(!written.contains("sk-or-secret"));
        assert!(!written.contains("api_key"));
    }

    #[test]
    fn photos_use_their_own_model_or_a_main_model_that_reads_images() {
        let mut config = CloudAiConfig {
            main_model: Some(model("text/only", &["text"])),
            ..Default::default()
        };
        let photos = |config: &CloudAiConfig| config.model_for(CloudKind::Photos).map(|m| m.id.clone());
        assert_eq!(photos(&config), None, "row is off");

        config.photos.enabled = true;
        assert_eq!(photos(&config), None, "main model can't read images");

        config.main_model = Some(model("sees/images", &["text", "image"]));
        assert_eq!(photos(&config).unwrap(), "sees/images");

        config.photos.model = Some(model("photo/model", &["image"]));
        assert_eq!(photos(&config).unwrap(), "photo/model");

        config.photos.model = Some(model("", &["image"]));
        assert_eq!(photos(&config), None, "empty model id");
    }

    #[test]
    fn notes_and_links_need_a_model_that_reads_text() {
        let mut config = CloudAiConfig {
            main_model: Some(model("sees/images", &["image"])),
            ..Default::default()
        };
        config.notes_links.enabled = true;
        assert_eq!(config.model_for(CloudKind::NotesLinks), None);
        config.notes_links.model = Some(model("reads/text", &["text"]));
        assert_eq!(config.model_for(CloudKind::NotesLinks).unwrap().id, "reads/text");
    }

    #[test]
    fn a_row_starts_sending_from_when_it_is_switched_on() {
        let off = CloudAiConfig::default();
        let mut on = CloudAiConfig::default();
        on.notes_links.enabled = true;
        on.notes_links.since = Some(0);
        on.keep_since(&off, 1_000);
        assert_eq!(on.notes_links.since, Some(1_000), "the page can't backdate a row");

        let mut later = on.clone();
        later.notes_links.since = Some(0);
        later.keep_since(&on, 2_000);
        assert_eq!(later.notes_links.since, Some(1_000), "staying on keeps the start");

        let mut switched_off = later.clone();
        switched_off.notes_links.enabled = false;
        switched_off.keep_since(&later, 3_000);
        assert_eq!(switched_off.notes_links.since, None);
        assert_eq!(switched_off.photos.since, None);
    }
}
