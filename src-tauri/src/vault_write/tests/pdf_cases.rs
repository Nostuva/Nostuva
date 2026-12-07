use super::lab::{blank, with_file, Lab};
use crate::commands::pdf_annotations::{load_layer, PdfAnnotationTarget};
use crate::pdf_annotations::{
    hash, layer_file,
    tests::{layer, PDF_ORIGINAL},
};
use crate::vault_write::{create_memory, save_pdf_layer, MemoryDraft, Original, PortableFile};

#[tokio::test]
async fn pdf_native_protected_chunks_read_beyond_the_whole_response_limit_and_stop_on_relock() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    use crate::commands::pdf_annotations::read_original_chunk;
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let bytes: Vec<u8> = (0..(33 * 1024 * 1024 + 17)).map(|i| (i % 251) as u8).collect();
    let original = hash(&bytes);
    let mut record = layer_file(&bytes);
    record.mime_type = "application/pdf".into();
    let file = PortableFile { record, original: Original::bytes(bytes.clone()), thumbnail: None };
    let aggregate = with_file(blank("document"), &file);
    let id = create_memory(&lab.ctx(), &lab.sessions, &lab.vault_id, Some(session.epoch), MemoryDraft {
        aggregate, new_files: vec![file], tag_spellings: vec![],
    }).await.unwrap().memory_ids.remove(0);
    let target = PdfAnnotationTarget { memory_id: id, original_content_hash: original, space_id: Some(lab.vault_id.clone()), epoch: Some(session.epoch.0) };
    let offset = 32 * 1024 * 1024 + 5;
    let chunk = read_original_chunk(&lab.world.pool, &lab.world.dirs.attachments, &lab.sessions, &target, offset, 2 * 1024 * 1024).await.unwrap();
    assert_eq!(chunk.total, bytes.len() as u64);
    assert_eq!(STANDARD.decode(chunk.bytes_base64).unwrap(), bytes[offset as usize..]);
    let first = read_original_chunk(&lab.world.pool, &lab.world.dirs.attachments, &lab.sessions, &target, 0, 2 * 1024 * 1024).await.unwrap();
    assert_eq!(STANDARD.decode(first.bytes_base64).unwrap(), bytes[..2 * 1024 * 1024]);
    let checked = crate::commands::pdf_annotations::verify_original(&lab.world.pool, &lab.world.dirs.attachments, &lab.sessions, &target).await.unwrap();
    assert_eq!(checked.byte_size, bytes.len() as u64);
    let mismatched = PdfAnnotationTarget { memory_id: target.memory_id.clone(), original_content_hash: hash(b"other"), space_id: target.space_id.clone(), epoch: target.epoch };
    assert!(crate::commands::pdf_annotations::verify_original(&lab.world.pool, &lab.world.dirs.attachments, &lab.sessions, &mismatched).await.is_err());
    lab.sessions.release_all();
    assert!(read_original_chunk(&lab.world.pool, &lab.world.dirs.attachments, &lab.sessions, &target, 0, 10).await.is_err());
    assert!(crate::commands::pdf_annotations::verify_original(&lab.world.pool, &lab.world.dirs.attachments, &lab.sessions, &target).await.is_err());
}

