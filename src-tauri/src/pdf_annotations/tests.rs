use super::*;
use crate::commands::pdf_annotations::{load_layer, save_plain_layer, PdfAnnotationTarget};
use crate::storage_paths::attachment_relpath;
use crate::sync::exchange::tests::fixture::{pull_between, Peer};
use crate::vault_session::Sessions;
use std::path::Path;

pub(crate) const PDF_ORIGINAL: &[u8] = b"%PDF-1.7\nimmutable original fixture\n%%EOF\n";

pub(crate) fn layer(label: &str) -> PdfAnnotationLayer {
    PdfAnnotationLayer {
        format: 1,
        pdf_delta_base64: STANDARD.encode(b"\nPDF incremental annotation fixture"),
        shapes: vec![PdfShape {
            id: label.to_string(),
            page: 1,
            kind: ShapeKind::Rectangle,
            x0: 0.1,
            y0: 0.2,
            x1: 0.4,
            y1: 0.6,
            color: "#abcdef".to_string(),
            opacity: 0.4,
            stroke_color: None,
            stroke_width: None,
            filled: None,
            head_size: None,
            head_height: None,
        }],
    }
}

pub(crate) async fn seed_pdf(pool: &sqlx::SqlitePool, dir: &Path, memory_id: &str) -> String {
    let content_hash = hash(PDF_ORIGINAL);
    let relpath = attachment_relpath(&content_hash, "application/pdf");
    let path = dir.join(&relpath);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, PDF_ORIGINAL).unwrap();
    sqlx::query("INSERT INTO memories (id, type, title) VALUES ($1, 'document', 'PDF fixture')")
        .bind(memory_id)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT OR IGNORE INTO attachments (id, content_hash, mime_type, byte_size, storage_relpath) VALUES ('pdf-original', $1, 'application/pdf', $2, $3)")
        .bind(&content_hash).bind(PDF_ORIGINAL.len() as i64).bind(&relpath).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO memory_attachments (memory_id, attachment_id) SELECT $1, id FROM attachments WHERE content_hash = $2").bind(memory_id).bind(&content_hash).execute(pool).await.unwrap();
    content_hash
}

pub(crate) fn target(memory_id: &str, original: &str) -> PdfAnnotationTarget {
    PdfAnnotationTarget {
        memory_id: memory_id.to_string(),
        original_content_hash: original.to_string(),
        space_id: None,
        epoch: None,
    }
}

#[tokio::test]
async fn pdf_native_original_chunks_apply_offsets_once_and_validate_ownership_and_bounds() {
    use crate::commands::pdf_annotations::read_original_chunk;
    let peer = Peer::new("pdf-chunks").await;
    let original = seed_pdf(peer.pool(), &peer.attachments(), "pdf-memory").await;
    let target = target("pdf-memory", &original);
    let sessions = Sessions::default();
    let chunk = read_original_chunk(peer.pool(), &peer.attachments(), &sessions, &target, 5, 9).await.unwrap();
    assert_eq!(chunk.total, PDF_ORIGINAL.len() as u64);
    assert_eq!(STANDARD.decode(chunk.bytes_base64).unwrap(), &PDF_ORIGINAL[5..14]);
    let whole = read_original_chunk(peer.pool(), &peer.attachments(), &sessions, &target, 0, 2 * 1024 * 1024).await.unwrap();
    assert_eq!(STANDARD.decode(whole.bytes_base64).unwrap(), PDF_ORIGINAL);
    for (offset, len) in [(0, 0), (0, 2 * 1024 * 1024 + 1), (u64::MAX, 2), (PDF_ORIGINAL.len() as u64, 1)] {
        assert!(read_original_chunk(peer.pool(), &peer.attachments(), &sessions, &target, offset, len).await.is_err());
    }
    let wrong = PdfAnnotationTarget { memory_id: "another-memory".into(), ..target };
    assert!(read_original_chunk(peer.pool(), &peer.attachments(), &sessions, &wrong, 0, 1).await.is_err());
}

