use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum UiPreferenceKey {
    SceneEnabled,
    SceneMotion,
    SceneTime,
    SceneHour,
    WritingSpace,
    KeyboardHeight,
    PanelPlacement,
    ConfirmedPastDays,
    PosterFailures,
}

impl UiPreferenceKey {
    pub const ALL: [Self; 9] = [
        Self::SceneEnabled,
        Self::SceneMotion,
        Self::SceneTime,
        Self::SceneHour,
        Self::WritingSpace,
        Self::KeyboardHeight,
        Self::PanelPlacement,
        Self::ConfirmedPastDays,
        Self::PosterFailures,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::SceneEnabled => "sceneEnabled",
            Self::SceneMotion => "sceneMotion",
            Self::SceneTime => "sceneTime",
            Self::SceneHour => "sceneHour",
            Self::WritingSpace => "writingSpace",
            Self::KeyboardHeight => "keyboardHeight",
            Self::PanelPlacement => "panelPlacement",
            Self::ConfirmedPastDays => "confirmedPastDays",
            Self::PosterFailures => "posterFailures",
        }
    }

    pub fn legacy_key(self) -> &'static str {
        match self {
            Self::SceneEnabled => "nostuva:scene",
            Self::SceneMotion => "nostuva:scene-motion",
            Self::SceneTime => "nostuva:scene-time",
            Self::SceneHour => "nostuva:scene-hour",
            Self::WritingSpace => "nostuva.writing-space",
            Self::KeyboardHeight => "nostuva.keyboard-height",
            Self::PanelPlacement => "nostuva.panel-placement",
            Self::ConfirmedPastDays => "nostuva.counter.confirmedPastDays",
            Self::PosterFailures => "nostuva.posterFailures.v1",
        }
    }

    pub fn storage_key(self) -> String {
        format!("ui_preferences.{}", self.name())
    }
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WritingSpacePreferences {
    pub count_mode: String,
    pub panel_section: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct PosterFailurePreference {
    pub at: u64,
    pub strikes: u32,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UiPreferences {
    pub scene_enabled: bool,
    pub scene_motion: String,
    pub scene_time: String,
    pub scene_hour: f64,
    pub writing_space: WritingSpacePreferences,
    pub keyboard_height: Option<f64>,
    pub panel_placement: String,
    pub confirmed_past_days: Vec<String>,
    pub poster_failures: BTreeMap<String, PosterFailurePreference>,
}