#[tokio::test]
async fn pdf_protected_layer_is_encrypted_editable_after_relock_and_follows_trash_restore_move_out()
{
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let mut record = layer_file(PDF_ORIGINAL);
    record.mime_type = "application/pdf".to_string();
    let file = PortableFile {
        record,
        original: Original::bytes(PDF_ORIGINAL.to_vec()),
        thumbnail: None,
    };
    let aggregate = with_file(blank("document"), &file);
    let id = create_memory(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        Some(session.epoch),
        MemoryDraft {
            aggregate,
            new_files: vec![file],
            tag_spellings: vec![],
        },
    )
    .await
    .unwrap()
    .memory_ids
    .remove(0);
    let original = hash(PDF_ORIGINAL);
    let first = layer("SENTINEL-9f3a71c2-pdf-layer");
    let revision = save_pdf_layer(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        Some(session.epoch),
        &id,
        &original,
        None,
        first.encode().unwrap(),
    )
    .await
    .unwrap();
    let count = lab.blob_count().await;
    assert_eq!(
        save_pdf_layer(
            &lab.ctx(),
            &lab.sessions,
            &lab.vault_id,
            Some(session.epoch),
            &id,
            &original,
            Some(&revision),
            first.encode().unwrap()
        )
        .await
        .unwrap(),
        revision
    );
    assert_eq!(lab.blob_count().await, count);
    let target = PdfAnnotationTarget {
        memory_id: id.clone(),
        original_content_hash: original.clone(),
        space_id: Some(lab.vault_id.clone()),
        epoch: Some(session.epoch.0),
    };
    let load = || {
        load_layer(
            &lab.world.pool,
            &lab.world.dirs.attachments,
            &lab.sessions,
            &target,
        )
    };
    assert_eq!(load().await.unwrap().layer, Some(first.clone()));
    assert_eq!(
        lab.world
            .count("SELECT COUNT(*) FROM memory_pdf_annotations")
            .await,
        0
    );
    assert!(
        lab.world.sentinel_hits().is_empty(),
        "{:?}",
        lab.world.sentinel_hits()
    );
    lab.sessions.release_all();
    assert!(load().await.is_err());
    let reopened = lab.unlock().await;
    let target = PdfAnnotationTarget {
        epoch: Some(reopened.epoch.0),
        ..target
    };
    assert_eq!(
        load_layer(
            &lab.world.pool,
            &lab.world.dirs.attachments,
            &lab.sessions,
            &target
        )
        .await
        .unwrap()
        .layer,
        Some(first)
    );
    let edited = layer("SENTINEL-9f3a71c2-edited-layer");
    let next = save_pdf_layer(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        Some(reopened.epoch),
        &id,
        &original,
        Some(&revision),
        edited.encode().unwrap(),
    )
    .await
    .unwrap();
    assert_ne!(revision, next);
    let ids = vec![id.clone()];
    crate::vault_write::trash_memories(&lab.ctx(), &lab.sessions, &lab.vault_id, None, &ids)
        .await
        .unwrap();
    assert!(load_layer(
        &lab.world.pool,
        &lab.world.dirs.attachments,
        &lab.sessions,
        &target
    )
    .await
    .is_err());
    crate::vault_write::restore_memories(&lab.ctx(), &lab.sessions, &lab.vault_id, None, &ids)
        .await
        .unwrap();
    assert_eq!(
        load_layer(
            &lab.world.pool,
            &lab.world.dirs.attachments,
            &lab.sessions,
            &target
        )
        .await
        .unwrap()
        .layer,
        Some(edited.clone())
    );
    assert!(lab.world.sentinel_hits().is_empty());
    let moved = crate::vault_write::move_out_to_library(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        None,
        &ids,
    )
    .await
    .unwrap();
    let moved_id = &moved.moved[0].1;
    let plain = PdfAnnotationTarget {
        memory_id: moved_id.clone(),
        original_content_hash: original,
        space_id: None,
        epoch: None,
    };
    assert_eq!(
        load_layer(
            &lab.world.pool,
            &lab.world.dirs.attachments,
            &lab.sessions,
            &plain
        )
        .await
        .unwrap()
        .layer,
        Some(edited)
    );
}

