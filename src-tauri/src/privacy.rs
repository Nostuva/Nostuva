use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

use crate::app_meta::{read_meta, write_meta};
use crate::media::location::{self, Treatment};

const PHOTO_LOCATION_KEY: &str = "privacy_photo_location";
const STRIP_ALL_KEY: &str = "privacy_strip_all_metadata";

pub const DECISION_REQUIRED: &str = "location_decision_required";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhotoLocationPolicy {
    #[default]
    Ask,
    Keep,
    Remove,
}

impl PhotoLocationPolicy {
    fn as_stored(self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::Keep => "keep",
            Self::Remove => "remove",
        }
    }

    fn from_stored(value: &str) -> Self {
        match value {
            "keep" => Self::Keep,
            "remove" => Self::Remove,
            _ => Self::Ask,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LocationChoice {
    Keep,
    Remove,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivacySettings {
    pub photo_location: PhotoLocationPolicy,
    pub strip_all_metadata: bool,
}

pub async fn load(pool: &SqlitePool) -> Result<PrivacySettings, String> {
    let photo_location = read_meta(pool, PHOTO_LOCATION_KEY)
        .await?
        .map(|stored| PhotoLocationPolicy::from_stored(&stored))
        .unwrap_or_default();
    let strip_all_metadata = read_meta(pool, STRIP_ALL_KEY).await?.as_deref() == Some("1");
    Ok(PrivacySettings {
        photo_location,
        strip_all_metadata,
    })
}

pub async fn save(pool: &SqlitePool, settings: PrivacySettings) -> Result<(), String> {
    write_meta(pool, PHOTO_LOCATION_KEY, settings.photo_location.as_stored()).await?;
    write_meta(
        pool,
        STRIP_ALL_KEY,
        if settings.strip_all_metadata { "1" } else { "0" },
    )
    .await
}

pub fn treatment_for(
    settings: PrivacySettings,
    carries_location: bool,
    choice: Option<LocationChoice>,
) -> Result<Option<Treatment>, String> {
    if settings.strip_all_metadata {
        return Ok(Some(Treatment::RemoveAllMetadata));
    }
    if !carries_location {
        return Ok(None);
    }
    let decided = match settings.photo_location {
        PhotoLocationPolicy::Keep => LocationChoice::Keep,
        PhotoLocationPolicy::Remove => LocationChoice::Remove,
        PhotoLocationPolicy::Ask => choice.ok_or_else(|| DECISION_REQUIRED.to_string())?,
    };
    Ok(match decided {
        LocationChoice::Keep => None,
        LocationChoice::Remove => Some(Treatment::RemoveLocation),
    })
}

fn apply(
    settings: PrivacySettings,
    bytes: Vec<u8>,
    mime_type: &str,
    choice: Option<LocationChoice>,
) -> Result<Vec<u8>, String> {
    let carries_location = !settings.strip_all_metadata && location::carries_location(&bytes);
    match treatment_for(settings, carries_location, choice)? {
        Some(treatment) => location::treat(bytes, mime_type, treatment),
        None => Ok(bytes),
    }
}

pub async fn prepare_for_storage(
    pool: &SqlitePool,
    bytes: Vec<u8>,
    mime_type: &str,
    choice: Option<LocationChoice>,
) -> Result<Vec<u8>, String> {
    let settings = load(pool).await?;
    let mime_type = mime_type.to_string();
    tokio::task::spawn_blocking(move || apply(settings, bytes, &mime_type, choice))
        .await
        .map_err(|e| format!("Photo privacy task failed: {e}"))?
}

pub async fn carries_location(bytes: Vec<u8>) -> Result<bool, String> {
    tokio::task::spawn_blocking(move || location::carries_location(&bytes))
        .await
        .map_err(|e| format!("Photo privacy task failed: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::migrated_pool;

    const GEOTAGGED_JPEG: &[u8] = include_bytes!("../fixtures/location/geotagged.jpg");
    const GEOTAGGED_HEIC: &[u8] = include_bytes!("../fixtures/location/geotagged.heic");
    const PLAIN_JPEG: &[u8] = include_bytes!("../fixtures/location/plain.jpg");
    const ANDROID_REDACTED_JPEG: &[u8] = include_bytes!("../fixtures/location/android-redacted.jpg");

    fn ask() -> PrivacySettings {
        PrivacySettings::default()
    }

    #[test]
    fn asking_refuses_a_geotagged_photo_until_the_user_has_answered() {
        assert_eq!(
            treatment_for(ask(), true, None),
            Err(DECISION_REQUIRED.to_string())
        );
        assert_eq!(treatment_for(ask(), false, None), Ok(None));
    }

    #[test]
    fn the_answer_decides_when_the_default_is_to_ask() {
        assert_eq!(
            treatment_for(ask(), true, Some(LocationChoice::Keep)),
            Ok(None)
        );
        assert_eq!(
            treatment_for(ask(), true, Some(LocationChoice::Remove)),
            Ok(Some(Treatment::RemoveLocation))
        );
    }

    #[test]
    fn a_stored_default_decides_without_an_answer() {
        let keep = PrivacySettings {
            photo_location: PhotoLocationPolicy::Keep,
            ..ask()
        };
        let remove = PrivacySettings {
            photo_location: PhotoLocationPolicy::Remove,
            ..ask()
        };
        assert_eq!(treatment_for(keep, true, None), Ok(None));
        assert_eq!(
            treatment_for(remove, true, None),
            Ok(Some(Treatment::RemoveLocation))
        );
    }

    #[test]
    fn stripping_all_metadata_never_asks_and_wins_over_the_location_default() {
        let strip = PrivacySettings {
            photo_location: PhotoLocationPolicy::Keep,
            strip_all_metadata: true,
        };
        assert_eq!(
            treatment_for(strip, true, None),
            Ok(Some(Treatment::RemoveAllMetadata))
        );
        assert_eq!(
            treatment_for(strip, false, None),
            Ok(Some(Treatment::RemoveAllMetadata))
        );
    }

    #[test]
    fn keeping_the_location_stores_the_file_byte_identical() {
        for bytes in [GEOTAGGED_JPEG, GEOTAGGED_HEIC] {
            let stored = apply(ask(), bytes.to_vec(), "image/jpeg", Some(LocationChoice::Keep));
            assert_eq!(stored.unwrap(), bytes);
        }
    }

    #[test]
    fn a_photo_without_a_location_is_stored_byte_identical_whatever_the_default() {
        let remove = PrivacySettings {
            photo_location: PhotoLocationPolicy::Remove,
            ..ask()
        };
        assert_eq!(
            apply(remove, PLAIN_JPEG.to_vec(), "image/jpeg", None).unwrap(),
            PLAIN_JPEG
        );
    }

    #[test]
    fn a_photo_whose_location_android_already_zeroed_is_not_asked_about() {
        assert_eq!(
            apply(ask(), ANDROID_REDACTED_JPEG.to_vec(), "image/jpeg", None).unwrap(),
            ANDROID_REDACTED_JPEG
        );
    }

    #[test]
    fn removing_the_location_stores_a_file_without_gps() {
        let stored = apply(
            ask(),
            GEOTAGGED_JPEG.to_vec(),
            "image/jpeg",
            Some(LocationChoice::Remove),
        )
        .unwrap();
        assert!(!location::carries_location(&stored));
        assert_ne!(stored, GEOTAGGED_JPEG);
    }

    #[tokio::test]
    async fn settings_round_trip_through_app_meta_and_default_to_asking() {
        let dir = tempfile::tempdir().unwrap();
        let pool = migrated_pool(&dir.path().join("test.db")).await;
        assert_eq!(load(&pool).await.unwrap(), ask());

        let chosen = PrivacySettings {
            photo_location: PhotoLocationPolicy::Remove,
            strip_all_metadata: true,
        };
        save(&pool, chosen).await.unwrap();
        assert_eq!(load(&pool).await.unwrap(), chosen);
    }

    #[tokio::test]
    async fn preparing_for_storage_reads_the_stored_default() {
        let dir = tempfile::tempdir().unwrap();
        let pool = migrated_pool(&dir.path().join("test.db")).await;

        let undecided =
            prepare_for_storage(&pool, GEOTAGGED_JPEG.to_vec(), "image/jpeg", None).await;
        assert_eq!(undecided, Err(DECISION_REQUIRED.to_string()));

        save(
            &pool,
            PrivacySettings {
                photo_location: PhotoLocationPolicy::Remove,
                strip_all_metadata: false,
            },
        )
        .await
        .unwrap();
        let stored = prepare_for_storage(&pool, GEOTAGGED_JPEG.to_vec(), "image/jpeg", None)
            .await
            .unwrap();
        assert!(!location::carries_location(&stored));
    }
}
