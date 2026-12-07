use std::sync::atomic::{AtomicUsize, Ordering};

use sha2::{Digest, Sha256};

use super::lab::{memory_in, Lab};
use crate::aggregate::{FileRecord, SignalRecord, TagOrigin, TagRecord};
use crate::commands::spaces::protect::tests::fixture::s;
use crate::links::capture::{CaptureCancellation, CaptureRequest, CaptureTarget};
use crate::links::model::{LinkDetails, ScreenshotReference, ScreenshotRole};
use crate::vault_session::{Session, SessionError};
use crate::vault_write::save::{write_and_advance_checked, Change};
use crate::vault_write::{
    apply_link_capture, save_memory, LinkCaptureReplacement, MemoryDraft, Original, PortableFile,
};

const URL: &str = "https://protected.example.invalid/capture";

async fn lab() -> Lab {
    Lab::protected_after(&[format!(
        "UPDATE memories SET source_url = '{URL}', payload_json = NULL WHERE type = 'link'"
    )])
    .await
}

fn request(lab: &Lab, session: &Session) -> CaptureRequest {
    CaptureRequest {
        job_id: uuid::Uuid::new_v4().to_string(),
        target: CaptureTarget::Protected {
            space_id: lab.vault_id.clone(),
            memory_id: lab.memory_id("link"),
            session_epoch: session.epoch.0,
        },
        url: URL.into(),
        fetch_generation: uuid::Uuid::new_v4().to_string(),
        capture_generation: uuid::Uuid::new_v4().to_string(),
    }
}

fn screenshot(role: ScreenshotRole) -> (PortableFile, ScreenshotReference) {
    let (width, height) = role.css_size();
    let image = image::RgbImage::from_pixel(width, height, image::Rgb([7, 29, 53]));
    let mut bytes = Vec::new();
    image
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::WebP,
        )
        .unwrap();
    let hash = hex::encode(Sha256::digest(&bytes));
    let file = PortableFile {
        record: FileRecord {
            content_hash: hash.clone(),
            mime_type: "image/webp".into(),
            byte_size: bytes.len() as i64,
            width: Some(width as i64),
            height: Some(height as i64),
            original_name: Some("Protected page screenshot".into()),
            created_at: 100,
            thumbnail: None,
        },
        original: Original::bytes(bytes),
        thumbnail: None,
    };
    (
        file,
        ScreenshotReference {
            role,
            content_hash: hash,
            width,
            height,
        },
    )
}

fn replacement() -> LinkCaptureReplacement {
    let mut details = LinkDetails {
        title: Some(s("protected-page-title")),
        readable_text: s("protected-page-readable"),
        fetched_at: Some(100),
        captured_at: Some(101),
        ..LinkDetails::default()
    };
    let mut files = Vec::new();
    for role in ScreenshotRole::ALL {
        let (file, reference) = screenshot(role);
        files.push(file);
        details.screenshots.push(reference);
    }
    let signal = SignalRecord { id: uuid::Uuid::new_v4().simple().to_string(), signal_type: "ocr".into(), producer: "local:link:ocr:phone".into(), confidence: Some(0.9), data_json: serde_json::json!({"text":s("protected-page-ocr"),"linkRole":"phone","contentHash":details.screenshots[0].content_hash}).to_string(), version: Some("test-native".into()), created_at: 102, colors: Vec::new() };
    let tag = TagRecord {
        tag_key: "website".into(),
        tag_name: Some("website".into()),
        added_by: TagOrigin::Auto,
        explicit: false,
        confidence: Some(0.85),
        source: Some(crate::media::tags::TAG_SOURCE.into()),
    };
    let tags = SignalRecord {
        id: uuid::Uuid::new_v4().simple().to_string(), signal_type: "tag_synthesis".into(),
        producer: crate::media::embeddings::EMBEDDING_MODEL_KEY.into(), confidence: None,
        data_json: serde_json::json!({"tags":[{"name":"website","confidence":0.85}],"model":crate::media::embeddings::EMBEDDING_MODEL_KEY}).to_string(),
        version: Some("test-native".into()), created_at: 102, colors: Vec::new(),
    };
    LinkCaptureReplacement {
        content: crate::vault_write::LinkCaptureContent::Screenshots,
        analysis_baseline: None,
        details,
        files,
        signals: vec![signal, tags],
        automatic_tags: vec![tag],
    }
}