#[tokio::test]
async fn pdf_protected_layer_conflicts_sync_opaque_and_resolve_without_merging_layers() {
    use super::trio::Trio;
    use crate::sync::resolution::{Choice, Outcome};
    for choice in [Choice::Mine, Choice::Theirs, Choice::Both] {
        let trio = Trio::new().await;
        trio.a.unlock().await;
        let mut record = layer_file(PDF_ORIGINAL);
        record.mime_type = "application/pdf".to_string();
        let file = PortableFile {
            record,
            original: Original::bytes(PDF_ORIGINAL.to_vec()),
            thumbnail: None,
        };
        let aggregate = with_file(blank("document"), &file);
        let id = create_memory(
            &trio.a.ctx(),
            &trio.a.sessions,
            &trio.a.vault_id,
            None,
            MemoryDraft {
                aggregate,
                new_files: vec![file],
                tag_spellings: vec![],
            },
        )
        .await
        .unwrap()
        .memory_ids
        .remove(0);
        trio.b.pull_from(&trio.a).await;
        trio.b.unlock().await;
        let original = hash(PDF_ORIGINAL);
        for (replica, label) in [
            (&trio.a, "SENTINEL-9f3a71c2-layer-a"),
            (&trio.b, "SENTINEL-9f3a71c2-layer-b"),
        ] {
            save_pdf_layer(
                &replica.ctx(),
                &replica.sessions,
                &replica.vault_id,
                None,
                &id,
                &original,
                None,
                layer(label).encode().unwrap(),
            )
            .await
            .unwrap();
            replica.relock();
        }
        trio.a.exchange_with(&trio.b).await;
        assert_eq!(trio.b.conflict_rows().await, 0);
        assert!(trio.b.leaks().is_empty());
        trio.b.unlock().await;
        let entry = trio.b.only_entry().await;
        let blocked = save_pdf_layer(
            &trio.b.ctx(),
            &trio.b.sessions,
            &trio.b.vault_id,
            None,
            &id,
            &original,
            None,
            layer("unresolved").encode().unwrap(),
        )
        .await
        .unwrap_err();
        assert!(blocked.to_string().contains("Resolve this memory"));
        let outcome = trio.b.choose(&entry, choice).await;
        let Outcome::Resolved { resolution } = outcome else {
            panic!("PDF conflict unexpectedly stale");
        };
        let expected = if choice == Choice::Theirs {
            "SENTINEL-9f3a71c2-layer-a"
        } else {
            "SENTINEL-9f3a71c2-layer-b"
        };
        let target = PdfAnnotationTarget {
            memory_id: id.clone(),
            original_content_hash: original.clone(),
            space_id: Some(trio.b.vault_id.clone()),
            epoch: None,
        };
        let state = load_layer(
            &trio.b.world.pool,
            &trio.b.world.dirs.attachments,
            &trio.b.sessions,
            &target,
        )
        .await
        .unwrap();
        assert_eq!(state.layer, Some(layer(expected)));
        if choice == Choice::Both {
            let target = PdfAnnotationTarget {
                memory_id: resolution.copy_memory_id.unwrap(),
                ..target
            };
            let state = load_layer(
                &trio.b.world.pool,
                &trio.b.world.dirs.attachments,
                &trio.b.sessions,
                &target,
            )
            .await
            .unwrap();
            assert_eq!(state.layer, Some(layer("SENTINEL-9f3a71c2-layer-a")));
        }
        trio.a.exchange_with(&trio.b).await;
        trio.a.reunlock().await;
        trio.b.reunlock().await;
        assert_eq!(trio.a.conflict_rows().await, 0);
        assert_eq!(trio.b.conflict_rows().await, 0);
        assert!(trio.a.leaks().is_empty());
        assert!(trio.b.leaks().is_empty());
    }
}

#[tokio::test]
async fn pdf_layers_survive_stale_metadata_forms_and_are_dropped_when_the_original_is_removed() {
    let lab = Lab::protected().await;
    lab.unlock().await;
    let mut record = layer_file(PDF_ORIGINAL);
    record.mime_type = "application/pdf".to_string();
    let file = PortableFile {
        record,
        original: Original::bytes(PDF_ORIGINAL.to_vec()),
        thumbnail: None,
    };
    let id = create_memory(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        None,
        MemoryDraft {
            aggregate: with_file(blank("document"), &file),
            new_files: vec![file],
            tag_spellings: vec![],
        },
    )
    .await
    .unwrap()
    .memory_ids
    .remove(0);
    let mut stale = lab.current().projection.get(&id).unwrap().aggregate.clone();
    let original = hash(PDF_ORIGINAL);
    let content = layer("metadata-safe-layer");
    save_pdf_layer(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        None,
        &id,
        &original,
        None,
        content.encode().unwrap(),
    )
    .await
    .unwrap();
    stale.memory.title = Some("Renamed from stale form".to_string());
    super::super::save_memory(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        None,
        MemoryDraft {
            aggregate: stale,
            new_files: vec![],
            tag_spellings: vec![],
        },
    )
    .await
    .unwrap();
    let target = PdfAnnotationTarget {
        memory_id: id.clone(),
        original_content_hash: original,
        space_id: Some(lab.vault_id.clone()),
        epoch: None,
    };
    assert_eq!(
        load_layer(
            &lab.world.pool,
            &lab.world.dirs.attachments,
            &lab.sessions,
            &target
        )
        .await
        .unwrap()
        .layer,
        Some(content)
    );
    let mut removing = lab.current().projection.get(&id).unwrap().aggregate.clone();
    removing.attachments.clear();
    removing.files.clear();
    super::super::save_memory(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        None,
        MemoryDraft {
            aggregate: removing,
            new_files: vec![],
            tag_spellings: vec![],
        },
    )
    .await
    .unwrap();
    let current = lab.current();
    let memory = current.projection.get(&id).unwrap();
    assert!(memory.aggregate.pdf_annotations.is_empty());
    assert!(memory.aggregate.files.is_empty());
    assert!(memory.lineage.object_refs.is_empty());
}
