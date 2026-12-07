use std::collections::BTreeMap;

use super::lab::{edited, file_of, memory_in, with_file, Lab, KINDS};
use crate::commands::spaces::protect::tests::fixture::s;
use crate::vault_session::MediaContext;
use crate::vault_write::{save_memory, MemoryDraft};

#[tokio::test]
async fn editing_every_kind_leaves_ciphertext_only_and_a_descendant_version() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let blobs_before = lab.blob_count().await;
    let plain_before = plain_tables(&lab).await;
    for kind in KINDS {
        let id = lab.memory_id(kind);
        let before = session.projection.get(&id).unwrap();
        let first_dot = before.lineage.versions[0].1.counter("test-device-a");
        assert_eq!(first_dot, 1, "{kind}");
        let aggregate = edited(kind, memory_in(&session, &id));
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
        .unwrap_or_else(|e| panic!("editing a {kind}: {e}"));
    }

    assert_eq!(lab.blob_count().await, blobs_before + KINDS.len() as i64);
    assert_eq!(plain_tables(&lab).await, plain_before);
    assert_eq!(
        lab.world.sentinel_hits(),
        Vec::<String>::new(),
        "while unlocked"
    );

    let reopened = lab.reopened().await;
    for kind in KINDS {
        let projected = reopened.projection.get(&lab.memory_id(kind)).unwrap();
        assert_eq!(
            projected.aggregate.memory.title.as_deref(),
            Some(s(&format!("edited-title-{kind}")).as_str()),
            "{kind}"
        );
        assert!(!projected.conflicted, "{kind}");
        let lineage = &projected.lineage;
        assert_eq!(lineage.versions.len(), 1, "{kind}");
        assert_eq!(lineage.versions[0].1.counter("test-device-a"), 2, "{kind}");
    }
    lab.sessions.release_all();
    assert_eq!(
        lab.world.sentinel_hits(),
        Vec::<String>::new(),
        "after relock"
    );
}

async fn plain_tables(lab: &Lab) -> (i64, i64, i64, i64) {
    (
        lab.world.count("SELECT COUNT(*) FROM memories").await,
        lab.world.count("SELECT COUNT(*) FROM memories_fts").await,
        lab.world
            .count("SELECT COUNT(*) FROM memory_task_items")
            .await,
        lab.world.count("SELECT COUNT(*) FROM attachments").await,
    )
}

#[tokio::test]
async fn an_edit_writes_only_blobs_and_objects_to_disk() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let before = file_names(&lab);
    let id = lab.memory_id("note");

    save_memory(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        None,
        MemoryDraft {
            aggregate: edited("note", memory_in(&session, &id)),
            new_files: Vec::new(),
            tag_spellings: Vec::new(),
        },
    )
    .await
    .unwrap();

    let after = file_names(&lab);
    let added: Vec<_> = after
        .keys()
        .filter(|name| !before.contains_key(*name))
        .collect();
    assert!(added.is_empty(), "unexpected new files {added:?}");
}

fn file_names(lab: &Lab) -> BTreeMap<String, u64> {
    super::lab::file_sizes(&lab.world.root)
        .into_iter()
        .filter(|(name, _)| !name.contains("memories.db"))
        .collect()
}

#[tokio::test]
async fn adding_and_removing_a_file_keeps_the_rest_readable() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let id = lab.memory_id("image");
    let mut aggregate = memory_in(&session, &id);
    let kept_hash = aggregate.files[0].content_hash.clone();
    let extra = file_of("extra", "application/pdf");
    aggregate = with_file(aggregate, &extra);

    save_memory(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        None,
        MemoryDraft {
            aggregate,
            new_files: vec![extra],
            tag_spellings: Vec::new(),
        },
    )
    .await
    .unwrap();

    let context = MediaContext {
        attachments_dir: &lab.world.dirs.attachments,
    };
    let current = lab.current();
    let projected = current.projection.get(&id).unwrap();
    assert_eq!(projected.media_ids.len(), 2);
    for (hash, media_id) in &projected.media_ids {
        let slice = current.read_media(&context, media_id, None).await.unwrap();
        assert!(!slice.bytes.is_empty(), "{hash}");
    }

    let mut without = memory_in(&current, &id);
    without.files.retain(|f| f.content_hash == kept_hash);
    without.attachments.retain(|a| a.content_hash == kept_hash);
    save_memory(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        None,
        MemoryDraft {
            aggregate: without,
            new_files: Vec::new(),
            tag_spellings: Vec::new(),
        },
    )
    .await
    .unwrap();

    let current = lab.current();
    assert_eq!(current.projection.get(&id).unwrap().media_ids.len(), 1);
    assert_eq!(lab.world.sentinel_hits(), Vec::<String>::new());
}

#[tokio::test]
async fn a_file_the_space_does_not_hold_is_refused() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let id = lab.memory_id("note");
    let stranger = file_of("stranger", "image/png");
    let aggregate = with_file(memory_in(&session, &id), &stranger);
    let blobs_before = lab.blob_count().await;

    let result = save_memory(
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
    .await;

    assert!(result.is_err());
    assert_eq!(lab.blob_count().await, blobs_before);
}

#[tokio::test]
async fn memberships_in_other_spaces_are_not_written_into_the_vault() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let id = lab.memory_id("note");
    let mut aggregate = memory_in(&session, &id);
    aggregate
        .space_memberships
        .push(crate::aggregate::SpaceMembershipRecord {
            space_id: "another-space".to_string(),
            position: Some(1),
            added_at: 1,
        });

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

    let current = lab.current();
    let memberships = &current
        .projection
        .get(&id)
        .unwrap()
        .aggregate
        .space_memberships;
    assert_eq!(memberships.len(), 1);
    assert_eq!(memberships[0].space_id, lab.vault_id);
}

#[tokio::test]
async fn an_unlocked_space_finds_a_note_by_the_file_name_of_its_chip() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let id = lab.memory_id("note");
    let mut aggregate = memory_in(&session, &id);
    aggregate.memory.body = Some(
        serde_json::json!({
            "type": "doc",
            "content": [
                { "type": "paragraph", "content": [
                    { "type": "tagChip", "attrs": { "name": "dentist-visit" } },
                    { "type": "dateChip", "attrs": { "label": "Oct 27, 2026", "date": "2026-10-27" } }
                ]},
                { "type": "fileAttachment", "attrs": {
                    "attachmentId": "9f2c41d0-7b1e-4c55-8a3d-0e6b2f4a1c77",
                    "fileName": "tax-return.pdf",
                    "fileSize": 48213,
                    "mimeType": "application/pdf"
                }}
            ]
        })
        .to_string(),
    );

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

    let found = |session: &crate::vault_session::Session, query: &str| -> Vec<String> {
        session
            .projection
            .search(query)
            .into_iter()
            .map(|(memory, _)| memory.aggregate.memory.id.clone())
            .collect()
    };
    for session in [lab.current(), lab.reopened().await] {
        for query in ["tax", "return", "pdf", "retu", "dentist", "oct"] {
            assert_eq!(found(&session, query), [id.clone()], "{query}");
        }
        for query in ["application", "48213", "9f2c41d0", "fileAttachment", "type", "con"] {
            assert!(found(&session, query).is_empty(), "{query}");
        }
    }
}
