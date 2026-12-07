use super::*;
use serde_json::Value;

fn fixture() -> Value {
    serde_json::from_str(include_str!("../search/semantic_fixture.json")).unwrap()
}

fn vector(value: &Value) -> Vec<f32> {
    serde_json::from_value(value.clone()).unwrap()
}

fn document(recorded: &Value, title: &str) -> Vec<f32> {
    vector(
        &recorded["documents"]
            .as_array()
            .unwrap()
            .iter()
            .find(|document| document["title"] == title)
            .unwrap()["embedding"],
    )
}

#[test]
fn reference_mean_is_pinned_to_the_model_not_the_library_or_held_out_queries() {
    let recorded = fixture();
    assert_eq!(query_reference::MODEL_VERSION, MODEL_VERSION);
    assert_eq!(query_reference::MEAN.len(), EMBEDDING_DIM);
    assert_eq!(
        vector(&recorded["provenance"]["mean"]),
        query_reference::MEAN
    );
    assert_eq!(
        recorded["provenance"]["references"],
        serde_json::json!(query_reference::WORDS)
    );
    assert!(query_reference::WORDS
        .iter()
        .all(|word| recorded["queries"].get(word).is_none()));
    assert!(query_reference::MEAN.iter().all(|value| value.is_finite()));
}

#[test]
fn background_similarity_is_scale_invariant() {
    let embedding = document(&fixture(), "Before instant");
    let scaled = embedding
        .iter()
        .map(|value| value * 3.0)
        .collect::<Vec<_>>();
    assert!((query_background(&embedding) - query_background(&scaled)).abs() < 1e-6);
    assert!((query_background(&embedding) - 0.702).abs() < 0.001);
}

#[test]
fn hub_admission_happens_before_the_limit_and_modality_winner() {
    let recorded = fixture();
    let query = vector(&recorded["queries"]["pet"]);
    let hub = document(&recorded, "After instant");
    let relevant = document(&recorded, "A sleepy kitten curled up on a warm blanket");
    let index = VectorIndex::new();
    index
        .upsert(EMBEDDING_MODEL_KEY, Modality::Image, "same", &hub)
        .unwrap();
    index
        .upsert(EMBEDDING_MODEL_KEY, Modality::Text, "same", &relevant)
        .unwrap();
    let raw = index.search(EMBEDDING_MODEL_KEY, &query, 1).unwrap();
    assert_eq!(raw[0].modality, Modality::Image);
    let admitted = index
        .search_relevant(EMBEDDING_MODEL_KEY, &query, 1)
        .unwrap();
    assert_eq!(admitted.len(), 1);
    assert_eq!(admitted[0].modality, Modality::Text);
    assert!(admitted[0].similarity < raw[0].similarity);
}

#[test]
fn a_valid_image_survives_a_higher_text_score_below_its_floor() {
    let mut query = vec![0.0; EMBEDDING_DIM];
    query[0] = 1.0;
    let vector = |similarity: f32| {
        let mut vector = vec![0.0; EMBEDDING_DIM];
        vector[0] = similarity;
        vector[1] = (1.0 - similarity * similarity).sqrt();
        vector
    };
    let index = VectorIndex::new();
    index
        .upsert(EMBEDDING_MODEL_KEY, Modality::Text, "link", &vector(0.65))
        .unwrap();
    index
        .upsert(EMBEDDING_MODEL_KEY, Modality::Image, "link", &vector(0.64))
        .unwrap();

    let raw = index.search(EMBEDDING_MODEL_KEY, &query, 1).unwrap();
    assert_eq!(raw[0].modality, Modality::Text);
    let admitted = index
        .search_relevant(EMBEDDING_MODEL_KEY, &query, 1)
        .unwrap();
    assert_eq!(admitted.len(), 1);
    assert_eq!(admitted[0].modality, Modality::Image);
}

#[test]
fn replacing_and_removing_a_vector_also_replaces_and_removes_its_background() {
    let recorded = fixture();
    let query = vector(&recorded["queries"]["pet"]);
    let hub = document(&recorded, "After instant");
    let relevant = document(&recorded, "A sleepy kitten curled up on a warm blanket");
    let index = VectorIndex::new();
    for (embedding, expected) in [(&hub, 0), (&relevant, 1), (&hub, 0), (&relevant, 1)] {
        index
            .upsert(EMBEDDING_MODEL_KEY, Modality::Text, "note", embedding)
            .unwrap();
        assert_eq!(
            index
                .search_relevant(EMBEDDING_MODEL_KEY, &query, 1)
                .unwrap()
                .len(),
            expected
        );
    }
    index.remove_memory("note").unwrap();
    assert!(index
        .search_relevant(EMBEDDING_MODEL_KEY, &query, 1)
        .unwrap()
        .is_empty());
    let models = index.models.read().unwrap();
    let model = models[EMBEDDING_MODEL_KEY].lock().unwrap();
    assert!(model.text.backgrounds.is_empty());
}

#[test]
fn another_models_space_does_not_use_the_embeddinggemma_reference_mean() {
    let recorded = fixture();
    let query = vector(&recorded["queries"]["pet"]);
    let hub = document(&recorded, "After instant");
    let index = VectorIndex::new();
    index
        .upsert("another-model", Modality::Text, "note", &hub)
        .unwrap();
    assert_eq!(
        index
            .search_relevant("another-model", &query, 1)
            .unwrap()
            .len(),
        1
    );
}
