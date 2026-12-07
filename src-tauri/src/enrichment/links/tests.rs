use super::*;
use crate::links::model::{LinkDetails, ScreenshotReference, ScreenshotRole};
use crate::testing::*;

async fn link(pool: &SqlitePool) {
    insert_memory(pool, "link", Some("Heading"), None).await;
    let details = LinkDetails {
        title: Some("fetchedtitleuniqueword".to_string()),
        description: Some("fetcheddescriptionuniqueword".to_string()),
        readable_text: "pageuniqueword".to_string(),
        screenshots: vec![
            ScreenshotReference {
                role: ScreenshotRole::Phone,
                content_hash: "a".repeat(64),
                width: 390,
                height: 844,
            },
            ScreenshotReference {
                role: ScreenshotRole::Desktop,
                content_hash: "b".repeat(64),
                width: 1440,
                height: 900,
            },
        ],
        ..Default::default()
    };
    sqlx::query("UPDATE memories SET type = 'link', source_url = 'https://example.org', payload_json = $1 WHERE id = 'link'")
        .bind(serde_json::to_string(&details).unwrap()).execute(pool).await.unwrap();
}

fn reading(role: &str, hash: &str, text: &str) -> Signal {
    Signal::new(
        "link".to_string(),
        SignalType::OCR,
        format!("local:link:ocr:{role}"),
        serde_json::json!({"text":text,"linkRole":role,"contentHash":hash}),
    )
}

#[tokio::test]
async fn page_text_and_both_screenshot_readings_are_searchable_and_embedding_sources() {
    let directory = tempfile::tempdir().unwrap();
    let pool = migrated_pool(&directory.path().join("db")).await;
    link(&pool).await;
    let snapshot = input::load(&pool, "link").await.unwrap().unwrap();
    let signals = [
        reading("phone", &"a".repeat(64), "phoneuniqueword"),
        reading("desktop", &"b".repeat(64), "desktopuniqueword"),
    ];
    assert!(
        persist::replace(&pool, &snapshot, SignalType::OCR, &signals, None)
            .await
            .unwrap()
    );
    for word in [
        "pageuniqueword",
        "phoneuniqueword",
        "desktopuniqueword",
        "fetchedtitleuniqueword",
        "fetcheddescriptionuniqueword",
    ] {
        let count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM memories_fts WHERE memories_fts MATCH $1 AND memory_id = 'link'",
        )
        .bind(word)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(count, 1, "{word}");
    }
    let current = input::load(&pool, "link").await.unwrap().unwrap();
    let sources = text_sources(&current)
        .into_iter()
        .map(|input| input.text)
        .collect::<Vec<_>>()
        .join(" ");
    for word in [
        "pageuniqueword",
        "phoneuniqueword",
        "desktopuniqueword",
        "fetchedtitleuniqueword",
        "fetcheddescriptionuniqueword",
    ] {
        assert!(sources.contains(word));
    }
}

#[tokio::test]
async fn stale_results_cannot_replace_readings_after_edit_or_trash() {
    let directory = tempfile::tempdir().unwrap();
    let pool = migrated_pool(&directory.path().join("db")).await;
    link(&pool).await;
    let snapshot = input::load(&pool, "link").await.unwrap().unwrap();
    sqlx::query("UPDATE memories SET payload_json = json_set(payload_json, '$.screenshots[0].contentHash', 'new') WHERE id = 'link'").execute(&pool).await.unwrap();
    assert!(!persist::replace(
        &pool,
        &snapshot,
        SignalType::OCR,
        &[reading("phone", &"a".repeat(64), "stale")],
        None
    )
    .await
    .unwrap());
    let snapshot = input::load(&pool, "link").await.unwrap().unwrap();
    soft_delete(&pool, "link").await;
    assert!(
        !persist::replace(&pool, &snapshot, SignalType::OCR, &[], None)
            .await
            .unwrap()
    );
    let count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM memory_signals WHERE memory_id = 'link'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(count, 0);
}

#[tokio::test]
async fn both_modalities_survive_persistence_and_index_rebuild() {
    let directory = tempfile::tempdir().unwrap();
    let pool = migrated_pool(&directory.path().join("db")).await;
    link(&pool).await;
    let snapshot = input::load(&pool, "link").await.unwrap().unwrap();
    let mut text = vec![0.0; crate::media::embeddings::EMBEDDING_DIM];
    text[0] = 1.0;
    let mut image = vec![0.0; crate::media::embeddings::EMBEDDING_DIM];
    image[1] = 1.0;
    let signals = [
        link_embedding("link", text.clone(), Modality::Text).unwrap(),
        link_embedding("link", image.clone(), Modality::Image).unwrap(),
    ];
    assert!(
        persist::replace(&pool, &snapshot, SignalType::Embedding, &signals, None)
            .await
            .unwrap()
    );
    let index = VectorIndex::new();
    index.ensure_rebuilt(&pool).await.unwrap();
    for (query, modality) in [(text, Modality::Text), (image, Modality::Image)] {
        let found = index
            .search(crate::media::embeddings::EMBEDDING_MODEL_KEY, &query, 1)
            .unwrap();
        assert_eq!(found[0].memory_id, "link");
        assert_eq!(found[0].modality, modality);
    }
}

