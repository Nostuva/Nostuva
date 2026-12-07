use super::*;
use crate::enrichment::persist::store_signal;
use crate::media::embeddings::{embedding_signal, EMBEDDING_DIM, EMBEDDING_MODEL_KEY};
use crate::testing::*;

const CONSTRAINT: &str = "memory_signals_vector_metadata";

fn payload(values: usize) -> String {
    serde_json::json!({ "embedding": vec![0.5_f32; values], "modality": "image" }).to_string()
}

async fn try_sql(pool: &SqlitePool, sql: &str, bindings: &[&str]) -> Result<(), sqlx::Error> {
    let mut query = sqlx::query(sql);
    for binding in bindings {
        query = query.bind(*binding);
    }
    query.execute(pool).await.map(|_| ())
}

async fn assert_refused(pool: &SqlitePool, sql: &str, bindings: &[&str]) {
    let error = try_sql(pool, sql, bindings)
        .await
        .expect_err(&format!("accepted: {sql} {bindings:?}"));
    assert!(error.to_string().contains(CONSTRAINT), "{sql}: {error}");
}

async fn library() -> (tempfile::TempDir, SqlitePool) {
    let dir = tempfile::tempdir().unwrap();
    let pool = migrated_pool(&dir.path().join("memories.db")).await;
    insert_memory(&pool, "m", None, None).await;
    (dir, pool)
}

const INSERT_EMBEDDING: &str = "INSERT INTO memory_signals (id, memory_id, signal_type, producer, data_json, model_id, dimension)
    VALUES ('s', 'm', 'embedding', 'p', $1, $2, $3)";

#[tokio::test]
async fn a_fresh_library_records_vector_metadata_columns_on_signals() {
    let (_dir, pool) = library().await;
    let columns: Vec<String> =
        sqlx::query_scalar("SELECT name FROM pragma_table_info('memory_signals')")
            .fetch_all(&pool)
            .await
            .unwrap();

    assert!(columns.contains(&"model_id".to_string()));
    assert!(columns.contains(&"dimension".to_string()));
}

#[tokio::test]
async fn an_embedding_without_a_model_id_or_a_dimension_is_refused_by_the_database() {
    let (_dir, pool) = library().await;
    let data = payload(4);
    let both_missing = "INSERT INTO memory_signals (memory_id, signal_type, producer, data_json)
        VALUES ('m', 'embedding', 'p', $1)";
    let only_model =
        "INSERT INTO memory_signals (memory_id, signal_type, producer, data_json, model_id)
        VALUES ('m', 'embedding', 'p', $1, 'local:x')";
    let only_dimension =
        "INSERT INTO memory_signals (memory_id, signal_type, producer, data_json, dimension)
        VALUES ('m', 'embedding', 'p', $1, 4)";

    for sql in [both_missing, only_model, only_dimension] {
        assert_refused(&pool, sql, &[&data]).await;
    }
    let stored: i64 = sqlx::query_scalar("SELECT count(*) FROM memory_signals")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(stored, 0);
}

#[tokio::test]
async fn an_embedding_with_an_empty_model_id_or_an_invalid_dimension_is_refused() {
    let (_dir, pool) = library().await;
    let data = payload(4);
    let model_ids = ["", "   "];
    let with_model_id = "INSERT INTO memory_signals (memory_id, signal_type, producer, data_json, model_id, dimension)
        VALUES ('m', 'embedding', 'p', $1, $2, 4)";
    for model_id in model_ids {
        assert_refused(&pool, with_model_id, &[&data, model_id]).await;
    }

    let with_dimension = "INSERT INTO memory_signals (memory_id, signal_type, producer, data_json, model_id, dimension)
        VALUES ('m', 'embedding', 'p', $1, 'local:x', $2)";
    for dimension in ["0", "-4", "3", "5", "4.5", "four"] {
        assert_refused(&pool, with_dimension, &[&data, dimension]).await;
    }
}

#[tokio::test]
async fn an_embedding_whose_dimension_disagrees_with_its_values_is_refused() {
    let (_dir, pool) = library().await;
    for data in [
        payload(3),
        payload(0),
        r#"{"modality":"image"}"#.to_string(),
        r#"{"embedding":"abcd","modality":"image"}"#.to_string(),
        "[0.5,0.5,0.5,0.5]".to_string(),
    ] {
        let attempt = try_sql(&pool, INSERT_EMBEDDING, &[&data, "local:x", "4"]).await;
        assert!(attempt.is_err(), "{data} was accepted");
    }
    let malformed = try_sql(&pool, INSERT_EMBEDDING, &["{not json", "local:x", "4"]).await;
    assert!(malformed.is_err());
}

