use crate::structs::ui_preferences::{PosterFailurePreference, UiPreferenceKey};
use chrono::NaiveDate;
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;

pub(super) const MAX_VALUE_BYTES: usize = 1_048_576;
const MAX_CONFIRMATIONS: usize = 10_000;
const MAX_POSTER_FAILURES: usize = 2_000;
const POSTER_RETENTION_MS: u64 = 14 * 24 * 60 * 60 * 1000;

pub(super) fn default_value(key: UiPreferenceKey) -> Value {
    match key {
        UiPreferenceKey::SceneEnabled => json!(true),
        UiPreferenceKey::SceneMotion => json!("full"),
        UiPreferenceKey::SceneTime => json!("follow"),
        UiPreferenceKey::SceneHour => json!(18.0),
        UiPreferenceKey::WritingSpace => json!({"countMode":"characters","panelSection":"page"}),
        UiPreferenceKey::KeyboardHeight => Value::Null,
        UiPreferenceKey::PanelPlacement => json!("docked"),
        UiPreferenceKey::ConfirmedPastDays => json!([]),
        UiPreferenceKey::PosterFailures => json!({}),
    }
}

fn member(value: &Value, allowed: &[&str]) -> Option<Value> {
    value
        .as_str()
        .filter(|text| allowed.contains(text))
        .map(|text| json!(text))
}

fn bounded_number(value: &Value, min: f64, max: f64) -> Option<f64> {
    value
        .as_f64()
        .filter(|number| number.is_finite() && *number >= min && *number <= max)
}

fn valid_confirmation(value: &str) -> bool {
    let Some((id, date)) = value.rsplit_once(':') else {
        return false;
    };
    !id.is_empty()
        && id.len() <= 128
        && !id.chars().any(char::is_control)
        && date.len() == 10
        && NaiveDate::parse_from_str(date, "%Y-%m-%d")
            .is_ok_and(|parsed| parsed.format("%Y-%m-%d").to_string() == date)
}

fn confirmations(value: &Value) -> Option<Value> {
    let values = value.as_array()?;
    let valid: BTreeSet<&str> = values
        .iter()
        .filter_map(Value::as_str)
        .filter(|value| valid_confirmation(value))
        .collect();
    let mut newest: Vec<&str> = valid.into_iter().collect();
    newest.sort_by(|a, b| {
        b.rsplit_once(':')
            .unwrap()
            .1
            .cmp(a.rsplit_once(':').unwrap().1)
            .then_with(|| a.cmp(b))
    });
    newest.truncate(MAX_CONFIRMATIONS);
    Some(json!(newest))
}

fn poster_failures(value: &Value, now: u64) -> Option<Value> {
    let values = value.as_object()?;
    let mut valid: Vec<(&String, PosterFailurePreference)> = values
        .iter()
        .filter_map(|(key, value)| {
            if key.is_empty() || key.len() > 512 || key.chars().any(char::is_control) {
                return None;
            }
            let failure: PosterFailurePreference = serde_json::from_value(value.clone()).ok()?;
            if failure.strikes == 0 || failure.at > now || now - failure.at >= POSTER_RETENTION_MS {
                return None;
            }
            Some((key, failure))
        })
        .collect();
    valid.sort_by(|a, b| b.1.at.cmp(&a.1.at).then_with(|| a.0.cmp(b.0)));
    valid.truncate(MAX_POSTER_FAILURES);
    serde_json::to_value(
        valid
            .into_iter()
            .map(|(key, value)| (key.clone(), value))
            .collect::<std::collections::BTreeMap<_, _>>(),
    )
    .ok()
}

pub(super) fn normalize(key: UiPreferenceKey, value: &Value, now: u64) -> Option<Value> {
    match key {
        UiPreferenceKey::SceneEnabled => value.as_bool().map(|value| json!(value)),
        UiPreferenceKey::SceneMotion => member(value, &["full", "calm", "still"]),
        UiPreferenceKey::SceneTime => member(value, &["follow", "lock"]),
        UiPreferenceKey::SceneHour => bounded_number(value, 0.0, 23.5)
            .filter(|number| (number * 2.0).fract() == 0.0)
            .map(|value| json!(value)),
        UiPreferenceKey::WritingSpace => {
            let values = value.as_object()?;
            Some(json!({
                "countMode": values.get("countMode").and_then(|value| member(value, &["characters", "words", "hidden"])).unwrap_or(json!("characters")),
                "panelSection": values.get("panelSection").and_then(|value| member(value, &["page", "note"])).unwrap_or(json!("page"))
            }))
        }
        UiPreferenceKey::KeyboardHeight => {
            if value.is_null() {
                Some(Value::Null)
            } else {
                bounded_number(value, 120.0, 600.0).map(|value| json!(value))
            }
        }
        UiPreferenceKey::PanelPlacement => member(value, &["docked", "floating"]),
        UiPreferenceKey::ConfirmedPastDays => confirmations(value),
        UiPreferenceKey::PosterFailures => poster_failures(value, now),
    }
}

pub(super) fn legacy_value(key: UiPreferenceKey, raw: Option<&str>, now: u64) -> Value {
    let Some(raw) = raw.filter(|raw| raw.len() <= MAX_VALUE_BYTES) else {
        return default_value(key);
    };
    let parsed = match key {
        UiPreferenceKey::SceneEnabled => Some(json!(raw != "off")),
        UiPreferenceKey::SceneMotion
        | UiPreferenceKey::SceneTime
        | UiPreferenceKey::PanelPlacement => Some(json!(raw)),
        UiPreferenceKey::SceneHour => raw
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())
            .map(|value| json!((value * 2.0).round().clamp(0.0, 47.0) / 2.0)),
        UiPreferenceKey::KeyboardHeight => raw
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())
            .map(|value| json!(value)),
        _ => serde_json::from_str(raw).ok(),
    };
    parsed
        .as_ref()
        .and_then(|value| normalize(key, value, now))
        .unwrap_or_else(|| default_value(key))
}

pub(super) fn canonical_preferences(
    values: Map<String, Value>,
) -> Result<crate::structs::ui_preferences::UiPreferences, String> {
    serde_json::from_value(Value::Object(values))
        .map_err(|_| "Failed to construct app preferences".to_string())
}