#[tokio::test]
async fn pdf_original_verification_hashes_the_owned_file_and_refuses_a_changed_one() {
    use crate::commands::pdf_annotations::verify_original;
    let peer = Peer::new("pdf-verify").await;
    let original = seed_pdf(peer.pool(), &peer.attachments(), "pdf-memory").await;
    let target = target("pdf-memory", &original);
    let sessions = Sessions::default();
    let checked = verify_original(peer.pool(), &peer.attachments(), &sessions, &target)
        .await
        .unwrap();
    assert_eq!(checked.byte_size, PDF_ORIGINAL.len() as u64);
    let wrong = PdfAnnotationTarget {
        memory_id: "another-memory".into(),
        original_content_hash: original.clone(),
        space_id: None,
        epoch: None,
    };
    assert!(verify_original(peer.pool(), &peer.attachments(), &sessions, &wrong)
        .await
        .is_err());
    let path = peer
        .attachments()
        .join(attachment_relpath(&original, "application/pdf"));
    let mut changed = PDF_ORIGINAL.to_vec();
    changed.extend_from_slice(b"% appended\n");
    std::fs::write(&path, &changed).unwrap();
    assert!(verify_original(peer.pool(), &peer.attachments(), &sessions, &target)
        .await
        .unwrap_err()
        .contains("imported hash"));
}