#[tokio::test]
async fn one_followup_waits_behind_running_link_analysis() {
    let directory = tempfile::tempdir().unwrap();
    let pool = migrated_pool(&directory.path().join("db")).await;
    link(&pool).await;
    let first = queue::create_jobs(&pool, "link", &[JobType::Embedding])
        .await
        .unwrap();
    sqlx::query("UPDATE enrichment_jobs SET status = 'running' WHERE id = $1")
        .bind(&first[0])
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        queue::create_jobs(&pool, "link", &[JobType::Embedding])
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(queue::create_jobs(&pool, "link", &[JobType::Embedding])
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn obsolete_screenshot_text_is_not_embedded() {
    let directory = tempfile::tempdir().unwrap();
    let pool = migrated_pool(&directory.path().join("db")).await;
    link(&pool).await;
    insert_signal(
        &pool,
        "link",
        "ocr",
        "local:link:ocr:phone",
        serde_json::json!({"text":"oldcapture", "linkRole":"phone", "contentHash":"c".repeat(64)}),
    )
    .await;
    let snapshot = input::load(&pool, "link").await.unwrap().unwrap();
    assert!(!text_sources(&snapshot)
        .into_iter()
        .map(|input| input.text)
        .collect::<Vec<_>>()
        .join(" ")
        .contains("oldcapture"));
}

#[tokio::test]
async fn a_page_without_images_is_queued_for_text_embedding() {
    let directory = tempfile::tempdir().unwrap();
    let pool = migrated_pool(&directory.path().join("db")).await;
    link(&pool).await;
    sqlx::query("UPDATE memories SET payload_json = json_set(payload_json, '$.screenshots', json('[]')) WHERE id = 'link'").execute(&pool).await.unwrap();
    let snapshot = input::load(&pool, "link").await.unwrap().unwrap();
    assert!(snapshot
        .images(&pool, directory.path(), true)
        .await
        .unwrap()
        .unwrap()
        .is_empty());
    assert_eq!(
        crate::enrichment::background::enqueue_edited_links(&pool)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        crate::enrichment::background::enqueue_edited_links(&pool)
            .await
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn screenshot_inputs_wait_for_sync_bytes_and_ignore_attachment_order() {
    let directory = tempfile::tempdir().unwrap();
    let pool = migrated_pool(&directory.path().join("db")).await;
    link(&pool).await;
    let snapshot = input::load(&pool, "link").await.unwrap().unwrap();
    assert!(snapshot
        .images(&pool, directory.path(), false)
        .await
        .unwrap()
        .is_none());
    for (id, hash, position) in [
        ("icon", "c".repeat(64), 0),
        ("desktop", "b".repeat(64), 1),
        ("phone", "a".repeat(64), 2),
    ] {
        sqlx::query("INSERT INTO attachments(id, content_hash, mime_type, byte_size, storage_relpath) VALUES($1,$2,'image/webp',3,$1)")
            .bind(id).bind(hash).execute(&pool).await.unwrap();
        sqlx::query(
            "INSERT INTO memory_attachments(memory_id,attachment_id,position) VALUES('link',$1,$2)",
        )
        .bind(id)
        .bind(position)
        .execute(&pool)
        .await
        .unwrap();
    }
    assert!(snapshot
        .images(&pool, directory.path(), false)
        .await
        .unwrap()
        .is_none());
    std::fs::write(directory.path().join("phone"), b"png").unwrap();
    std::fs::write(directory.path().join("desktop"), b"png").unwrap();
    let images = snapshot
        .images(&pool, directory.path(), false)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(images.len(), 2);
    assert_eq!(images[0].role, Some(ScreenshotRole::Phone));
    assert_eq!(images[1].role, Some(ScreenshotRole::Desktop));
}

#[tokio::test]
async fn renaming_a_link_does_not_discard_current_screenshot_text() {
    let directory = tempfile::tempdir().unwrap();
    let pool = migrated_pool(&directory.path().join("db")).await;
    link(&pool).await;
    let snapshot = input::load(&pool, "link").await.unwrap().unwrap();
    sqlx::query("UPDATE memories SET title = 'Renamed' WHERE id = 'link'")
        .execute(&pool)
        .await
        .unwrap();
    assert!(persist::replace(
        &pool,
        &snapshot,
        SignalType::OCR,
        &[reading("phone", &"a".repeat(64), "currentreading")],
        None
    )
    .await
    .unwrap());
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM memories_fts WHERE memories_fts MATCH 'currentreading'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(count, 1);
    sqlx::query("UPDATE memories SET payload_json = json_set(payload_json, '$.screenshots[0].contentHash', 'changed') WHERE id = 'link'").execute(&pool).await.unwrap();
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM memories_fts WHERE memories_fts MATCH 'currentreading'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(count, 0);
}

#[tokio::test]
async fn synced_recapture_requeues_missing_readings_even_after_completed_ocr() {
    let pool = migrated_pool(std::path::Path::new(":memory:")).await;
    link(&pool).await;
    queue::create_jobs(&pool, "link", &[JobType::Ocr])
        .await
        .unwrap();
    sqlx::query(
        "UPDATE enrichment_jobs SET status='completed', completed_at=1 WHERE memory_id='link'",
    )
    .execute(&pool)
    .await
    .unwrap();
    let snapshot = input::load(&pool, "link").await.unwrap().unwrap();
    persist::replace(
        &pool,
        &snapshot,
        SignalType::OCR,
        &[
            reading("phone", &"a".repeat(64), "phone"),
            reading("desktop", &"b".repeat(64), "desktop"),
        ],
        None,
    )
    .await
    .unwrap();
    crate::enrichment::background::enqueue_edited_links(&pool)
        .await
        .unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM enrichment_jobs WHERE job_type='ocr' AND status='pending'"
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        0
    );
    sqlx::query("UPDATE memories SET payload_json=json_set(payload_json,'$.screenshots[0].contentHash',$1) WHERE id='link'")
        .bind("d".repeat(64)).execute(&pool).await.unwrap();
    crate::enrichment::background::enqueue_edited_links(&pool)
        .await
        .unwrap();
    crate::enrichment::background::enqueue_edited_links(&pool)
        .await
        .unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM enrichment_jobs WHERE job_type='ocr' AND status='pending'"
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        1
    );
}

#[tokio::test]
async fn a_one_mib_link_is_bounded_before_model_inference_with_current_ocr_and_user_text_kept() {
    use crate::media::document_tokens::{
        plan_documents, MAX_MEMORY_CONTENT_TOKENS, MAX_MEMORY_TEXT_BATCHES,
    };
    let directory = tempfile::tempdir().unwrap();
    let pool = migrated_pool(&directory.path().join("db")).await;
    link(&pool).await;
    let mut snapshot = input::load(&pool, "link").await.unwrap().unwrap();
    snapshot.details.title = Some("heading".to_string());
    snapshot.details.description = Some("description".to_string());
    snapshot.details.readable_text = "page ".repeat(1024 * 1024 / 5 + 1);
    snapshot.details.readable_text.truncate(1024 * 1024);
    crate::links::validation::details(&snapshot.details).unwrap();
    sqlx::query("UPDATE memories SET title = 'user', payload_json = $1 WHERE id = 'link'")
        .bind(serde_json::to_string(&snapshot.details).unwrap())
        .execute(&pool)
        .await
        .unwrap();
    let current = input::load(&pool, "link").await.unwrap().unwrap();
    let readings = [
        reading("phone", &"a".repeat(64), "ocr 🌊"),
        reading("desktop", &"b".repeat(64), "ocr 終"),
    ];
    assert!(
        persist::replace(&pool, &current, SignalType::OCR, &readings, None)
            .await
            .unwrap()
    );
    let current = input::load(&pool, "link").await.unwrap().unwrap();
    assert_eq!(current.details.readable_text.len(), 1024 * 1024);
    let sources = text_sources(&current);
    let planned =
        plan_documents(&crate::media::document_tokens::tests::tokenizer(), &sources).unwrap();
    let count = |id| {
        planned
            .iter()
            .flatten()
            .flatten()
            .filter(|token| **token == id)
            .count()
    };
    assert!(
        count(1) <= MAX_MEMORY_CONTENT_TOKENS,
        "page tokens admitted: {}",
        count(1)
    );
    assert_eq!(count(2), 1);
    assert_eq!(count(3), 2);
    assert_eq!(count(4), 1);
    assert_eq!(count(5), 1);
    assert_eq!(count(6), 1);
    assert_eq!(count(7), 1);
    assert!(planned.iter().map(Vec::len).sum::<usize>() <= MAX_MEMORY_TEXT_BATCHES);
    let stored = input::load(&pool, "link").await.unwrap().unwrap();
    assert_eq!(stored.details, current.details);
    assert_eq!(stored.text_signals, current.text_signals);
}
