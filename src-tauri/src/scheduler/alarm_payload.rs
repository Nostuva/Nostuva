use super::os_alarms::OsAlarm;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct AlarmJson {
    pub(super) id: i32,
    pub(super) fire_at: i64,
    #[serde(default)]
    pub(super) memory_id: Option<String>,
    pub(super) title: String,
    pub(super) body: String,
    pub(super) channel: String,
    pub(super) thumbnail: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ShownJson<'a> {
    pub(super) memory_id: &'a Option<String>,
    pub(super) title: &'a str,
    pub(super) body: &'a str,
    pub(super) channel: &'a str,
    pub(super) thumbnail: Option<String>,
}

impl From<&OsAlarm> for AlarmJson {
    fn from(alarm: &OsAlarm) -> Self {
        Self {
            id: alarm.id,
            fire_at: alarm.fire_at,
            memory_id: alarm.memory_id.clone(),
            title: alarm.title.clone(),
            body: alarm.body.clone(),
            channel: alarm.channel.clone(),
            thumbnail: alarm.thumbnail.clone(),
        }
    }
}

impl From<AlarmJson> for OsAlarm {
    fn from(alarm: AlarmJson) -> Self {
        Self {
            id: alarm.id,
            fire_at: alarm.fire_at,
            memory_id: alarm.memory_id.clone(),
            title: alarm.title,
            body: alarm.body,
            channel: alarm.channel,
            thumbnail: alarm.thumbnail,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn both_notification_paths_encode_the_kotlin_destination_key() {
        let id = Some("memory-42".to_string());
        let shown = serde_json::to_value(ShownJson {
            memory_id: &id,
            title: "t",
            body: "b",
            channel: "reminders",
            thumbnail: None,
        })
        .unwrap();
        let alarm = serde_json::to_value(AlarmJson {
            id: 1,
            fire_at: 2,
            memory_id: id,
            title: "t".into(),
            body: "b".into(),
            channel: "reminders".into(),
            thumbnail: None,
        })
        .unwrap();
        for payload in [shown, alarm] {
            assert_eq!(payload["memoryId"], "memory-42");
            assert!(payload.get("memory_id").is_none());
        }
    }
}
