use super::*;
use crate::structs::settings::{CloudKindSetting, CloudModel};
use crate::testing::*;

const OLD: i64 = 1_000;
const SINCE: i64 = 5_000;

async fn memory(pool: &SqlitePool, id: &str, kind: &str, mime: Option<&str>, created_at: i64) {
    insert_memory(pool, id, Some("Tide tables"), None).await;
    sqlx::query("UPDATE memories SET type = $2, created_at = $3, updated_at = $3 WHERE id = $1")
        .bind(id)
        .bind(kind)
        .bind(created_at)
        .execute(pool)
        .await
        .unwrap();
    if let Some(mime) = mime {
        sqlx::query("INSERT INTO attachments (id, content_hash, mime_type, byte_size, storage_relpath) VALUES ($1, $1, $2, 1, $1)")
            .bind(format!("a-{id}"))
            .bind(mime)
            .execute(pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO memory_attachments (memory_id, attachment_id) VALUES ($1, $2)")
            .bind(id)
            .bind(format!("a-{id}"))
            .execute(pool)
            .await
            .unwrap();
    }
}

fn settings(rows: &[CloudKind], inputs: &[&str]) -> EnrichmentSettings {
    let mut settings = EnrichmentSettings::default();
    settings.cloud_ai.main_model = Some(CloudModel {
        id: "openai/gpt-5-mini".into(),
        inputs: inputs.iter().map(|input| input.to_string()).collect(),
        json_schema: true,
    });
    for kind in rows {
        *settings.cloud_ai.row_mut(*kind) = CloudKindSetting {
            enabled: true,
            model: None,
            since: Some(SINCE),
        };
    }
    settings
}

async fn queued(pool: &SqlitePool) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT memory_id FROM enrichment_jobs WHERE job_type = 'vlm_tagging' AND status = 'pending' ORDER BY memory_id",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn found_by(pool: &SqlitePool, word: &str) -> Vec<String> {
    sqlx::query_scalar("SELECT memory_id FROM memories_fts WHERE memories_fts MATCH $1")
        .bind(word)
        .fetch_all(pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn each_memory_has_the_kind_of_the_row_that_covers_it() {
    let directory = tempfile::tempdir().unwrap();
    let pool = migrated_pool(&directory.path().join("db")).await;
    for (id, kind, mime) in [
        ("photo", "image", Some("image/jpeg")),
        ("svg", "image", Some("image/svg+xml")),
        ("link", "link", Some("image/png")),
        ("note", "note", None),
        ("pdf", "document", Some("application/pdf")),
        ("counter", "counter", None),
        ("voice", "voice", Some("audio/ogg")),
        ("song", "audio", Some("audio/mpeg")),
        ("clip", "video", Some("video/mp4")),
    ] {
        memory(&pool, id, kind, mime, SINCE).await;
    }
    let kind = |id: &'static str| {
        let pool = pool.clone();
        async move { kind_of(&pool, id).await.unwrap() }
    };
    assert_eq!(kind("photo").await, Some(CloudKind::Photos));
    assert_eq!(kind("svg").await, None);
    assert_eq!(kind("link").await, Some(CloudKind::NotesLinks));
    assert_eq!(kind("note").await, Some(CloudKind::NotesLinks));
    assert_eq!(kind("pdf").await, Some(CloudKind::Pdfs));
    assert_eq!(kind("counter").await, None);
    assert_eq!(kind("voice").await, Some(CloudKind::Voice));
    assert_eq!(kind("song").await, Some(CloudKind::Voice));
    assert_eq!(kind("clip").await, Some(CloudKind::Video));

    soft_delete(&pool, "photo").await;
    assert_eq!(kind("photo").await, None, "in Trash");
}

#[tokio::test]
async fn only_settled_memories_saved_since_the_row_went_on_are_queued() {
    let directory = tempfile::tempdir().unwrap();
    let pool = migrated_pool(&directory.path().join("db")).await;
    memory(&pool, "new-note", "note", None, SINCE + 1).await;
    memory(&pool, "old-note", "note", None, OLD).await;
    memory(&pool, "new-link", "link", None, SINCE + 1).await;
    memory(&pool, "fetching-link", "link", None, SINCE + 1).await;
    sqlx::query("INSERT INTO link_capture_jobs (memory_id, job_id, source_url, fetch_generation, capture_generation, fetch_state, capture_state) VALUES ('fetching-link', 'j', 'https://example.com', 'g', 'g', 'pending', 'pending')")
        .execute(&pool)
        .await
        .unwrap();
    memory(&pool, "new-photo", "image", Some("image/jpeg"), SINCE + 1).await;
    let typing = chrono::Utc::now().timestamp_millis();
    memory(&pool, "typing-note", "note", None, typing).await;

    assert_eq!(enqueue(&pool, &settings(&[], &["text", "image"])).await.unwrap(), 0, "rows off");
    assert_eq!(
        enqueue(&pool, &settings(&[CloudKind::NotesLinks, CloudKind::Photos], &["image"])).await.unwrap(),
        1,
        "an image-only model can't read notes"
    );
    assert_eq!(queued(&pool).await, ["new-photo"]);

    enqueue(&pool, &settings(&[CloudKind::NotesLinks], &["text"])).await.unwrap();
    assert_eq!(queued(&pool).await, ["new-link", "new-note", "new-photo"]);
    assert_eq!(enqueue(&pool, &settings(&[CloudKind::NotesLinks], &["text"])).await.unwrap(), 0, "queued once");
}

#[tokio::test]
async fn an_edited_note_is_sent_again_but_a_photo_is_not() {
    let directory = tempfile::tempdir().unwrap();
    let pool = migrated_pool(&directory.path().join("db")).await;
    memory(&pool, "note", "note", None, SINCE + 1).await;
    memory(&pool, "photo", "image", Some("image/jpeg"), SINCE + 1).await;
    let both = settings(&[CloudKind::NotesLinks, CloudKind::Photos], &["text", "image"]);
    enqueue(&pool, &both).await.unwrap();
    sqlx::query("UPDATE enrichment_jobs SET status = 'completed', created_at = $1")
        .bind(SINCE + 2)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE memories SET updated_at = $1")
        .bind(SINCE + 3)
        .execute(&pool)
        .await
        .unwrap();
    enqueue(&pool, &both).await.unwrap();
    assert_eq!(queued(&pool).await, ["note"]);
}

#[tokio::test]
async fn a_note_sends_its_text_and_a_link_its_address_title_and_captured_text() {
    let directory = tempfile::tempdir().unwrap();
    let pool = migrated_pool(&directory.path().join("db")).await;
    insert_memory(&pool, "note", Some("Groceries"), Some("Oat milk")).await;
    let Some(CloudInput::Note { text }) = text_input(&pool, "note").await.unwrap() else {
        panic!("expected a note");
    };
    assert_eq!(text, "Groceries\nOat milk");

    insert_memory(&pool, "link", None, None).await;
    sqlx::query("UPDATE memories SET type = 'link', description = 'my own words', source_url = 'https://example.com/tide', payload_json = $1 WHERE id = 'link'")
        .bind(r#"{"schemaVersion":1,"title":"Tide tables","description":"Daily tides","readableText":"High water at 6.","screenshots":[]}"#)
        .execute(&pool)
        .await
        .unwrap();
    let Some(CloudInput::Link { address, title, text }) = text_input(&pool, "link").await.unwrap() else {
        panic!("expected a link");
    };
    assert_eq!(address, "https://example.com/tide");
    assert_eq!(title, "Tide tables");
    assert_eq!(text, "Daily tides\n\nHigh water at 6.");
    assert!(!text.contains("my own words"), "the person's description stays home");

    insert_memory(&pool, "blank", None, None).await;
    assert!(text_input(&pool, "blank").await.unwrap().is_none());
}

#[tokio::test]
async fn a_cloud_description_is_searchable_removable_and_leaves_the_persons_description() {
    let directory = tempfile::tempdir().unwrap();
    let pool = migrated_pool(&directory.path().join("db")).await;
    insert_memory(&pool, "photo", None, None).await;
    sqlx::query("UPDATE memories SET description = 'Mine' WHERE id = 'photo'")
        .execute(&pool)
        .await
        .unwrap();
    let tag = |name: &str| crate::media::VlmTag {
        name: name.into(),
        category: "object".into(),
        confidence: 0.9,
    };
    for description in ["An old lighthouse above a stormy harbour.", "A red lighthouse."] {
        persist_analysis(
            &pool,
            "photo",
            "google/gemma-4-31b-it:free",
            vlm_tagging::CloudAnalysis {
                tags: ["lighthouse", "sea", "storm", "rocks", "grey"].map(tag).to_vec(),
                description: description.into(),
            },
            None,
        )
        .await
        .unwrap();
    }

    assert_eq!(found_by(&pool, "red").await, ["photo"]);
    assert!(found_by(&pool, "harbour").await.is_empty(), "the newer description replaces the older");
    let description: String = sqlx::query_scalar("SELECT description FROM memories WHERE id = 'photo'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(description, "Mine");

    persist::clear_signals_by_producer_prefix(&pool, "photo", SignalType::Caption, CLOUD_PRODUCER_PREFIX)
        .await
        .unwrap();
    assert!(found_by(&pool, "red").await.is_empty());
}

#[tokio::test]
async fn veiled_words_in_a_note_are_never_sent() {
    let directory = tempfile::tempdir().unwrap();
    let pool = migrated_pool(&directory.path().join("db")).await;
    let body = r#"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"Wifi code "},{"type":"text","text":"hunter2","marks":[{"type":"veil","attrs":{"id":"a"}}]}]}]}"#;
    insert_memory(&pool, "note", None, Some(body)).await;
    let Some(CloudInput::Note { text }) = text_input(&pool, "note").await.unwrap() else {
        panic!("expected a note");
    };
    assert!(text.starts_with("Wifi code"));
    assert!(!text.contains("hunter2"));
}

#[tokio::test]
async fn switching_a_row_off_cancels_its_waiting_jobs() {
    let directory = tempfile::tempdir().unwrap();
    let pool = migrated_pool(&directory.path().join("db")).await;
    memory(&pool, "note", "note", None, SINCE + 1).await;
    memory(&pool, "photo", "image", Some("image/jpeg"), SINCE + 1).await;
    let both = settings(&[CloudKind::NotesLinks, CloudKind::Photos], &["text", "image"]);
    enqueue(&pool, &both).await.unwrap();

    let photos_only = settings(&[CloudKind::Photos], &["text", "image"]);
    cancel_unwanted(&pool, &photos_only.cloud_ai).await.unwrap();
    assert_eq!(queued(&pool).await, ["photo"]);
}

#[tokio::test]
async fn a_note_holding_a_vault_file_is_skipped_without_stopping_the_rest() {
    let directory = tempfile::tempdir().unwrap();
    let pool = migrated_pool(&directory.path().join("db")).await;
    memory(&pool, "a-held", "note", None, SINCE + 1).await;
    memory(&pool, "b-open", "note", None, SINCE + 1).await;
    sqlx::query("INSERT INTO attachments (id, content_hash, mime_type, byte_size, storage_relpath) VALUES ('held-file', 'held-file', 'image/png', 1, 'x')")
        .execute(&pool)
        .await
        .unwrap();
    let vault = "v".repeat(32);
    sqlx::query("INSERT INTO vault_spaces (space_id, descriptor, epoch) VALUES ($1, zeroblob(131), 1)")
        .bind(&vault)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO held_attachments (attachment_id, vault_space_id) VALUES ('held-file', $1)")
        .bind(&vault)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE memories SET body = 'see held-file' WHERE id = 'a-held'")
        .execute(&pool)
        .await
        .unwrap();
    enqueue(&pool, &settings(&[CloudKind::NotesLinks], &["text"])).await.unwrap();
    assert_eq!(queued(&pool).await, ["b-open"]);
    assert_eq!(kind_of(&pool, "a-held").await.unwrap(), None);
}

#[tokio::test]
async fn a_result_arriving_after_its_memory_left_the_plain_library_writes_nothing() {
    let directory = tempfile::tempdir().unwrap();
    let pool = migrated_pool(&directory.path().join("db")).await;
    let analysis = || vlm_tagging::CloudAnalysis {
        tags: vec![crate::media::VlmTag { name: "harbour".into(), category: "scene".into(), confidence: 0.9 }],
        description: "Boats moored at the harbour.".into(),
    };
    let written = |id: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, i64>(
                "SELECT (SELECT COUNT(*) FROM memory_signals WHERE memory_id = $1)
                      + (SELECT COUNT(*) FROM memory_tags WHERE memory_id = $1)
                      + (SELECT COUNT(*) FROM memory_signals WHERE data_json LIKE '%harbour%')",
            )
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };

    // Sealing into a protected Space (lock, protect, move in) removes the plain row; its signals and tags cascade.
    insert_memory(&pool, "sealed", Some("Harbour"), Some("Boats")).await;
    persist_analysis(&pool, "sealed", "m", analysis(), None).await.unwrap();
    assert!(written("sealed").await > 0);
    sqlx::query("DELETE FROM memories WHERE id = 'sealed'").execute(&pool).await.unwrap();
    assert_eq!(written("sealed").await, 0, "the description and tags leave with the memory");
    persist_analysis(&pool, "sealed", "m", analysis(), None).await.unwrap();
    assert_eq!(written("sealed").await, 0, "a late result is dropped");

    // While its files are held for sealing, nothing is written either.
    insert_memory(&pool, "sealing", Some("Harbour"), Some("see held-file")).await;
    sqlx::query("INSERT INTO attachments (id, content_hash, mime_type, byte_size, storage_relpath) VALUES ('held-file', 'held-file', 'image/png', 1, 'x')")
        .execute(&pool)
        .await
        .unwrap();
    let vault = "v".repeat(32);
    sqlx::query("INSERT INTO vault_spaces (space_id, descriptor, epoch) VALUES ($1, zeroblob(131), 1)")
        .bind(&vault)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO held_attachments (attachment_id, vault_space_id) VALUES ('held-file', $1)")
        .bind(&vault)
        .execute(&pool)
        .await
        .unwrap();
    persist_analysis(&pool, "sealing", "m", analysis(), None).await.unwrap();
    assert_eq!(written("sealing").await, 0);
}

#[tokio::test]
async fn the_last_sent_text_is_remembered() {
    let directory = tempfile::tempdir().unwrap();
    let pool = migrated_pool(&directory.path().join("db")).await;
    insert_memory(&pool, "note", None, Some("Buy milk")).await;
    let tag = |name: &str| crate::media::VlmTag {
        name: name.into(),
        category: "object".into(),
        confidence: 0.9,
    };
    persist_analysis(
        &pool,
        "note",
        "m",
        vlm_tagging::CloudAnalysis {
            tags: ["milk", "shopping", "list", "errand", "dairy"].map(tag).to_vec(),
            description: "A shopping list.".into(),
        },
        Some("abc".into()),
    )
    .await
    .unwrap();
    assert_eq!(last_fingerprint(&pool, "note").await.unwrap().as_deref(), Some("abc"));
}

#[tokio::test]
async fn a_file_another_device_analysed_is_not_sent_again() {
    let directory = tempfile::tempdir().unwrap();
    let pool = migrated_pool(&directory.path().join("db")).await;
    memory(&pool, "synced", "document", Some("application/pdf"), SINCE + 1).await;
    memory(&pool, "fresh", "document", Some("application/pdf"), SINCE + 1).await;
    memory(&pool, "stray", "file", Some("application/pdf"), SINCE + 1).await;
    sqlx::query("INSERT INTO memory_signals (id, memory_id, signal_type, producer, data_json) VALUES ('s', 'synced', 'vlm_tagging', 'openrouter:m', '{}')")
        .execute(&pool)
        .await
        .unwrap();
    enqueue(&pool, &settings(&[CloudKind::Pdfs], &["text"])).await.unwrap();
    assert_eq!(queued(&pool).await, ["fresh"], "a PDF must be a document memory");
}

#[test]
fn only_a_few_small_jpeg_frames_are_kept() {
    use base64::Engine;
    let jpeg = base64::engine::general_purpose::STANDARD.encode([0xFF, 0xD8, 0xFF, 0xE0]);
    let png = base64::engine::general_purpose::STANDARD.encode(b"\x89PNG");
    assert_eq!(decode_frames(&vec![jpeg.clone(); 6]).unwrap().len(), 6);
    assert!(take_frames("never-saved").is_none(), "frames live only in memory, per saved video");
    assert!(decode_frames(&[]).is_err());
    assert!(decode_frames(&vec![jpeg.clone(); MAX_FRAMES + 1]).is_err());
    assert!(decode_frames(&[png]).is_err(), "only JPEG stills");
    assert!(decode_frames(&["not base64!".into()]).is_err());
}

#[tokio::test]
async fn the_offer_sends_exactly_what_it_counted_and_stops_cleanly() {
    let directory = tempfile::tempdir().unwrap();
    let pool = migrated_pool(&directory.path().join("db")).await;
    let settings = settings(&[CloudKind::NotesLinks], &["text"]);
    crate::enrichment::queue::store_settings(&pool, &settings).await.unwrap();
    memory(&pool, "old-a", "note", None, OLD).await;
    memory(&pool, "old-b", "note", None, OLD).await;
    memory(&pool, "old-done", "note", None, OLD).await;
    memory(&pool, "old-trashed", "note", None, OLD).await;
    soft_delete(&pool, "old-trashed").await;
    memory(&pool, "old-failed", "note", None, OLD).await;
    sqlx::query("INSERT INTO enrichment_jobs (memory_id, job_type, status) VALUES ('old-failed', 'vlm_tagging', 'failed')")
        .execute(&pool)
        .await
        .unwrap();
    memory(&pool, "new", "note", None, SINCE + 1).await;
    sqlx::query("INSERT INTO memory_signals (id, memory_id, signal_type, producer, data_json) VALUES ('s', 'old-done', 'vlm_tagging', 'openrouter:m', '{}')")
        .execute(&pool)
        .await
        .unwrap();

    let offer = library_offer(&pool).await.unwrap();
    assert_eq!(offer, [LibraryKind { kind: CloudKind::NotesLinks, existing: 3, analysing: 0 }], "a failed one is offered again");
    enqueue(&pool, &settings).await.unwrap();
    assert_eq!(queued(&pool).await, ["new"], "nothing older is sent before the person accepts");

    assert_eq!(include_library(&pool, &[CloudKind::NotesLinks, CloudKind::Photos]).await.unwrap(), 3);
    assert_eq!(queued(&pool).await, ["new", "old-a", "old-b", "old-failed"], "exactly what was counted");
    memory(&pool, "old-synced-later", "note", None, OLD).await;
    enqueue(&pool, &settings).await.unwrap();
    assert!(!queued(&pool).await.contains(&"old-synced-later".to_string()), "needs a new offer");
    assert_eq!(
        library_offer(&pool).await.unwrap(),
        [LibraryKind { kind: CloudKind::NotesLinks, existing: 1, analysing: 3 }]
    );

    sqlx::query("UPDATE enrichment_jobs SET status = 'completed' WHERE memory_id = 'old-a'")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE enrichment_jobs SET status = 'running' WHERE memory_id = 'old-b'")
        .execute(&pool)
        .await
        .unwrap();
    stop_library(&pool, &CloudKind::ALL).await.unwrap();
    assert_eq!(queued(&pool).await, ["new"], "new memories carry on");
    let statuses: Vec<(String, String)> = sqlx::query_as(
        "SELECT memory_id, status FROM enrichment_jobs WHERE memory_id LIKE 'old-%' ORDER BY memory_id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let statuses: Vec<_> = statuses.into_iter().filter(|(id, status)| id != "old-failed" || status != "failed").collect();
    assert_eq!(
        statuses,
        [("old-a".into(), "completed".into()), ("old-b".into(), "cancelled".into()), ("old-failed".into(), "cancelled".into())],
        "analysed memories keep their results; the one in flight is never retried"
    );
}

#[test]
fn the_terms_of_an_accepted_offer_cover_models_ocr_and_data_policy() {
    let base = settings(&[CloudKind::Photos], &["image", "text"]).cloud_ai;
    let mut ocr = base.clone();
    ocr.pdf_ocr = true;
    let mut allow = base.clone();
    allow.allow_data_collection = true;
    let mut other_model = base.clone();
    other_model.photos.model = Some(CloudModel { id: "paid/model".into(), inputs: vec!["image".into()], json_schema: true });
    assert_eq!(changed_terms(&base, &ocr), [CloudKind::Pdfs]);
    assert_eq!(changed_terms(&base, &allow), CloudKind::ALL);
    assert_eq!(changed_terms(&base, &other_model), [CloudKind::Photos]);
    let mut notes_on = base.clone();
    notes_on.notes_links.enabled = true;
    notes_on.notes_links.since = Some(SINCE);
    assert_eq!(
        changed_terms(&base, &notes_on),
        [CloudKind::NotesLinks],
        "switching another row on leaves a photo run alone"
    );
    assert!(changed_terms(&base, &base.clone()).is_empty());
}