#[tokio::test]
async fn link_details_pixels_and_analysis_are_sealed_and_survive_reopen() {
    let lab = lab().await;
    let session = lab.unlock().await;
    let request = request(&lab, &session);
    let plain = lab.world.count("SELECT COUNT(*) FROM memories").await;
    let before = lab.blob_count().await;
    let capture = replacement();
    let expected = capture.details.clone();
    apply_link_capture(
        &lab.ctx(),
        &lab.sessions,
        &request,
        &LinkDetails::default(),
        capture,
        &CaptureCancellation::default(),
    )
    .await
    .unwrap();
    assert_eq!(lab.blob_count().await, before + 1);
    assert_eq!(
        lab.world.count("SELECT COUNT(*) FROM memories").await,
        plain
    );
    assert_eq!(
        lab.world
            .count("SELECT COUNT(*) FROM link_capture_jobs")
            .await,
        0
    );
    assert!(lab.world.sentinel_hits().is_empty());
    let reopened = lab.reopened().await;
    let memory = reopened.projection.get(&lab.memory_id("link")).unwrap();
    let details: LinkDetails =
        serde_json::from_str(memory.aggregate.memory.payload_json.as_deref().unwrap()).unwrap();
    assert_eq!(details, expected);
    assert_eq!(details.screenshots.len(), 2);
    for term in [
        s("protected-page-title"),
        s("protected-page-readable"),
        s("protected-page-ocr"),
    ] {
        assert!(
            reopened
                .projection
                .search(&format!("\"{term}\""))
                .iter()
                .any(|(projected, _)| projected.aggregate.memory.id == lab.memory_id("link")),
            "{term}"
        );
    }
    assert!(memory
        .aggregate
        .signals
        .iter()
        .any(|signal| signal.data_json.contains(&s("protected-page-ocr"))));
    assert!(memory
        .aggregate
        .tags
        .iter()
        .any(|tag| tag.tag_key == "website" && tag.added_by == TagOrigin::Auto));
    assert!(lab.world.sentinel_hits().is_empty());
}

#[tokio::test]
async fn unrelated_user_edits_and_unknown_payload_fields_survive_capture() {
    let lab = lab().await;
    let session = lab.unlock().await;
    let request = request(&lab, &session);
    let mut aggregate = memory_in(&session, &lab.memory_id("link"));
    aggregate.memory.title = Some(s("user-edited-link-title"));
    let mut extra = LinkDetails::default();
    extra.extra.insert("futurePeerField".into(), "keep".into());
    aggregate.memory.payload_json = Some(serde_json::to_string(&extra).unwrap());
    save_memory(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        Some(session.epoch),
        MemoryDraft {
            aggregate,
            new_files: Vec::new(),
            tag_spellings: Vec::new(),
        },
    )
    .await
    .unwrap();
    apply_link_capture(
        &lab.ctx(),
        &lab.sessions,
        &request,
        &LinkDetails::default(),
        replacement(),
        &CaptureCancellation::default(),
    )
    .await
    .unwrap();
    let current = lab.current();
    let memory = current.projection.get(&lab.memory_id("link")).unwrap();
    assert_eq!(
        memory.aggregate.memory.title.as_deref(),
        Some(s("user-edited-link-title").as_str())
    );
    let details: LinkDetails =
        serde_json::from_str(memory.aggregate.memory.payload_json.as_deref().unwrap()).unwrap();
    assert_eq!(
        details
            .extra
            .get("futurePeerField")
            .and_then(serde_json::Value::as_str),
        Some("keep")
    );
}

#[tokio::test]
async fn newer_link_results_are_not_overwritten_by_an_older_manual_capture() {
    let lab = lab().await;
    let session = lab.unlock().await;
    let request = request(&lab, &session);
    let mut aggregate = memory_in(&session, &lab.memory_id("link"));
    aggregate.memory.payload_json = Some(
        serde_json::to_string(&LinkDetails {
            readable_text: s("newer-peer-page"),
            ..LinkDetails::default()
        })
        .unwrap(),
    );
    save_memory(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        Some(session.epoch),
        MemoryDraft {
            aggregate,
            new_files: Vec::new(),
            tag_spellings: Vec::new(),
        },
    )
    .await
    .unwrap();
    let before = lab.blob_count().await;
    let result = apply_link_capture(
        &lab.ctx(),
        &lab.sessions,
        &request,
        &LinkDetails::default(),
        replacement(),
        &CaptureCancellation::default(),
    )
    .await;
    assert!(matches!(result, Err(SessionError::Invalid(_))));
    assert_eq!(lab.blob_count().await, before);
}

