pub mod capture_date;
pub mod color;
pub mod derived;
pub mod display;
pub mod audio_strip;
pub mod document_text;
pub mod document_tokens;
pub mod embeddings;
pub(crate) mod ephemeral;
#[cfg(feature = "captions")]
pub mod lfm2_vl;
pub mod location;
pub mod mime;
#[cfg(test)]
mod measurement;
pub mod ocr;
pub mod ort_runtime;
pub mod tags;
pub mod types;
pub mod vlm_tagging;

#[cfg(feature = "captions")]
pub use types::CaptionData;
pub use types::{
    ColorInfo, ColorPaletteData, EmbeddingData, OCRData, OCRRegion, Signal, SignalProducer,
    SignalType, VlmTag, VlmTagData,
};

use crate::structs::JobType;
pub use document_text::document_text;

pub fn is_embeddable_image(mime: &str) -> bool {
    mime.starts_with("image/") && !mime.contains("svg")
}

/// Maps a MIME type to the enrichment job types that apply to it.
pub fn mime_to_job_types(mime: &str) -> Vec<JobType> {
    if is_embeddable_image(mime) {
        let mut jobs = vec![JobType::Color, JobType::Embedding, JobType::Ocr];
        if cfg!(feature = "captions") {
            jobs.push(JobType::Vlm);
        }
        return jobs;
    }
    vec![]
}
