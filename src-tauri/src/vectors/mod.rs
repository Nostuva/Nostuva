use sqlx::{Row, SqlitePool};
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, RwLock};
use tokio::sync::OnceCell;

use crate::media::embeddings::{
    EMBEDDING_DIM, EMBEDDING_MODEL_KEY, IMAGE_MATCH_FLOOR, MODEL_VERSION, TEXT_MATCH_FLOOR,
};
use crate::media::EmbeddingData;

mod query_reference;

const MIN_QUERY_CONTRAST: f32 = 0.05;

const INDEXABLE_EMBEDDINGS_SQL: &str = r#"SELECT s.memory_id AS memory_id, s.model_id AS model_id, s.dimension AS dimension,
      s.data_json AS data_json
    FROM memory_signals s
    JOIN memories m ON m.id = s.memory_id
    WHERE s.signal_type = 'embedding'
      AND m.deleted_at IS NULL
      AND NOT (s.model_id = ?1 AND COALESCE(s.version, '') != ?2)"#;

pub struct StoredVector {
    pub model_id: String,
    pub modality: Modality,
    pub embedding: Vec<f32>,
}

impl StoredVector {
    pub fn read(model_id: &str, dimension: i64, data_json: &str) -> Result<Self, String> {
        let data: EmbeddingData = serde_json::from_str(data_json)
            .map_err(|e| format!("Unreadable embedding data: {}", e))?;
        let modality = Modality::from_label(&data.modality)
            .ok_or_else(|| format!("Unknown embedding modality: {}", data.modality))?;
        if model_id.trim().is_empty() {
            return Err("Embedding has no model id".to_string());
        }
        if usize::try_from(dimension) != Ok(data.embedding.len()) {
            return Err(format!(
                "Embedding records dimension {} but holds {} values",
                dimension,
                data.embedding.len()
            ));
        }
        if model_id == EMBEDDING_MODEL_KEY && data.embedding.len() != EMBEDDING_DIM {
            return Err(format!(
                "{} embeddings have {} values, not {}",
                EMBEDDING_MODEL_KEY,
                data.embedding.len(),
                EMBEDDING_DIM
            ));
        }
        Ok(Self {
            model_id: model_id.to_string(),
            modality,
            embedding: data.embedding,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Modality {
    Image,
    Text,
}

impl Modality {
    pub fn accepts_semantic_score(self, similarity: f32) -> bool {
        similarity
            >= match self {
                Self::Image => IMAGE_MATCH_FLOOR,
                Self::Text => TEXT_MATCH_FLOOR,
            }
    }

    pub fn label(self) -> &'static str {
        match self {
            Modality::Image => "image",
            Modality::Text => "text",
        }
    }

    fn from_label(label: &str) -> Option<Self> {
        match label {
            "image" => Some(Modality::Image),
            "text" => Some(Modality::Text),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct VectorHit {
    pub memory_id: String,
    pub similarity: f32,
    pub modality: Modality,
}

/// One modality's vectors, stored unit-length in one flat array and scored
/// exhaustively. At library scale (tens of thousands of 512-d vectors) an exact
/// scan costs a few milliseconds, needs no graph build, and frees a replaced or
/// removed vector at once.
struct ModalityIndex {
    dimension: usize,
    vectors: Vec<f32>,
    memory_ids: Vec<String>,
    backgrounds: Vec<f32>,
    slot_by_memory: HashMap<String, usize>,
}

impl ModalityIndex {
    fn empty() -> Self {
        Self {
            dimension: 0,
            vectors: Vec::new(),
            memory_ids: Vec::new(),
            backgrounds: Vec::new(),
            slot_by_memory: HashMap::new(),
        }
    }

    fn upsert(&mut self, memory_id: &str, embedding: &[f32]) -> Result<(), String> {
        if embedding.is_empty() {
            return Err("Empty embedding".to_string());
        }
        if self.memory_ids.is_empty() {
            self.dimension = embedding.len();
        }
        if embedding.len() != self.dimension {
            return Err(format!(
                "Invalid embedding dimension: expected {}, got {}",
                self.dimension,
                embedding.len()
            ));
        }
        let unit = unit_length(embedding);
        let background = query_background(embedding);
        if let Some(&slot) = self.slot_by_memory.get(memory_id) {
            self.row_mut(slot).copy_from_slice(&unit);
            self.backgrounds[slot] = background;
            return Ok(());
        }
        self.slot_by_memory
            .insert(memory_id.to_string(), self.memory_ids.len());
        self.memory_ids.push(memory_id.to_string());
        self.vectors.extend_from_slice(&unit);
        self.backgrounds.push(background);
        Ok(())
    }

    fn row(&self, slot: usize) -> &[f32] {
        &self.vectors[slot * self.dimension..(slot + 1) * self.dimension]
    }

    fn row_mut(&mut self, slot: usize) -> &mut [f32] {
        &mut self.vectors[slot * self.dimension..(slot + 1) * self.dimension]
    }

    fn remove(&mut self, memory_id: &str) {
        let Some(slot) = self.slot_by_memory.remove(memory_id) else {
            return;
        };
        let last = self.memory_ids.len() - 1;
        if slot != last {
            let (head, tail) = self.vectors.split_at_mut(last * self.dimension);
            head[slot * self.dimension..(slot + 1) * self.dimension].copy_from_slice(tail);
            self.memory_ids.swap(slot, last);
            self.backgrounds.swap(slot, last);
            self.slot_by_memory
                .insert(self.memory_ids[slot].clone(), slot);
        }
        self.vectors.truncate(last * self.dimension);
        self.memory_ids.pop();
        self.backgrounds.pop();
        if self.memory_ids.is_empty() {
            self.vectors = Vec::new();
        }
    }

    fn search(&self, query: &[f32], limit: usize) -> Result<Vec<(String, f32)>, String> {
        self.search_with_contrast(query, limit, None, None)
    }

    fn search_with_contrast(
        &self,
        query: &[f32],
        limit: usize,
        minimum_contrast: Option<f32>,
        within: Option<&HashSet<String>>,
    ) -> Result<Vec<(String, f32)>, String> {
        if self.memory_ids.is_empty() || limit == 0 {
            return Ok(Vec::new());
        }
        if query.len() != self.dimension {
            return Err(format!(
                "Invalid query embedding dimension: expected {}, got {}",
                self.dimension,
                query.len()
            ));
        }
        let query = unit_length(query);
        let admitted = |slot: usize, similarity: f32| {
            minimum_contrast.is_none_or(|minimum| similarity - self.backgrounds[slot] >= minimum)
        };
        let mut scored: Vec<(usize, f32)> = match within {
            Some(allowed) if allowed.len() < self.memory_ids.len() => allowed
                .iter()
                .filter_map(|id| self.slot_by_memory.get(id).copied())
                .map(|slot| (slot, dot(&query, self.row(slot))))
                .filter(|(slot, similarity)| admitted(*slot, *similarity))
                .collect(),
            _ => (0..self.memory_ids.len())
                .map(|slot| (slot, dot(&query, self.row(slot))))
                .filter(|(slot, similarity)| {
                    within.is_none_or(|allowed| allowed.contains(&self.memory_ids[*slot]))
                        && admitted(*slot, *similarity)
                })
                .collect(),
        };
        let by_similarity = |a: &(usize, f32), b: &(usize, f32)| {
            b.1.partial_cmp(&a.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.0.cmp(&b.0))
        };
        if scored.len() > limit {
            scored.select_nth_unstable_by(limit - 1, by_similarity);
            scored.truncate(limit);
        }
        scored.sort_unstable_by(by_similarity);
        Ok(scored
            .into_iter()
            .map(|(slot, similarity)| (self.memory_ids[slot].clone(), similarity))
            .collect())
    }

    fn len(&self) -> usize {
        self.memory_ids.len()
    }
}

fn unit_length(values: &[f32]) -> Vec<f32> {
    let norm = dot(values, values).sqrt();
    if norm <= f32::EPSILON || !norm.is_finite() {
        return vec![0.0; values.len()];
    }
    values.iter().map(|value| value / norm).collect()
}

/// Eight independent sums let the compiler vectorize the loop.
fn dot(left: &[f32], right: &[f32]) -> f32 {
    let mut sums = [0.0f32; 8];
    let left_chunks = left.chunks_exact(8);
    let right_chunks = right.chunks_exact(8);
    let tail: f32 = left_chunks
        .remainder()
        .iter()
        .zip(right_chunks.remainder())
        .map(|(a, b)| a * b)
        .sum();
    for (a, b) in left_chunks.zip(right_chunks) {
        for lane in 0..8 {
            sums[lane] += a[lane] * b[lane];
        }
    }
    sums.iter().sum::<f32>() + tail
}

fn query_background(embedding: &[f32]) -> f32 {
    if embedding.len() != EMBEDDING_DIM {
        return 0.0;
    }
    let magnitude = embedding
        .iter()
        .map(|value| value * value)
        .sum::<f32>()
        .sqrt();
    if magnitude <= f32::EPSILON {
        return 0.0;
    }
    embedding
        .iter()
        .zip(query_reference::MEAN)
        .map(|(value, reference)| value * reference)
        .sum::<f32>()
        / magnitude
}

pub(crate) fn relevant_similarity(
    model_key: &str,
    query: &[f32],
    embedding: &[f32],
) -> Option<f32> {
    if query.len() != embedding.len() || query.is_empty() {
        return None;
    }
    let dot: f32 = query.iter().zip(embedding).map(|(a, b)| a * b).sum();
    let magnitude = (query.iter().map(|v| v * v).sum::<f32>()
        * embedding.iter().map(|v| v * v).sum::<f32>())
    .sqrt();
    if magnitude <= f32::EPSILON {
        return None;
    }
    let similarity = dot / magnitude;
    if !similarity.is_finite()
        || (model_key == EMBEDDING_MODEL_KEY
            && similarity - query_background(embedding) < MIN_QUERY_CONTRAST)
    {
        return None;
    }
    Some(similarity)
}

struct ModelIndex {
    image: ModalityIndex,
    text: ModalityIndex,
}

impl ModelIndex {
    fn empty() -> Self {
        Self {
            image: ModalityIndex::empty(),
            text: ModalityIndex::empty(),
        }
    }

    fn modality_mut(&mut self, modality: Modality) -> &mut ModalityIndex {
        match modality {
            Modality::Image => &mut self.image,
            Modality::Text => &mut self.text,
        }
    }
}

fn stored_vector(row: &sqlx::sqlite::SqliteRow) -> Result<StoredVector, String> {
    StoredVector::read(
        &row.get::<String, _>("model_id"),
        row.get("dimension"),
        &row.get::<String, _>("data_json"),
    )
}

pub struct VectorIndex {
    models: RwLock<HashMap<String, Mutex<ModelIndex>>>,
    rebuilt: OnceCell<()>,
    generation: std::sync::atomic::AtomicU64,
}

impl VectorIndex {
    pub fn new() -> Self {
        Self {
            models: RwLock::new(HashMap::new()),
            rebuilt: OnceCell::new(),
            generation: std::sync::atomic::AtomicU64::new(0),
        }
    }

    pub fn generation(&self) -> u64 {
        self.generation.load(std::sync::atomic::Ordering::Acquire)
    }

    pub fn is_rebuilt(&self) -> bool {
        self.rebuilt.initialized()
    }

    pub async fn ensure_rebuilt(&self, pool: &SqlitePool) -> Result<(), String> {
        self.rebuilt
            .get_or_try_init(|| async { self.rebuild(pool).await })
            .await
            .map(|_| ())
    }

    async fn rebuild(&self, pool: &SqlitePool) -> Result<(), String> {
        let rows = sqlx::query(&format!(
            "{INDEXABLE_EMBEDDINGS_SQL} ORDER BY s.created_at ASC"
        ))
        .bind(EMBEDDING_MODEL_KEY)
        .bind(MODEL_VERSION)
        .fetch_all(pool)
        .await
        .map_err(|e| format!("Failed to load embeddings for vector index: {}", e))?;

        let mut fresh: HashMap<String, Mutex<ModelIndex>> = HashMap::new();
        let mut skipped = 0usize;

        for row in &rows {
            let memory_id: String = row.get("memory_id");
            let vector = match stored_vector(row) {
                Ok(vector) => vector,
                Err(error) => {
                    log::warn!("Skipping embedding of memory {}: {}", memory_id, error);
                    skipped += 1;
                    continue;
                }
            };

            let model = fresh
                .entry(vector.model_id)
                .or_insert_with(|| Mutex::new(ModelIndex::empty()));
            let mut model = model.lock().map_err(|e| format!("Lock error: {}", e))?;
            if let Err(error) = model
                .modality_mut(vector.modality)
                .upsert(&memory_id, &vector.embedding)
            {
                log::warn!("Skipping embedding of memory {}: {}", memory_id, error);
                skipped += 1;
            }
        }

        *self
            .models
            .write()
            .map_err(|e| format!("Lock error: {}", e))? = fresh;

        self.generation
            .fetch_add(1, std::sync::atomic::Ordering::Release);
        log::info!(
            "Vector index rebuilt: {} embedding(s) loaded, {} skipped",
            rows.len() - skipped,
            skipped
        );
        Ok(())
    }

    pub async fn reindex_memories(
        &self,
        pool: &SqlitePool,
        memory_ids: &[String],
    ) -> Result<(), String> {
        if memory_ids.is_empty() {
            return Ok(());
        }
        let placeholders = (0..memory_ids.len())
            .map(|index| format!("?{}", index + 3))
            .collect::<Vec<_>>()
            .join(",");
        let sql = format!(
            "{INDEXABLE_EMBEDDINGS_SQL} AND s.memory_id IN ({placeholders}) ORDER BY s.created_at ASC"
        );
        let mut query = sqlx::query(&sql)
            .bind(EMBEDDING_MODEL_KEY)
            .bind(MODEL_VERSION);
        for id in memory_ids {
            query = query.bind(id);
        }
        let rows = query
            .fetch_all(pool)
            .await
            .map_err(|e| format!("Failed to load embeddings for reindex: {}", e))?;

        for row in &rows {
            let memory_id: String = row.get("memory_id");
            let result = stored_vector(row).and_then(|vector| {
                self.upsert(
                    &vector.model_id,
                    vector.modality,
                    &memory_id,
                    &vector.embedding,
                )
            });
            if let Err(error) = result {
                log::warn!("Skipping embedding of memory {}: {}", memory_id, error);
            }
        }
        Ok(())
    }

    pub fn upsert(
        &self,
        model_key: &str,
        modality: Modality,
        memory_id: &str,
        embedding: &[f32],
    ) -> Result<(), String> {
        {
            let models = self
                .models
                .read()
                .map_err(|e| format!("Lock error: {}", e))?;
            if let Some(model) = models.get(model_key) {
                let mut model = model.lock().map_err(|e| format!("Lock error: {}", e))?;
                return model.modality_mut(modality).upsert(memory_id, embedding);
            }
        }

        let mut models = self
            .models
            .write()
            .map_err(|e| format!("Lock error: {}", e))?;
        let model = models
            .entry(model_key.to_string())
            .or_insert_with(|| Mutex::new(ModelIndex::empty()));
        let mut model = model.lock().map_err(|e| format!("Lock error: {}", e))?;
        model.modality_mut(modality).upsert(memory_id, embedding)
    }

    pub fn remove_memory(&self, memory_id: &str) -> Result<(), String> {
        let models = self
            .models
            .read()
            .map_err(|e| format!("Lock error: {}", e))?;
        for model in models.values() {
            let mut model = model.lock().map_err(|e| format!("Lock error: {}", e))?;
            model.image.remove(memory_id);
            model.text.remove(memory_id);
        }
        Ok(())
    }

    pub fn search(
        &self,
        model_key: &str,
        query: &[f32],
        limit: usize,
    ) -> Result<Vec<VectorHit>, String> {
        self.search_with_admission(model_key, query, limit, false, None)
    }

    pub fn search_relevant(
        &self,
        model_key: &str,
        query: &[f32],
        limit: usize,
    ) -> Result<Vec<VectorHit>, String> {
        self.search_with_admission(model_key, query, limit, true, None)
    }

    /// `search_relevant` over the given memories only (a space's members).
    pub fn search_relevant_within(
        &self,
        model_key: &str,
        query: &[f32],
        limit: usize,
        memory_ids: &HashSet<String>,
    ) -> Result<Vec<VectorHit>, String> {
        self.search_with_admission(model_key, query, limit, true, Some(memory_ids))
    }

    fn search_with_admission(
        &self,
        model_key: &str,
        query: &[f32],
        limit: usize,
        require_query_contrast: bool,
        within: Option<&HashSet<String>>,
    ) -> Result<Vec<VectorHit>, String> {
        let models = self
            .models
            .read()
            .map_err(|e| format!("Lock error: {}", e))?;
        let Some(model) = models.get(model_key) else {
            return Ok(Vec::new());
        };
        let model = model.lock().map_err(|e| format!("Lock error: {}", e))?;

        let mut best: HashMap<String, VectorHit> = HashMap::new();
        let calibrated = require_query_contrast && model_key == EMBEDDING_MODEL_KEY;
        for (modality, index) in [
            (Modality::Image, &model.image),
            (Modality::Text, &model.text),
        ] {
            let minimum_contrast = calibrated.then_some(MIN_QUERY_CONTRAST);
            let candidates = index.search_with_contrast(query, limit, minimum_contrast, within)?;
            for (memory_id, similarity) in candidates {
                if calibrated && !modality.accepts_semantic_score(similarity) {
                    continue;
                }
                best.entry(memory_id.clone())
                    .and_modify(|hit| {
                        if similarity > hit.similarity {
                            hit.similarity = similarity;
                            hit.modality = modality;
                        }
                    })
                    .or_insert(VectorHit {
                        memory_id,
                        similarity,
                        modality,
                    });
            }
        }

        let mut hits: Vec<VectorHit> = best.into_values().collect();
        hits.sort_by(|a, b| {
            b.similarity
                .partial_cmp(&a.similarity)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        hits.truncate(limit);
        Ok(hits)
    }

    pub fn len(&self, model_key: &str) -> usize {
        let Ok(models) = self.models.read() else {
            return 0;
        };
        let Some(model) = models.get(model_key) else {
            return 0;
        };
        let Ok(model) = model.lock() else {
            return 0;
        };
        model.image.len() + model.text.len()
    }
}

#[cfg(test)]
mod relevance_tests;

#[cfg(test)]
mod stored_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn promoted_neighbours_stay_reachable_in_small_indices() {
        let mut index = ModalityIndex::empty();
        for position in 0..64 {
            index
                .upsert(
                    &position.to_string(),
                    &[1.0, position as f32 / 64.0, 0.0, 0.0],
                )
                .unwrap();
            let hits = index.search(&[1.0, 0.0, 0.0, 0.0], 200).unwrap();
            assert_eq!(
                hits.len(),
                position + 1,
                "position {position}, hits {hits:?}"
            );
            for (expected, (memory_id, _)) in hits.iter().enumerate() {
                assert_eq!(memory_id, &expected.to_string());
            }
        }
    }

    #[test]
    fn replacing_and_removing_vectors_keeps_the_store_compact() {
        let mut index = ModalityIndex::empty();
        for id in ["a", "b", "c"] {
            index.upsert(id, &[1.0, 0.0]).unwrap();
        }
        index.upsert("a", &[0.0, 1.0]).unwrap();
        index.remove("a");
        assert_eq!(index.len(), 2);
        assert_eq!(index.vectors.len(), 4);
        index.upsert("d", &[0.0, 2.0]).unwrap();
        let hits = index.search(&[0.0, 1.0], 1).unwrap();
        assert_eq!(hits[0].0, "d");
        assert!((hits[0].1 - 1.0).abs() < 1e-6);
        index.remove("b");
        index.remove("c");
        index.remove("d");
        assert_eq!(index.len(), 0);
        assert!(index.vectors.is_empty());
    }

    #[test]
    fn a_space_search_scores_only_its_members() {
        let index = VectorIndex::new();
        for (id, embedding) in [("near", [1.0, 0.0]), ("member", [0.6, 0.8])] {
            index
                .upsert("test:model", Modality::Text, id, &embedding)
                .unwrap();
        }
        let members = HashSet::from(["member".to_string(), "gone".to_string()]);
        let hits = index
            .search_relevant_within("test:model", &[1.0, 0.0], 5, &members)
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].memory_id, "member");
    }

    #[test]
    #[ignore = "pre-release: 512 repetitions across two modalities build 1024 fresh vector indexes"]
    fn small_indices_return_every_neighbour_across_fresh_graphs() {
        for iteration in 0..512 {
            for modality in [Modality::Image, Modality::Text] {
                let index = VectorIndex::new();
                let embeddings = [
                    ("both", [1.0, 0.0, 0.0, 0.0]),
                    ("semantic-only", [0.9, 0.3, 0.0, 0.0]),
                    ("third", [0.8, 0.4, 0.0, 0.0]),
                ];
                for (position, (memory_id, embedding)) in embeddings.iter().enumerate() {
                    index
                        .upsert("test:model", modality, memory_id, embedding)
                        .unwrap();
                    let hits = index
                        .search("test:model", &[1.0, 0.0, 0.0, 0.0], 200)
                        .unwrap();
                    assert_eq!(
                        hits.len(),
                        position + 1,
                        "iteration {iteration}, modality {modality:?}, hits {hits:?}"
                    );
                    for ((expected_id, _), hit) in embeddings.iter().zip(&hits) {
                        assert_eq!(&hit.memory_id, expected_id);
                        assert_eq!(hit.modality, modality);
                    }
                }
            }
        }
    }
}