#[tokio::test]
async fn relock_and_cancelled_capture_never_add_a_sealed_version() {
    let lab = lab().await;
    let session = lab.unlock().await;
    let request = request(&lab, &session);
    let before = lab.blob_count().await;
    let cancellation = CaptureCancellation::default();
    cancellation.cancel();
    assert!(apply_link_capture(
        &lab.ctx(),
        &lab.sessions,
        &request,
        &LinkDetails::default(),
        replacement(),
        &cancellation
    )
    .await
    .is_err());
    lab.sessions.release_all();
    assert!(apply_link_capture(
        &lab.ctx(),
        &lab.sessions,
        &request,
        &LinkDetails::default(),
        replacement(),
        &CaptureCancellation::default()
    )
    .await
    .is_err());
    assert_eq!(lab.blob_count().await, before);
    assert!(lab.world.sentinel_hits().is_empty());
}

#[tokio::test]
async fn relock_after_storing_ciphertext_rolls_back_before_the_commit() {
    let lab = lab().await;
    let session = lab.unlock().await;
    let prepared = super::lab::empty_prepared_with_blob(&lab, &session).await;
    let before = lab.blob_count().await;
    let checks = AtomicUsize::new(0);
    let result = write_and_advance_checked(
        &lab.ctx(),
        &lab.sessions,
        &session,
        prepared,
        |_| Change::memories(Vec::new(), Vec::new()),
        || {
            if checks.fetch_add(1, Ordering::SeqCst) == 1 {
                lab.sessions.release_all();
            }
            session.ensure_open()
        },
    )
    .await;
    assert!(matches!(result, Err(SessionError::Stale)));
    assert_eq!(checks.load(Ordering::SeqCst), 2);
    assert_eq!(lab.blob_count().await, before);
}

#[tokio::test]
async fn removed_automatic_tags_are_not_restored_by_capture() {
    let lab = lab().await;
    let session = lab.unlock().await;
    let request = request(&lab, &session);
    let mut aggregate = memory_in(&session, &lab.memory_id("link"));
    aggregate
        .removed_tags
        .push(crate::aggregate::RemovedTagRecord {
            tag_key: "website".into(),
            removed_at: 100,
        });
    save_memory(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        Some(session.epoch),
        MemoryDraft {
            aggregate,
            new_files: Vec::new(),
            tag_spellings: Vec::new(),
        },
    )
    .await
    .unwrap();
    apply_link_capture(
        &lab.ctx(),
        &lab.sessions,
        &request,
        &LinkDetails::default(),
        replacement(),
        &CaptureCancellation::default(),
    )
    .await
    .unwrap();
    let current = lab.current();
    let memory = current.projection.get(&lab.memory_id("link")).unwrap();
    assert!(!memory
        .aggregate
        .tags
        .iter()
        .any(|tag| tag.tag_key == "website"));
    let signal = memory
        .aggregate
        .signals
        .iter()
        .find(|signal| signal.signal_type == "tag_synthesis")
        .unwrap();
    let data: serde_json::Value = serde_json::from_str(&signal.data_json).unwrap();
    assert_eq!(data["tags"], serde_json::json!([]));
    assert!(memory
        .aggregate
        .removed_tags
        .iter()
        .any(|tag| tag.tag_key == "website"));
}

