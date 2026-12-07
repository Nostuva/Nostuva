use crate::media::embeddings::{
    cosine, EmbeddingGemmaEncoder, TextRole, EMBEDDING_DIM, EMBEDDING_MODEL_KEY, MODEL_VERSION,
};
use crate::media::{Signal, SignalType};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tokio::sync::OnceCell;

pub const TAG_SOURCE: &str = "embedding_vocabulary";
const VOCABULARY: &str = include_str!("../../models/EmbeddingGemma2/tag-vocabulary.txt");
const TAGS_PER_IMAGE: usize = 5;
const TAG_FLOOR: f32 = 0.62;

static VOCABULARY_VECTORS: OnceCell<Vec<Vec<f32>>> = OnceCell::const_new();

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScoredTag {
    pub name: String,
    pub confidence: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VocabularyTagData {
    pub tags: Vec<ScoredTag>,
    pub model: String,
}

fn vocabulary() -> Vec<&'static str> {
    VOCABULARY
        .lines()
        .map(str::trim)
        .filter(|term| !term.is_empty())
        .collect()
}

pub async fn vocabulary_vectors(
    encoder: &EmbeddingGemmaEncoder,
) -> Result<&'static [Vec<f32>], String> {
    VOCABULARY_VECTORS
        .get_or_try_init(|| load_or_embed_vocabulary(encoder))
        .await
        .map(Vec::as_slice)
}

async fn load_or_embed_vocabulary(
    encoder: &EmbeddingGemmaEncoder,
) -> Result<Vec<Vec<f32>>, String> {
    let terms = vocabulary();
    let cache = cache_path(encoder);
    if let Some(vectors) = read_cache(&cache, terms.len()) {
        return Ok(vectors);
    }
    let mut vectors = Vec::with_capacity(terms.len());
    for term in &terms {
        vectors.push(encoder.encode_text(term, TextRole::Query).await?);
    }
    if let Err(error) = write_cache(&cache, &vectors) {
        log::warn!("Tag vocabulary vectors were not cached: {}", error);
    }
    Ok(vectors)
}

fn cache_path(encoder: &EmbeddingGemmaEncoder) -> PathBuf {
    encoder
        .directory()
        .join(format!("tag-vectors-{}.f32", MODEL_VERSION))
}

fn read_cache(path: &std::path::Path, terms: usize) -> Option<Vec<Vec<f32>>> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() != terms * EMBEDDING_DIM * 4 {
        return None;
    }
    let values: Vec<f32> = bytes
        .chunks_exact(4)
        .map(|chunk| f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
        .collect();
    Some(values.chunks(EMBEDDING_DIM).map(<[f32]>::to_vec).collect())
}

fn write_cache(path: &std::path::Path, vectors: &[Vec<f32>]) -> std::io::Result<()> {
    let bytes: Vec<u8> = vectors
        .iter()
        .flatten()
        .flat_map(|value| value.to_le_bytes())
        .collect();
    let partial = path.with_extension("part");
    std::fs::write(&partial, bytes)?;
    std::fs::rename(partial, path)
}

pub fn top_tags(image_embedding: &[f32], vocabulary_vectors: &[Vec<f32>]) -> Vec<ScoredTag> {
    let mut scored: Vec<ScoredTag> = vocabulary()
        .into_iter()
        .zip(vocabulary_vectors)
        .map(|(name, vector)| ScoredTag {
            name: name.to_string(),
            confidence: cosine(image_embedding, vector),
        })
        .collect();
    scored.sort_by(|a, b| b.confidence.total_cmp(&a.confidence));
    scored.truncate(TAGS_PER_IMAGE);
    scored.retain(|tag| tag.confidence >= TAG_FLOOR);
    scored
}

pub fn tag_signal(memory_id: &str, tags: Vec<ScoredTag>) -> Result<Signal, String> {
    let data = VocabularyTagData {
        tags,
        model: EMBEDDING_MODEL_KEY.to_string(),
    };
    let data_json =
        serde_json::to_value(&data).map_err(|e| format!("Failed to serialize tags: {}", e))?;
    Ok(Signal::new(
        memory_id.to_string(),
        SignalType::TagSynthesis,
        EMBEDDING_MODEL_KEY.to_string(),
        data_json,
    )
    .with_version(MODEL_VERSION.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn axis(position: usize) -> Vec<f32> {
        let mut vector = vec![0.0; EMBEDDING_DIM];
        vector[position] = 1.0;
        vector
    }

    fn vectors_where_term_zero_matches(strength: f32) -> Vec<Vec<f32>> {
        let mut vectors: Vec<Vec<f32>> = (1..=vocabulary().len()).map(axis).collect();
        let mut first = vec![0.0; EMBEDDING_DIM];
        first[0] = strength;
        vectors[0] = first;
        vectors
    }

    #[test]
    fn the_vocabulary_has_no_blank_or_repeated_terms() {
        let terms = vocabulary();
        let unique: std::collections::HashSet<_> = terms.iter().collect();

        assert_eq!(unique.len(), terms.len());
        assert_eq!(terms.len(), 305);
    }

    #[test]
    fn at_most_five_tags_above_the_floor_come_back_best_first() {
        let mut vectors = vec![vec![0.0; EMBEDDING_DIM]; vocabulary().len()];
        for (rank, vector) in vectors.iter_mut().take(7).enumerate() {
            vector[0] = 0.9 - rank as f32 * 0.02;
        }

        let tags = top_tags(&axis(0), &vectors);

        assert_eq!(tags.len(), TAGS_PER_IMAGE);
        assert_eq!(tags[0].name, vocabulary()[0]);
        assert!(tags
            .windows(2)
            .all(|pair| pair[0].confidence >= pair[1].confidence));
    }

    #[test]
    fn weak_matches_produce_no_tag() {
        let vectors = vectors_where_term_zero_matches(0.3);

        assert!(top_tags(&axis(0), &vectors).is_empty());
    }

    #[test]
    fn the_vector_cache_round_trips_and_rejects_a_wrong_size() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tags.f32");
        let vectors = vec![axis(3), axis(9)];

        write_cache(&path, &vectors).unwrap();

        assert_eq!(read_cache(&path, 2), Some(vectors));
        assert_eq!(read_cache(&path, 3), None);
        assert_eq!(read_cache(&dir.path().join("missing.f32"), 2), None);
    }

    #[test]
    fn the_tag_signal_is_a_synthesis_signal_of_the_embedding_model() {
        let signal = tag_signal(
            "m",
            vec![ScoredTag {
                name: "photo".into(),
                confidence: 0.7,
            }],
        )
        .unwrap();

        assert_eq!(signal.signal_type, SignalType::TagSynthesis);
        assert_eq!(signal.producer, EMBEDDING_MODEL_KEY);
        assert_eq!(signal.data["tags"][0]["name"], "photo");
    }
}