#[tokio::test]
async fn clearing_or_corrupting_the_metadata_of_a_stored_embedding_is_refused() {
    let (_dir, pool) = library().await;
    try_sql(&pool, INSERT_EMBEDDING, &[&payload(4), "local:x", "4"])
        .await
        .unwrap();

    for update in [
        "UPDATE memory_signals SET model_id = NULL",
        "UPDATE memory_signals SET dimension = NULL",
        "UPDATE memory_signals SET model_id = ''",
        "UPDATE memory_signals SET dimension = 0",
        "UPDATE memory_signals SET dimension = 5",
        "UPDATE memory_signals SET data_json = '{\"embedding\":[1.0],\"modality\":\"image\"}'",
    ] {
        assert_refused(&pool, update, &[]).await;
    }
    try_sql(
        &pool,
        "UPDATE memory_signals SET model_id = 'local:y', dimension = 4",
        &[],
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn a_reading_cannot_be_turned_into_an_embedding_without_metadata() {
    let (_dir, pool) = library().await;
    insert_signal(
        &pool,
        "m",
        "ocr",
        "local:ocr",
        serde_json::json!({ "text": "x" }),
    )
    .await;

    assert_refused(
        &pool,
        "UPDATE memory_signals SET signal_type = 'embedding'",
        &[],
    )
    .await;
}

#[tokio::test]
async fn readings_without_vector_metadata_are_still_stored() {
    let (_dir, pool) = library().await;
    for (signal_type, data) in [
        ("ocr", serde_json::json!({ "text": "x" })),
        ("caption", serde_json::json!({ "text": "y" })),
        ("color_palette", serde_json::json!({ "colors": [] })),
        ("tags", serde_json::json!({ "tags": [] })),
    ] {
        insert_signal(&pool, "m", signal_type, "local:any", data).await;
    }

    let stored: Vec<(String, Option<String>, Option<i64>)> = sqlx::query_as(
        "SELECT signal_type, model_id, dimension FROM memory_signals ORDER BY signal_type",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(stored.len(), 4);
    assert!(stored
        .iter()
        .all(|(_, model_id, dimension)| model_id.is_none() && dimension.is_none()));
}

#[tokio::test]
async fn the_launch_encoder_signal_is_stored_with_its_model_id_and_dimension() {
    let (_dir, pool) = library().await;
    let signal = embedding_signal("m", launch_vector(&[1.0, 0.25]), "text").unwrap();

    store_signal(&pool, &signal).await.unwrap();

    let (model_id, dimension, producer): (String, i64, String) = sqlx::query_as(
        "SELECT model_id, dimension, producer FROM memory_signals WHERE signal_type = 'embedding'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(model_id, "local:embeddinggemma2");
    assert_eq!(dimension, 512);
    assert_eq!(producer, EMBEDDING_MODEL_KEY);
}

#[tokio::test]
async fn storing_an_embedding_signal_without_metadata_fails_at_the_database() {
    let (_dir, pool) = library().await;
    let mut signal = embedding_signal("m", launch_vector(&[1.0]), "text").unwrap();
    signal.model_id = None;

    let error = store_signal(&pool, &signal).await.unwrap_err();

    assert!(error.contains(CONSTRAINT), "{error}");
}

#[tokio::test]
async fn re_embedding_replaces_the_signal_and_keeps_its_metadata() {
    let (_dir, pool) = library().await;
    for first in [1.0, 0.0] {
        let signal = embedding_signal("m", launch_vector(&[first, 1.0]), "image").unwrap();
        store_signal(&pool, &signal).await.unwrap();
    }

    let rows: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM memory_signals WHERE model_id = 'local:embeddinggemma2' AND dimension = 512",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(rows, 1);
}

#[tokio::test]
async fn stored_launch_vectors_return_the_same_semantic_result_after_a_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("memories.db");
    {
        let pool = migrated_pool(&path).await;
        for (id, leading) in [("cat", [1.0, 0.1]), ("car", [0.0, 1.0])] {
            insert_memory(&pool, id, None, None).await;
            let signal = embedding_signal(id, launch_vector(&leading), "image").unwrap();
            store_signal(&pool, &signal).await.unwrap();
        }
        pool.close().await;
    }

    let reopened = open_pool(&path).await;
    let index = VectorIndex::new();
    index.ensure_rebuilt(&reopened).await.unwrap();
    let hits = index
        .search(EMBEDDING_MODEL_KEY, &launch_vector(&[1.0, 0.0]), 2)
        .unwrap();

    assert_eq!(index.len(EMBEDDING_MODEL_KEY), 2);
    assert_eq!(hits[0].memory_id, "cat");
    assert_eq!(hits[1].memory_id, "car");
    assert!(hits[0].similarity > 0.99);
}

#[tokio::test]
async fn a_launch_model_vector_of_the_wrong_dimension_never_enters_the_index() {
    let (_dir, pool) = library().await;
    insert_memory(&pool, "short", None, None).await;
    insert_embedding(&pool, "short", EMBEDDING_MODEL_KEY, &[1.0, 0.0, 0.0, 0.0]).await;
    insert_embedding(&pool, "m", EMBEDDING_MODEL_KEY, &launch_vector(&[1.0])).await;
    sqlx::query("UPDATE memory_signals SET version = $1")
        .bind(MODEL_VERSION)
        .execute(&pool)
        .await
        .unwrap();

    let index = VectorIndex::new();
    index.ensure_rebuilt(&pool).await.unwrap();
    let hits = index
        .search(EMBEDDING_MODEL_KEY, &launch_vector(&[1.0]), 5)
        .unwrap();

    assert_eq!(index.len(EMBEDDING_MODEL_KEY), 1);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].memory_id, "m");
}

#[tokio::test]
async fn reindexing_skips_a_vector_of_the_wrong_dimension() {
    let (_dir, pool) = library().await;
    insert_embedding(&pool, "m", EMBEDDING_MODEL_KEY, &[1.0, 0.0, 0.0, 0.0]).await;
    sqlx::query("UPDATE memory_signals SET version = $1")
        .bind(MODEL_VERSION)
        .execute(&pool)
        .await
        .unwrap();

    let index = VectorIndex::new();
    index
        .reindex_memories(&pool, &["m".to_string()])
        .await
        .unwrap();

    assert_eq!(index.len(EMBEDDING_MODEL_KEY), 0);
}

#[test]
fn a_stored_vector_must_match_its_recorded_model_and_dimension() {
    let launch = payload(EMBEDDING_DIM);

    assert!(StoredVector::read(EMBEDDING_MODEL_KEY, 512, &launch).is_ok());
    assert!(StoredVector::read(EMBEDDING_MODEL_KEY, 768, &launch).is_err());
    assert!(StoredVector::read(EMBEDDING_MODEL_KEY, 0, &launch).is_err());
    assert!(StoredVector::read(EMBEDDING_MODEL_KEY, -512, &launch).is_err());
    assert!(StoredVector::read("", 512, &launch).is_err());
    assert!(StoredVector::read(EMBEDDING_MODEL_KEY, 4, &payload(4)).is_err());
    assert!(StoredVector::read("test:model", 4, &payload(4)).is_ok());
    assert!(StoredVector::read("test:model", 5, &payload(4)).is_err());
    assert!(StoredVector::read("test:model", 4, "[1,2,3,4]").is_err());
    assert!(StoredVector::read(
        "test:model",
        4,
        r#"{"embedding":[1,2,3,4],"modality":"audio"}"#
    )
    .is_err());
}

#[tokio::test]
#[ignore = "needs the downloaded EmbeddingGemma 2 files: NOSTUVA_MEASURE_MODELS=<app data>/models"]
async fn the_real_encoder_persists_its_identity_and_finds_the_nearer_meaning() {
    use crate::media::embeddings::{EmbeddingGemmaEncoder, TextRole};
    let models = std::path::PathBuf::from(std::env::var("NOSTUVA_MEASURE_MODELS").unwrap());
    let encoder = EmbeddingGemmaEncoder::new(models.join("embeddinggemma2"));
    let (_dir, pool) = library().await;

    for (id, text) in [
        ("kitten", "A small kitten sleeping on a sofa"),
        ("engine", "Repairing the carburettor of a diesel truck"),
    ] {
        insert_memory(&pool, id, None, None).await;
        let vector = encoder.encode_text(text, TextRole::Document).await.unwrap();
        store_signal(&pool, &embedding_signal(id, vector, "text").unwrap())
            .await
            .unwrap();
    }

    let stored: Vec<(String, i64)> = sqlx::query_as(
        "SELECT model_id, dimension FROM memory_signals WHERE signal_type = 'embedding'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(stored.len(), 2);
    assert!(stored
        .iter()
        .all(|(model_id, dimension)| model_id == "local:embeddinggemma2" && *dimension == 512));

    let index = VectorIndex::new();
    index.ensure_rebuilt(&pool).await.unwrap();
    let query = encoder
        .encode_text("cat napping", TextRole::Query)
        .await
        .unwrap();
    let hits = index.search(EMBEDDING_MODEL_KEY, &query, 2).unwrap();
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[0].memory_id, "kitten");
}