#[tokio::test]
async fn unchanged_pixels_reuse_objects_and_keep_user_file_metadata() {
    let lab = lab().await;
    let session = lab.unlock().await;
    let request = request(&lab, &session);
    let capture = replacement();
    let expected = capture.details.clone();
    apply_link_capture(
        &lab.ctx(),
        &lab.sessions,
        &request,
        &LinkDetails::default(),
        capture,
        &CaptureCancellation::default(),
    )
    .await
    .unwrap();
    let first = lab.current();
    let memory = first.projection.get(&lab.memory_id("link")).unwrap();
    let hashes = memory
        .lineage
        .object_refs
        .iter()
        .map(|reference| reference.object_id.to_hex())
        .collect::<std::collections::BTreeSet<_>>();
    let mut aggregate = memory.aggregate.clone();
    let hash = expected.screenshots[0].content_hash.clone();
    aggregate
        .files
        .iter_mut()
        .find(|file| file.content_hash == hash)
        .unwrap()
        .original_name = Some(s("user-file-name"));
    save_memory(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        Some(session.epoch),
        MemoryDraft {
            aggregate,
            new_files: Vec::new(),
            tag_spellings: Vec::new(),
        },
    )
    .await
    .unwrap();
    apply_link_capture(
        &lab.ctx(),
        &lab.sessions,
        &request,
        &expected,
        replacement(),
        &CaptureCancellation::default(),
    )
    .await
    .unwrap();
    let current = lab.current();
    let memory = current.projection.get(&lab.memory_id("link")).unwrap();
    let after = memory
        .lineage
        .object_refs
        .iter()
        .map(|reference| reference.object_id.to_hex())
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(after, hashes);
    assert_eq!(
        memory
            .aggregate
            .files
            .iter()
            .find(|file| file.content_hash == hash)
            .unwrap()
            .original_name
            .as_deref(),
        Some(s("user-file-name").as_str())
    );
    let originals = memory
        .lineage
        .object_refs
        .iter()
        .filter(|reference| reference.role == crate::vault::ObjectRole::Original)
        .map(|reference| &reference.content_hash)
        .collect::<Vec<_>>();
    assert_eq!(
        originals.len(),
        originals
            .iter()
            .copied()
            .collect::<std::collections::BTreeSet<_>>()
            .len()
    );
}

#[tokio::test]
async fn a_cancelled_sealed_pair_discards_its_staged_ciphertext() {
    let lab = lab().await;
    let session = lab.unlock().await;
    let existing = session.projection.get(&lab.memory_id("link")).unwrap();
    let draft = super::super::link_capture::replacement_draft(
        existing,
        URL,
        &LinkDetails::default(),
        replacement(),
    )
    .unwrap();
    let draft =
        super::super::save::editable_draft(&lab.vault_id, &session, Some(existing), draft).unwrap();
    let sealed = super::super::seal::seal_version(
        &lab.ctx(),
        &session.key(),
        draft,
        Some(&existing.lineage),
    )
    .await
    .unwrap();
    assert!(!sealed.prepared.objects.is_empty());
    let paths = sealed
        .prepared
        .objects
        .iter()
        .map(|object| {
            let header = crate::vault::inspect_object_header(&object.header).unwrap();
            crate::vault_files::staged_path(&lab.world.dirs.attachments, &header.object_id.to_hex())
                .unwrap()
        })
        .collect::<Vec<_>>();
    assert!(paths.iter().all(|path| path.is_file()));
    let before = lab.blob_count().await;
    let cancellation = CaptureCancellation::default();
    cancellation.cancel();
    let result = write_and_advance_checked(
        &lab.ctx(),
        &lab.sessions,
        &session,
        sealed.prepared,
        |media| {
            media.extend(sealed.media);
            Change::memories(vec![sealed.projected], Vec::new())
        },
        || {
            if cancellation.is_cancelled() {
                Err(SessionError::Stale)
            } else {
                Ok(())
            }
        },
    )
    .await;
    assert!(matches!(result, Err(SessionError::Stale)));
    assert_eq!(lab.blob_count().await, before);
    assert!(paths.iter().all(|path| !path.exists()));
    assert!(lab.world.sentinel_hits().is_empty());
}

fn details_replacement() -> LinkCaptureReplacement {
    let mut replacement = replacement();
    replacement.content = crate::vault_write::LinkCaptureContent::Details;
    replacement.details.title = Some(s("refreshed-page-title"));
    replacement.details.readable_text = s("refreshed-page-readable");
    replacement.details.fetched_at = Some(200);
    replacement.details.captured_at = None;
    replacement.details.screenshots.clear();
    let file = replacement.files.remove(0);
    replacement.details.main_image = Some(crate::links::model::LinkImage {
        content_hash: file.record.content_hash.clone(),
        source_url: Some("https://protected.example.invalid/main.webp".into()),
    });
    replacement.files = vec![file];
    replacement.signals.clear();
    replacement.automatic_tags.clear();
    replacement
}

