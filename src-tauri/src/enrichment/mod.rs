pub mod background;
pub mod cloud;
pub mod cloud_pause;
mod links;
pub mod persist;
pub mod queue;
pub mod worker;

pub use queue::{cancel_jobs_for_memory, create_jobs, get_jobs_by_ids, get_stats, load_settings};
pub use worker::EnrichmentWorker;

use std::sync::Arc;

use tauri::{AppHandle, Manager};

use crate::network::policy::NetworkPolicy;
use crate::structs::{EnrichmentSettings, JobType};

pub const ANALYSIS_OFF_MESSAGE: &str =
    "Analysis is off in dev builds. Launch with NOSTUVA_DEV_ANALYSIS=1 to turn it on.";

pub fn analysis_enabled() -> bool {
    analysis_allowed(
        cfg!(debug_assertions),
        std::env::var("NOSTUVA_DEV_ANALYSIS").ok().as_deref(),
    )
}

fn analysis_allowed(debug_build: bool, requested: Option<&str>) -> bool {
    !debug_build || requested == Some("1")
}

pub fn defers_for_network(policy: &NetworkPolicy, job_type: JobType) -> bool {
    job_type == JobType::VlmTagging && !policy.allowed_now()
}

/// A job that must not start yet: a cloud job on mobile data or while cloud AI is paused.
pub fn job_waits(app: &AppHandle, job_type: JobType) -> bool {
    (job_type == JobType::VlmTagging && cloud_pause::current().is_some())
        || app
            .try_state::<Arc<NetworkPolicy>>()
            .is_some_and(|policy| defers_for_network(&policy, job_type))
}

pub fn producer_enabled(settings: &EnrichmentSettings, job_type: JobType) -> bool {
    settings.enabled_producers.is_empty()
        || settings
            .enabled_producers
            .iter()
            .any(|producer| producer == &job_type.to_string())
}

/// Jobs for a new memory. `has_cloud_key` is asked only when a cloud job would be added.
pub fn job_types_for_import(
    settings: &EnrichmentSettings,
    mime_type: &str,
    has_cloud_key: impl FnOnce() -> bool,
) -> Vec<JobType> {
    let mut job_types = crate::media::mime_to_job_types(mime_type);
    job_types.retain(|job| producer_enabled(settings, *job));
    if crate::media::is_embeddable_image(mime_type)
        && settings.cloud_ai.model_for(crate::structs::settings::CloudKind::Photos).is_some()
        && has_cloud_key()
    {
        job_types.push(JobType::VlmTagging);
    }
    job_types
}

#[cfg(test)]
mod analysis_gate_tests {
    use super::*;

    #[test]
    fn debug_builds_stay_off_without_the_variable() {
        assert!(!analysis_allowed(true, None));
        assert!(!analysis_allowed(true, Some("")));
        assert!(!analysis_allowed(true, Some("0")));
        assert!(!analysis_allowed(true, Some("true")));
    }

    #[test]
    fn debug_builds_turn_on_with_the_variable_set_to_one() {
        assert!(analysis_allowed(true, Some("1")));
    }

    #[test]
    fn release_builds_ignore_the_variable() {
        assert!(analysis_allowed(false, None));
        assert!(analysis_allowed(false, Some("0")));
        assert!(analysis_allowed(false, Some("1")));
    }
}

#[cfg(test)]
mod network_tests {
    use super::*;
    use crate::network::kind::NetworkKind;

    #[test]
    fn tag_uploads_wait_on_mobile_data_and_local_jobs_do_not() {
        let policy = NetworkPolicy::new(true, true);
        policy.set_network(NetworkKind::Cellular);
        assert!(defers_for_network(&policy, JobType::VlmTagging));
        for local in [
            JobType::Color,
            JobType::Embedding,
            JobType::Ocr,
            JobType::Vlm,
            JobType::Transcription,
        ] {
            assert!(!defers_for_network(&policy, local));
        }
        policy.set_network(NetworkKind::Wifi);
        assert!(!defers_for_network(&policy, JobType::VlmTagging));
    }

    #[test]
    fn tag_uploads_go_ahead_with_the_setting_off() {
        let policy = NetworkPolicy::new(false, true);
        policy.set_network(NetworkKind::Cellular);
        assert!(!defers_for_network(&policy, JobType::VlmTagging));
    }
}

#[cfg(test)]
mod import_job_tests {
    use super::*;
    use crate::structs::settings::{CloudKindSetting, CloudModel};

    fn with_photos(enabled: bool, inputs: &[&str]) -> EnrichmentSettings {
        let mut settings = EnrichmentSettings::default();
        settings.cloud_ai.main_model = Some(CloudModel {
            id: "openai/gpt-5-mini".into(),
            inputs: inputs.iter().map(|input| input.to_string()).collect(),
            json_schema: true,
        });
        settings.cloud_ai.photos = CloudKindSetting {
            enabled,
            ..Default::default()
        };
        settings
    }

    fn cloud_job(settings: &EnrichmentSettings, mime_type: &str, has_key: bool) -> bool {
        job_types_for_import(settings, mime_type, || has_key).contains(&JobType::VlmTagging)
    }

    #[test]
    fn a_pdf_import_gets_no_cloud_job() {
        let settings = with_photos(true, &["text", "image", "file"]);
        assert!(!cloud_job(&settings, "application/pdf", true));
    }

    #[test]
    fn only_photos_get_cloud_jobs_from_the_photos_row() {
        let settings = with_photos(true, &["text", "image", "file", "audio", "video"]);
        assert!(cloud_job(&settings, "image/jpeg", true));
        for other in ["video/mp4", "audio/mpeg", "text/plain", "image/svg+xml"] {
            assert!(!cloud_job(&settings, other, true), "{other}");
        }
    }

    #[test]
    fn photos_need_the_switch_a_model_that_reads_images_and_a_key() {
        assert!(!cloud_job(&with_photos(false, &["image"]), "image/jpeg", true));
        assert!(!cloud_job(&with_photos(true, &["text"]), "image/jpeg", true));
        assert!(!cloud_job(&with_photos(true, &["image"]), "image/jpeg", false));
        assert!(!cloud_job(&EnrichmentSettings::default(), "image/jpeg", true));
    }

    #[test]
    fn the_key_is_not_read_while_photos_are_off() {
        job_types_for_import(&with_photos(false, &["image"]), "image/jpeg", || {
            panic!("the keychain was read")
        });
    }
}