async fn load(
    peer: &Peer,
    id: &str,
    original: &str,
) -> crate::commands::pdf_annotations::PdfAnnotationState {
    load_layer(
        peer.pool(),
        &peer.attachments(),
        &Sessions::default(),
        &target(id, original),
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn pdf_original_is_immutable_and_deduped_memories_have_independent_editable_layers_after_restart(
) {
    let mut peer = Peer::new("pdf-device-a").await;
    let original = seed_pdf(peer.pool(), &peer.attachments(), "one").await;
    seed_pdf(peer.pool(), &peer.attachments(), "two").await;
    assert!(load(&peer, "one", &original).await.layer.is_none());
    let bytes = layer("first").encode().unwrap();
    let first = save_plain_layer(
        peer.pool(),
        &peer.attachments(),
        "one",
        &original,
        None,
        &bytes,
    )
    .await
    .unwrap();
    let before = peer.aggregate_bytes("one").await;
    assert_eq!(
        save_plain_layer(
            peer.pool(),
            &peer.attachments(),
            "one",
            &original,
            Some(&first),
            &bytes
        )
        .await
        .unwrap(),
        first
    );
    assert_eq!(peer.aggregate_bytes("one").await, before);
    let second = save_plain_layer(
        peer.pool(),
        &peer.attachments(),
        "two",
        &original,
        None,
        &layer("second").encode().unwrap(),
    )
    .await
    .unwrap();
    assert_ne!(first, second);
    assert_eq!(
        load(&peer, "one", &original).await.layer,
        Some(layer("first"))
    );
    assert_eq!(
        load(&peer, "two", &original).await.layer,
        Some(layer("second"))
    );
    let refused = crate::commands::ingest::replace_bytes(
        peer.pool(),
        &peer.attachments(),
        "pdf-original",
        b"%PDF overwritten",
        "application/octet-stream",
    )
    .await
    .unwrap_err();
    assert!(refused.contains("immutable"));
    peer.restart().await;
    assert_eq!(
        load(&peer, "one", &original).await.layer,
        Some(layer("first"))
    );
    assert_eq!(
        load(&peer, "two", &original).await.layer,
        Some(layer("second"))
    );
    let path = peer
        .attachments()
        .join(attachment_relpath(&original, "application/pdf"));
    assert_eq!(std::fs::read(path).unwrap(), PDF_ORIGINAL);
    let recorded: String =
        sqlx::query_scalar("SELECT content_hash FROM attachments WHERE id = 'pdf-original'")
            .fetch_one(peer.pool())
            .await
            .unwrap();
    assert_eq!(recorded, hash(PDF_ORIGINAL));
    let stale = save_plain_layer(
        peer.pool(),
        &peer.attachments(),
        "one",
        &original,
        None,
        &layer("lost").encode().unwrap(),
    )
    .await
    .unwrap_err();
    assert_eq!(stale, STALE_LAYER);
    assert_eq!(
        load(&peer, "one", &original).await.revision.as_deref(),
        Some(first.as_str())
    );
    let next = save_plain_layer(
        peer.pool(),
        &peer.attachments(),
        "one",
        &original,
        Some(&first),
        &layer("edited again").encode().unwrap(),
    )
    .await
    .unwrap();
    assert_ne!(next, first);
    assert_eq!(
        load(&peer, "one", &original).await.layer,
        Some(layer("edited again"))
    );
}

#[tokio::test]
async fn pdf_layers_sync_with_their_files_before_publish_and_survive_receiver_restart() {
    let a = Peer::new("pdf-device-a").await;
    let mut b = Peer::new("pdf-device-b").await;
    let original = seed_pdf(a.pool(), &a.attachments(), "one").await;
    let bytes = layer("synced").encode().unwrap();
    let revision = save_plain_layer(a.pool(), &a.attachments(), "one", &original, None, &bytes)
        .await
        .unwrap();
    let report = pull_between(&b, &a).await.unwrap();
    assert!(report.is_complete(), "{:?}", report.rejected);
    assert_eq!(report.requested_files, 2);
    assert_eq!(
        load(&b, "one", &original).await.layer,
        Some(layer("synced"))
    );
    assert_eq!(
        std::fs::read(
            b.attachments()
                .join(attachment_relpath(&revision, LAYER_MIME))
        )
        .unwrap(),
        bind_layer(&bytes, &original, "one").unwrap()
    );
    b.restart().await;
    assert_eq!(
        load(&b, "one", &original).await.revision.as_deref(),
        Some(revision.as_str())
    );
    assert_eq!(
        std::fs::read(
            b.attachments()
                .join(attachment_relpath(&original, "application/pdf"))
        )
        .unwrap(),
        PDF_ORIGINAL
    );
    assert_eq!(
        a.aggregate_bytes("one").await,
        b.aggregate_bytes("one").await
    );
}

#[tokio::test]
async fn pdf_trash_restore_and_permanent_delete_preserve_shared_original_and_leave_no_layer_orphans(
) {
    let peer = Peer::new("pdf-device-a").await;
    let original = seed_pdf(peer.pool(), &peer.attachments(), "one").await;
    seed_pdf(peer.pool(), &peer.attachments(), "two").await;
    let revision = save_plain_layer(
        peer.pool(),
        &peer.attachments(),
        "one",
        &original,
        None,
        &layer("trashed").encode().unwrap(),
    )
    .await
    .unwrap();
    let vectors = crate::vectors::VectorIndex::new();
    let ids = vec!["one".to_string()];
    crate::trash::trash_memories(peer.pool(), &ids, 100)
        .await
        .unwrap();
    assert!(load_layer(
        peer.pool(),
        &peer.attachments(),
        &Sessions::default(),
        &target("one", &original)
    )
    .await
    .is_err());
    assert!(save_plain_layer(
        peer.pool(),
        &peer.attachments(),
        "one",
        &original,
        Some(&revision),
        &layer("illegal").encode().unwrap()
    )
    .await
    .is_err());
    crate::trash::restore_memories(peer.pool(), &vectors, &ids, 101)
        .await
        .unwrap();
    assert_eq!(
        load(&peer, "one", &original).await.layer,
        Some(layer("trashed"))
    );
    crate::trash::trash_memories(peer.pool(), &ids, 102)
        .await
        .unwrap();
    let dir = peer.attachments();
    let env = crate::trash::TrashEnv {
        pool: peer.pool(),
        attachments_dir: &dir,
        vectors: &vectors,
    };
    crate::trash::delete_permanently(&env, crate::trash::Selection::Ids(&ids))
        .await
        .unwrap();
    assert_eq!(
        peer.count("SELECT COUNT(*) FROM memory_pdf_annotations")
            .await,
        0
    );
    assert_eq!(peer.count("SELECT COUNT(*) FROM attachments").await, 1);
    assert!(!dir.join(attachment_relpath(&revision, LAYER_MIME)).exists());
    assert_eq!(
        std::fs::read(dir.join(attachment_relpath(&original, "application/pdf"))).unwrap(),
        PDF_ORIGINAL
    );
}

#[tokio::test]
async fn pdf_layer_annotations_are_not_indexed_for_search() {
    let peer = Peer::new("pdf-device-a").await;
    let original = seed_pdf(peer.pool(), &peer.attachments(), "one").await;
    save_plain_layer(
        peer.pool(),
        &peer.attachments(),
        "one",
        &original,
        None,
        &layer("unsearchableannotation").encode().unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(
        peer.count(
            "SELECT COUNT(*) FROM memories_fts WHERE memories_fts MATCH 'unsearchableannotation'"
        )
        .await,
        0
    );
}

#[test]
fn pdf_layer_rejects_invalid_shapes_and_unknown_formats() {
    for value in [-0.1, 1.1, f64::INFINITY] {
        let mut layer = layer("invalid");
        layer.shapes[0].x0 = value;
        assert!(layer.encode().is_err());
    }
    let mut layer = layer("invalid");
    layer.format = 2;
    assert!(layer.encode().is_err());
}

#[test]
fn pdf_layer_keeps_a_line_shape() {
    let mut layer = layer("line");
    layer.shapes[0].kind = ShapeKind::Line;
    let decoded = PdfAnnotationLayer::decode(&layer.encode().unwrap()).unwrap();
    assert_eq!(decoded.shapes[0].kind, ShapeKind::Line);
    assert!(String::from_utf8(layer.encode().unwrap()).unwrap().contains("\"line\""));
}

#[test]
fn pdf_sidecars_are_bound_to_their_original_and_owner_even_when_empty() {
    let empty = PdfAnnotationLayer {
        format: 1,
        pdf_delta_base64: String::new(),
        shapes: vec![],
    }
    .encode()
    .unwrap();
    let one = bind_layer(&empty, &hash(b"PDF one"), "memory-one").unwrap();
    let two = bind_layer(&empty, &hash(b"PDF two"), "memory-two").unwrap();
    let same_original = bind_layer(&empty, &hash(b"PDF one"), "memory-two").unwrap();
    assert_ne!(hash(&one), hash(&two));
    assert_ne!(hash(&one), hash(&same_original));
    assert!(decode_bound_layer(&one, &hash(b"PDF two")).is_err());
}

#[tokio::test]
async fn pdf_crash_orphans_can_be_swept_without_sync_and_referenced_layers_are_kept() {
    let peer = Peer::new("pdf-orphans").await;
    let original = seed_pdf(peer.pool(), &peer.attachments(), "one").await;
    let revision = save_plain_layer(
        peer.pool(),
        &peer.attachments(),
        "one",
        &original,
        None,
        &layer("kept").encode().unwrap(),
    )
    .await
    .unwrap();
    let stray = peer
        .attachments()
        .join(attachment_relpath(&hash(b"orphan"), LAYER_MIME));
    std::fs::create_dir_all(stray.parent().unwrap()).unwrap();
    std::fs::write(&stray, b"orphan").unwrap();
    assert_eq!(
        crate::commands::pdf_annotations::sweep_orphans(
            peer.pool(),
            &peer.attachments(),
            std::time::Duration::ZERO
        )
        .await
        .unwrap(),
        1
    );
    assert!(!stray.exists());
    assert!(peer
        .attachments()
        .join(attachment_relpath(&revision, LAYER_MIME))
        .is_file());
}

#[test]
fn independent_outline_color_and_clear_fill_roundtrip_without_rewriting_old_shape_bytes() {
    let old = layer("old").encode().unwrap();
    assert!(!String::from_utf8_lossy(&old).contains("strokeColor"));
    assert_eq!(PdfAnnotationLayer::decode(&old).unwrap().encode().unwrap(), old);
    let mut styled = layer("styled");
    styled.shapes[0].stroke_color = Some("#123456".into());
    styled.shapes[0].opacity = 0.0;
    let bytes = styled.encode().unwrap();
    assert_eq!(PdfAnnotationLayer::decode(&bytes).unwrap(), styled);
    styled.shapes[0].stroke_color = Some("not-a-color".into());
    assert!(styled.encode().is_err());
}

#[test]
fn shape_thickness_and_no_fill_roundtrip_and_leave_old_shape_bytes_alone() {
    let old = layer("old").encode().unwrap();
    let old_text = String::from_utf8_lossy(&old);
    assert!(!old_text.contains("strokeWidth") && !old_text.contains("filled"));

    let mut styled = layer("styled");
    styled.shapes[0].stroke_color = Some("#123456".into());
    styled.shapes[0].stroke_width = Some(6.5);
    styled.shapes[0].filled = Some(false);
    let bytes = styled.encode().unwrap();
    let text = String::from_utf8(bytes.clone()).unwrap();
    assert!(text.contains("\"strokeWidth\":6.5") && text.contains("\"filled\":false"));
    assert_eq!(PdfAnnotationLayer::decode(&bytes).unwrap(), styled);
}

#[test]
fn shape_thickness_outside_its_range_is_refused() {
    for width in [0.0, -1.0, f64::NAN, f64::INFINITY, MAX_STROKE_WIDTH + 1.0] {
        let mut layer = layer("thick");
        layer.shapes[0].stroke_width = Some(width);
        assert!(layer.encode().is_err(), "{width}");
    }
    let mut layer = layer("thick");
    layer.shapes[0].stroke_width = Some(MAX_STROKE_WIDTH);
    assert!(layer.encode().is_ok());
}

#[test]
fn arrow_head_size_roundtrips_and_is_refused_outside_its_range() {
    let mut arrow = layer("arrow");
    arrow.shapes[0].kind = ShapeKind::Arrow;
    arrow.shapes[0].head_size = Some(2.5);
    arrow.shapes[0].head_height = Some(0.75);
    let bytes = arrow.encode().unwrap();
    assert!(String::from_utf8_lossy(&bytes).contains("\"headSize\":2.5"));
    assert_eq!(PdfAnnotationLayer::decode(&bytes).unwrap(), arrow);
    for size in [0.0, -1.0, f64::NAN, MAX_HEAD_SIZE + 1.0] {
        arrow.shapes[0].head_size = Some(2.5);
        arrow.shapes[0].head_height = Some(size);
        assert!(arrow.encode().is_err(), "{size}");
        arrow.shapes[0].head_height = None;
        arrow.shapes[0].head_size = Some(size);
        assert!(arrow.encode().is_err(), "{size}");
    }
}

#[test]
fn a_layer_saved_before_shape_thickness_still_decodes_to_the_same_bytes() {
    let saved = br##"{"format":1,"pdfDeltaBase64":"","shapes":[{"id":"a","page":1,"type":"ellipse","x0":0.1,"y0":0.2,"x1":0.4,"y1":0.6,"color":"#f0a64e","opacity":0.4,"strokeColor":"#0000ff"}]}"##;
    let decoded = PdfAnnotationLayer::decode(saved).unwrap();
    assert_eq!(decoded.shapes[0].stroke_width, None);
    assert_eq!(decoded.shapes[0].filled, None);
    assert_eq!(decoded.encode().unwrap(), saved.to_vec());
}