#[tokio::test]
async fn details_refresh_keeps_peer_screenshots_timestamp_ocr_and_unavailable_analysis() {
    let lab = lab().await;
    let session = lab.unlock().await;
    let request = request(&lab, &session);
    let old = replacement();
    let baseline = old.details.clone();
    apply_link_capture(
        &lab.ctx(),
        &lab.sessions,
        &request,
        &LinkDetails::default(),
        old,
        &CaptureCancellation::default(),
    )
    .await
    .unwrap();
    let prior = memory_in(&lab.current(), &lab.memory_id("link"));
    let refresh = details_replacement();
    let title = refresh.details.title.clone();
    apply_link_capture(
        &lab.ctx(),
        &lab.sessions,
        &request,
        &baseline,
        refresh,
        &CaptureCancellation::default(),
    )
    .await
    .unwrap();
    let reopened = lab.reopened().await;
    let current = memory_in(&reopened, &lab.memory_id("link"));
    let details: LinkDetails =
        serde_json::from_str(current.memory.payload_json.as_deref().unwrap()).unwrap();
    assert_eq!(details.title, title);
    assert_eq!(details.fetched_at, Some(200));
    assert_eq!(details.captured_at, baseline.captured_at);
    assert_eq!(details.screenshots, baseline.screenshots);
    assert_eq!(current.signals, prior.signals);
    assert_eq!(current.tags, prior.tags);
    for screenshot in &details.screenshots {
        assert!(current
            .files
            .iter()
            .any(|file| file.content_hash == screenshot.content_hash));
        assert!(current
            .attachments
            .iter()
            .any(|file| file.content_hash == screenshot.content_hash));
    }
    assert_eq!(
        lab.world
            .count("SELECT COUNT(*) FROM link_capture_jobs")
            .await,
        0
    );
    assert!(lab.world.sentinel_hits().is_empty());
}

#[tokio::test]
async fn details_producer_cannot_supply_screenshots_or_a_capture_timestamp() {
    let lab = lab().await;
    let session = lab.unlock().await;
    let request = request(&lab, &session);
    let before = lab.blob_count().await;
    for with_pair in [false, true] {
        let mut replacement = details_replacement();
        if with_pair {
            replacement.details.screenshots =
                super::link_capture_cases::replacement().details.screenshots;
        } else {
            replacement.details.captured_at = Some(999);
        }
        assert!(apply_link_capture(
            &lab.ctx(),
            &lab.sessions,
            &request,
            &LinkDetails::default(),
            replacement,
            &CaptureCancellation::default()
        )
        .await
        .is_err());
        assert_eq!(lab.blob_count().await, before);
    }
    assert!(lab.world.sentinel_hits().is_empty());
}

#[tokio::test]
async fn an_unobserved_peer_head_prevents_details_commit_inside_the_sql_transaction() {
    let lab = lab().await;
    let session = lab.unlock().await;
    let request = request(&lab, &session);
    let id = lab.memory_id("link");
    let existing = session.projection.get(&id).unwrap();
    let mut aggregate = existing.aggregate.clone();
    aggregate.memory.title = Some(s("peer-edited-title"));
    let draft = super::super::save::editable_draft(
        &lab.vault_id,
        &session,
        Some(existing),
        MemoryDraft {
            aggregate,
            new_files: Vec::new(),
            tag_spellings: Vec::new(),
        },
    )
    .unwrap();
    let sealed = super::super::seal::seal_version(
        &lab.ctx(),
        &session.key(),
        draft,
        Some(&existing.lineage),
    )
    .await
    .unwrap();
    let mut conn = lab.world.pool.acquire().await.unwrap();
    crate::vault::put_blob(&mut conn, &sealed.prepared.blobs[0])
        .await
        .unwrap();
    drop(conn);
    let before = lab.blob_count().await;
    assert!(apply_link_capture(
        &lab.ctx(),
        &lab.sessions,
        &request,
        &LinkDetails::default(),
        details_replacement(),
        &CaptureCancellation::default()
    )
    .await
    .is_err());
    assert_eq!(lab.blob_count().await, before);
    let reopened = lab.reopened().await;
    let current = memory_in(&reopened, &id);
    assert_eq!(current.memory.title, Some(s("peer-edited-title")));
    let details: LinkDetails = current
        .memory
        .payload_json
        .as_deref()
        .map(serde_json::from_str)
        .transpose()
        .unwrap()
        .unwrap_or_default();
    assert_eq!(details, LinkDetails::default());
    assert!(lab.world.sentinel_hits().is_empty());
}

