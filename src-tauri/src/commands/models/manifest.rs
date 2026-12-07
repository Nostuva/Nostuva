use super::download::Integrity;

pub struct ModelFile {
    pub url: &'static str,
    pub local: &'static str,
    pub integrity: Option<Integrity>,
}

pub struct ModelGroup {
    pub name: &'static str,
    pub directory: &'static str,
    pub files: &'static [ModelFile],
}

pub const EMBEDDING_GROUP: ModelGroup = ModelGroup {
    name: "EmbeddingGemma 2",
    directory: "models/embeddinggemma2",
    files: &[
        ModelFile {
            url: "https://huggingface.co/onnx-community/embeddinggemma-2-ONNX/resolve/daa72c51243991dfcaf9f9137d2c573d8f7790c0/tokenizer.json",
            local: "tokenizer.json",
            integrity: Some(Integrity {
                bytes: 32_170_510,
                sha256: "4d777ef5bdc1aa36227abdfb77c3e49e7b9c892d16e1b6bda41c393504828be4",
            }),
        },
        ModelFile {
            url: "https://huggingface.co/onnx-community/embeddinggemma-2-ONNX/resolve/daa72c51243991dfcaf9f9137d2c573d8f7790c0/onnx/model_q4.onnx",
            local: "model_q4.onnx",
            integrity: Some(Integrity {
                bytes: 490_742,
                sha256: "f9eeba97acddf139b8ee2ddf04bc30dceafa88de93fadf74d7644e0d61a477a9",
            }),
        },
        ModelFile {
            url: "https://huggingface.co/onnx-community/embeddinggemma-2-ONNX/resolve/daa72c51243991dfcaf9f9137d2c573d8f7790c0/onnx/vision_encoder_q4.onnx",
            local: "vision_encoder_q4.onnx",
            integrity: Some(Integrity {
                bytes: 159_400,
                sha256: "7ea284226d4938f0ad921ab091f1d80a9ca699aa802984ef5cd5eec4f4761d96",
            }),
        },
        ModelFile {
            url: "https://huggingface.co/onnx-community/embeddinggemma-2-ONNX/resolve/daa72c51243991dfcaf9f9137d2c573d8f7790c0/onnx/vision_encoder_q4.onnx_data",
            local: "vision_encoder_q4.onnx_data",
            integrity: Some(Integrity {
                bytes: 108_957_696,
                sha256: "0a9d6c927334f152a33dd90874f65d6ea5228999abe6a450d3f7813677fa704c",
            }),
        },
        ModelFile {
            url: "https://huggingface.co/onnx-community/embeddinggemma-2-ONNX/resolve/daa72c51243991dfcaf9f9137d2c573d8f7790c0/onnx/model_q4.onnx_data",
            local: "model_q4.onnx_data",
            integrity: Some(Integrity {
                bytes: 174_028_800,
                sha256: "c3975f2d1ab7a1878ae31a7d7a9b7804a827aff3800b60dfceafce21cac3df49",
            }),
        },
    ],
};

pub const OCR_GROUP: ModelGroup = ModelGroup {
    name: "PP-OCRv6 small",
    directory: "models/ppocrv6-small",
    files: &[
        ModelFile {
            url: "https://huggingface.co/PaddlePaddle/PP-OCRv6_small_det_onnx/resolve/28fe5895c24fd108c19eb3e8479f4ab385fbfc62/inference.onnx",
            local: "detector.onnx",
            integrity: Some(Integrity {
                bytes: 9_880_512,
                sha256: "d73e0058b7a8086bbd57f3d10b8bcd4ff95363f67e06e2762b5e814fe9c9410e",
            }),
        },
        ModelFile {
            url: "https://huggingface.co/PaddlePaddle/PP-OCRv6_small_rec_onnx/resolve/b8f84f0b80c529de40b4fbb3544b84fa7233a513/inference.onnx",
            local: "recognizer.onnx",
            integrity: Some(Integrity {
                bytes: 21_159_378,
                sha256: "5435fd747c9e0efe15a96d0b378d5bd157e9492ed8fd80edf08f30d02fa24634",
            }),
        },
    ],
};