#[tokio::test]
async fn an_edited_address_refuses_the_old_details_and_preserves_the_new_source() {
    let lab = lab().await;
    let session = lab.unlock().await;
    let request = request(&lab, &session);
    let id = lab.memory_id("link");
    let mut aggregate = memory_in(&session, &id);
    aggregate.memory.source_url = Some("https://protected.example.invalid/edited".into());
    save_memory(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        Some(session.epoch),
        MemoryDraft {
            aggregate,
            new_files: Vec::new(),
            tag_spellings: Vec::new(),
        },
    )
    .await
    .unwrap();
    let before = lab.blob_count().await;
    assert!(apply_link_capture(
        &lab.ctx(),
        &lab.sessions,
        &request,
        &LinkDetails::default(),
        details_replacement(),
        &CaptureCancellation::default()
    )
    .await
    .is_err());
    assert_eq!(lab.blob_count().await, before);
    let reopened = lab.reopened().await;
    assert_eq!(
        memory_in(&reopened, &id).memory.source_url.as_deref(),
        Some("https://protected.example.invalid/edited")
    );
    assert!(lab.world.sentinel_hits().is_empty());
}

#[tokio::test]
async fn a_plain_edit_then_details_refresh_keeps_the_new_title_and_discards_stale_tags() {
    let lab = lab().await;
    let session = lab.unlock().await;
    let request = request(&lab, &session);
    let id = lab.memory_id("link");
    let original = memory_in(&session, &id);
    let mut refresh = details_replacement();
    refresh.analysis_baseline = Some(crate::vault_write::link_analysis_fingerprint(&original));
    let new_analysis = replacement();
    refresh.signals = new_analysis
        .signals
        .into_iter()
        .filter(|signal| signal.signal_type == "tag_synthesis")
        .collect();
    refresh.automatic_tags = new_analysis.automatic_tags;
    let mut edited = original;
    edited.memory.title = Some(s("edited-while-fetching"));
    save_memory(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        Some(session.epoch),
        MemoryDraft {
            aggregate: edited,
            new_files: Vec::new(),
            tag_spellings: Vec::new(),
        },
    )
    .await
    .unwrap();
    let before = lab.blob_count().await;
    apply_link_capture(
        &lab.ctx(),
        &lab.sessions,
        &request,
        &LinkDetails::default(),
        refresh,
        &CaptureCancellation::default(),
    )
    .await
    .unwrap();
    assert_eq!(lab.blob_count().await, before + 1);
    let current = memory_in(&lab.current(), &id);
    assert_eq!(current.memory.title, Some(s("edited-while-fetching")));
    assert!(current.signals.is_empty());
    assert!(!current
        .tags
        .iter()
        .any(|tag| tag.source.as_deref() == Some(crate::media::tags::TAG_SOURCE)));
    assert!(lab.world.sentinel_hits().is_empty());
}

#[tokio::test]
async fn an_unlocked_receive_refresh_replaces_blob_receipts_and_allows_details() {
    let lab = lab().await;
    let session = lab.unlock().await;
    let request = request(&lab, &session);
    let id = lab.memory_id("link");
    let existing = session.projection.get(&id).unwrap();
    let mut aggregate = existing.aggregate.clone();
    aggregate.memory.title = Some(s("received-before-refresh"));
    let draft = super::super::save::editable_draft(
        &lab.vault_id,
        &session,
        Some(existing),
        MemoryDraft {
            aggregate,
            new_files: Vec::new(),
            tag_spellings: Vec::new(),
        },
    )
    .unwrap();
    let sealed = super::super::seal::seal_version(
        &lab.ctx(),
        &session.key(),
        draft,
        Some(&existing.lineage),
    )
    .await
    .unwrap();
    let mut conn = lab.world.pool.acquire().await.unwrap();
    crate::vault::put_blob(&mut conn, &sealed.prepared.blobs[0])
        .await
        .unwrap();
    drop(conn);
    crate::vault_conflicts::refresh_unlocked(&lab.world.pool, &lab.device, &lab.sessions)
        .await
        .unwrap();
    assert_eq!(lab.current().epoch, session.epoch);
    apply_link_capture(
        &lab.ctx(),
        &lab.sessions,
        &request,
        &LinkDetails::default(),
        details_replacement(),
        &CaptureCancellation::default(),
    )
    .await
    .unwrap();
    assert_eq!(
        memory_in(&lab.current(), &id).memory.title,
        Some(s("received-before-refresh"))
    );
    assert!(lab.world.sentinel_hits().is_empty());
}

#[tokio::test]
async fn an_unknown_conflict_id_refuses_commit_without_opening_conflict_content() {
    let lab = lab().await;
    let session = lab.unlock().await;
    let request = request(&lab, &session);
    sqlx::query(
        "INSERT INTO vault_conflicts(conflict_id,space_id,padded_len,bytes) VALUES($1,$2,4096,$3)",
    )
    .bind(uuid::Uuid::new_v4().simple().to_string())
    .bind(&lab.vault_id)
    .bind(vec![0u8; 4096])
    .execute(&lab.world.pool)
    .await
    .unwrap();
    let before = lab.blob_count().await;
    assert!(apply_link_capture(
        &lab.ctx(),
        &lab.sessions,
        &request,
        &LinkDetails::default(),
        details_replacement(),
        &CaptureCancellation::default()
    )
    .await
    .is_err());
    assert_eq!(lab.blob_count().await, before);
    assert!(lab.world.sentinel_hits().is_empty());
}

#[tokio::test]
async fn unreadable_loaded_blobs_do_not_permanently_block_a_details_refresh() {
    let lab = lab().await;
    let session = lab.unlock().await;
    let id = lab.memory_id("link");
    let existing = session.projection.get(&id).unwrap();
    let draft = super::super::save::editable_draft(
        &lab.vault_id,
        &session,
        Some(existing),
        MemoryDraft {
            aggregate: existing.aggregate.clone(),
            new_files: Vec::new(),
            tag_spellings: Vec::new(),
        },
    )
    .unwrap();
    let sealed = super::super::seal::seal_version(
        &lab.ctx(),
        &session.key(),
        draft,
        Some(&existing.lineage),
    )
    .await
    .unwrap();
    let mut bytes = sealed.prepared.blobs[0].clone();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    let mut conn = lab.world.pool.acquire().await.unwrap();
    crate::vault::put_blob(&mut conn, &bytes).await.unwrap();
    drop(conn);
    let reopened = lab.reopened().await;
    assert_eq!(reopened.projection.unreadable_blobs, 1);
    let request = request(&lab, &reopened);
    apply_link_capture(
        &lab.ctx(),
        &lab.sessions,
        &request,
        &LinkDetails::default(),
        details_replacement(),
        &CaptureCancellation::default(),
    )
    .await
    .unwrap();
    assert!(lab.world.sentinel_hits().is_empty());
}

#[tokio::test]
async fn details_refresh_retains_a_peer_partial_pair_without_pair_validation() {
    let lab = lab().await;
    let session = lab.unlock().await;
    let id = lab.memory_id("link");
    let request = request(&lab, &session);
    let mut old = replacement();
    old.details.screenshots.truncate(1);
    old.files.truncate(1);
    let expected = old.details.clone();
    let mut aggregate = memory_in(&session, &id);
    aggregate.memory.payload_json = Some(serde_json::to_string(&expected).unwrap());
    aggregate
        .files
        .extend(old.files.iter().map(|file| file.record.clone()));
    aggregate
        .attachments
        .push(crate::aggregate::AttachmentRecord {
            content_hash: old.files[0].record.content_hash.clone(),
            position: Some(0),
            created_at: 1,
        });
    save_memory(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        Some(session.epoch),
        MemoryDraft {
            aggregate,
            new_files: old.files,
            tag_spellings: Vec::new(),
        },
    )
    .await
    .unwrap();
    apply_link_capture(
        &lab.ctx(),
        &lab.sessions,
        &request,
        &expected,
        details_replacement(),
        &CaptureCancellation::default(),
    )
    .await
    .unwrap();
    let current = memory_in(&lab.current(), &id);
    let details: LinkDetails =
        serde_json::from_str(current.memory.payload_json.as_deref().unwrap()).unwrap();
    assert_eq!(details.screenshots, expected.screenshots);
    assert_eq!(details.captured_at, expected.captured_at);
    assert_eq!(details.title, Some(s("refreshed-page-title")));
    assert!(lab.world.sentinel_hits().is_empty());
}

#[tokio::test]
async fn restoring_a_trashed_link_advances_receipts_before_fetching_details() {
    let lab = lab().await;
    let session = lab.unlock().await;
    let id = lab.memory_id("link");
    crate::vault_write::trash_memories(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        Some(session.epoch),
        &[id.clone()],
    )
    .await
    .unwrap();
    crate::vault_write::restore_memories(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        Some(session.epoch),
        &[id.clone()],
    )
    .await
    .unwrap();
    let request = request(&lab, &lab.current());
    apply_link_capture(
        &lab.ctx(),
        &lab.sessions,
        &request,
        &LinkDetails::default(),
        details_replacement(),
        &CaptureCancellation::default(),
    )
    .await
    .unwrap();
    assert!(lab.world.sentinel_hits().is_empty());
}