#[cfg(feature = "captions")]
pub const CAPTION_GROUP: ModelGroup = ModelGroup {
    name: "LFM2.5-VL",
    directory: "models/lfm2p5-vl/onnx",
    files: &[
        ModelFile {
            url: "https://huggingface.co/LiquidAI/LFM2.5-VL-1.6B-ONNX/resolve/main/onnx/decoder_q4.onnx",
            local: "decoder_q4.onnx",
            integrity: None,
        },
        ModelFile {
            url: "https://huggingface.co/LiquidAI/LFM2.5-VL-1.6B-ONNX/resolve/main/onnx/decoder_q4.onnx_data",
            local: "decoder_q4.onnx_data",
            integrity: None,
        },
        ModelFile {
            url: "https://huggingface.co/LiquidAI/LFM2.5-VL-1.6B-ONNX/resolve/main/onnx/embed_images_fp16.onnx",
            local: "embed_images_fp16.onnx",
            integrity: None,
        },
        ModelFile {
            url: "https://huggingface.co/LiquidAI/LFM2.5-VL-1.6B-ONNX/resolve/main/onnx/embed_images_fp16.onnx_data",
            local: "embed_images_fp16.onnx_data",
            integrity: None,
        },
        ModelFile {
            url: "https://huggingface.co/LiquidAI/LFM2.5-VL-1.6B-ONNX/resolve/main/onnx/embed_tokens_fp16.onnx",
            local: "embed_tokens_fp16.onnx",
            integrity: None,
        },
        ModelFile {
            url: "https://huggingface.co/LiquidAI/LFM2.5-VL-1.6B-ONNX/resolve/main/onnx/embed_tokens_fp16.onnx_data",
            local: "embed_tokens_fp16.onnx_data",
            integrity: None,
        },
    ],
};

#[cfg(all(
    not(feature = "captions"),
    not(any(target_os = "macos", target_os = "ios"))
))]
pub const GROUPS: &[&ModelGroup] = &[&EMBEDDING_GROUP, &OCR_GROUP];
#[cfg(all(feature = "captions", not(any(target_os = "macos", target_os = "ios"))))]
pub const GROUPS: &[&ModelGroup] = &[&EMBEDDING_GROUP, &OCR_GROUP, &CAPTION_GROUP];
#[cfg(all(not(feature = "captions"), any(target_os = "macos", target_os = "ios")))]
pub const GROUPS: &[&ModelGroup] = &[&EMBEDDING_GROUP];
#[cfg(all(feature = "captions", any(target_os = "macos", target_os = "ios")))]
pub const GROUPS: &[&ModelGroup] = &[&EMBEDDING_GROUP, &CAPTION_GROUP];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn pinned_files() -> impl Iterator<Item = &'static ModelFile> {
        [&EMBEDDING_GROUP, &OCR_GROUP]
            .into_iter()
            .flat_map(|group| group.files.iter())
    }

    #[test]
    fn every_launch_model_file_is_pinned_to_a_revision_and_a_checksum() {
        for file in pinned_files() {
            let revision = file
                .url
                .split("/resolve/")
                .nth(1)
                .and_then(|rest| rest.split('/').next())
                .unwrap();
            assert_eq!(revision.len(), 40, "{}", file.url);
            assert!(
                revision.chars().all(|c| c.is_ascii_hexdigit()),
                "{}",
                file.url
            );
            let integrity = file.integrity.expect(file.url);
            assert_eq!(integrity.sha256.len(), 64, "{}", file.url);
            assert!(integrity.bytes > 0);
        }
    }

    #[test]
    fn local_names_are_unique_within_a_group_and_match_what_the_encoders_open() {
        for group in GROUPS {
            let names: HashSet<_> = group.files.iter().map(|file| file.local).collect();
            assert_eq!(names.len(), group.files.len(), "{}", group.name);
        }
        let embedding: Vec<_> = EMBEDDING_GROUP
            .files
            .iter()
            .map(|file| file.local)
            .collect();
        for needed in [
            crate::media::embeddings::TEXT_MODEL_FILE,
            crate::media::embeddings::TEXT_MODEL_DATA_FILE,
            crate::media::embeddings::VISION_MODEL_FILE,
            crate::media::embeddings::VISION_MODEL_DATA_FILE,
            crate::media::embeddings::TOKENIZER_FILE,
        ] {
            assert!(embedding.contains(&needed), "{needed}");
        }
        let ocr: Vec<_> = OCR_GROUP.files.iter().map(|file| file.local).collect();
        assert_eq!(
            ocr,
            [
                crate::media::ocr::DETECTOR_FILE,
                crate::media::ocr::RECOGNIZER_FILE
            ]
        );
    }

    #[test]
    fn apple_platforms_read_text_with_vision_and_download_no_reading_models() {
        let lists_reading_models = GROUPS
            .iter()
            .any(|group| group.directory == OCR_GROUP.directory);
        assert_eq!(
            lists_reading_models,
            !cfg!(any(target_os = "macos", target_os = "ios"))
        );
    }

    #[test]
    fn the_text_model_data_arrives_last_so_search_wakes_only_when_it_can_load() {
        assert_eq!(
            EMBEDDING_GROUP.files.last().unwrap().local,
            crate::media::embeddings::TEXT_MODEL_DATA_FILE
        );
    }
}