#[tokio::test]
async fn a_new_address_forgets_the_old_page_details_and_their_screenshots() {
    let lab = lab().await;
    let session = lab.unlock().await;
    let request = request(&lab, &session);
    let capture = replacement();
    let screenshot_hashes: Vec<String> = capture
        .details
        .screenshots
        .iter()
        .map(|shot| shot.content_hash.clone())
        .collect();
    apply_link_capture(
        &lab.ctx(),
        &lab.sessions,
        &request,
        &LinkDetails::default(),
        capture,
        &CaptureCancellation::default(),
    )
    .await
    .unwrap();
    let shown = lab.current();
    let screenshot_media: Vec<String> = screenshot_hashes
        .iter()
        .map(|hash| shown.projection.get(&lab.memory_id("link")).unwrap().media_ids[hash].clone())
        .collect();
    let other_media: Vec<String> = shown
        .projection
        .list()
        .filter(|memory| memory.aggregate.memory.id != lab.memory_id("link"))
        .flat_map(|memory| memory.media_ids.values().cloned())
        .collect();
    let mut retitled = memory_in(&lab.current(), &lab.memory_id("link"));
    retitled.memory.title = Some(s("same-address-new-title"));
    save_link(&lab, retitled).await;
    let kept = memory_in(&lab.current(), &lab.memory_id("link"));
    let kept_details: LinkDetails =
        serde_json::from_str(kept.memory.payload_json.as_deref().unwrap()).unwrap();
    assert_eq!(kept_details.screenshots.len(), 2);

    let mut moved = kept;
    moved.memory.source_url = Some("https://protected.example.invalid/elsewhere".into());
    save_link(&lab, moved).await;
    let after = memory_in(&lab.current(), &lab.memory_id("link"));
    let details: LinkDetails =
        serde_json::from_str(after.memory.payload_json.as_deref().unwrap()).unwrap();
    assert_eq!(details, LinkDetails::default());
    for hash in &screenshot_hashes {
        assert!(!after.files.iter().any(|file| &file.content_hash == hash));
        assert!(!after.attachments.iter().any(|file| &file.content_hash == hash));
    }
    assert_eq!(
        after.memory.title.as_deref(),
        Some(s("same-address-new-title").as_str())
    );
    let reopened_view = lab.current();
    for media_id in &screenshot_media {
        assert!(reopened_view.media_entry(media_id).is_err());
    }
    for media_id in &other_media {
        assert!(reopened_view.media_entry(media_id).is_ok());
    }
}

async fn save_link(lab: &Lab, aggregate: crate::aggregate::MemoryAggregateV1) {
    save_memory(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        None,
        MemoryDraft {
            aggregate,
            new_files: Vec::new(),
            tag_spellings: Vec::new(),
        },
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn a_patched_address_is_checked_and_forgets_the_old_page_details() {
    let lab = lab().await;
    let session = lab.unlock().await;
    let request = request(&lab, &session);
    apply_link_capture(
        &lab.ctx(),
        &lab.sessions,
        &request,
        &LinkDetails::default(),
        replacement(),
        &CaptureCancellation::default(),
    )
    .await
    .unwrap();
    assert!(patch_address(&lab, "not a url").await.is_err());
    patch_address(&lab, "https://protected.example.invalid/moved")
        .await
        .unwrap();

    let after = memory_in(&lab.current(), &lab.memory_id("link"));
    assert_eq!(
        after.memory.source_url.as_deref(),
        Some("https://protected.example.invalid/moved")
    );
    let details: LinkDetails =
        serde_json::from_str(after.memory.payload_json.as_deref().unwrap()).unwrap();
    assert_eq!(details, LinkDetails::default());
    assert!(after.files.is_empty());
}

async fn patch_address(
    lab: &Lab,
    url: &str,
) -> crate::vault_session::SessionResult<crate::vault_write::WriteOutcome> {
    crate::vault_write::patch_memory(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        None,
        &lab.memory_id("link"),
        crate::vault_write::MemoryPatch {
            source_url: Some(url.to_string()),
            ..crate::vault_write::MemoryPatch::default()
        },
        Vec::new(),
        None,
    )
    .await
}
