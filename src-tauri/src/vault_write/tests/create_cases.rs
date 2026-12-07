use super::lab::{created_draft, plain_bytes, Lab, KINDS};
use crate::vault_session::MediaContext;
use crate::vault_write::{create_memory, MemoryDraft};

#[tokio::test]
async fn every_kind_can_be_created_and_leaves_ciphertext_only() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let blobs_before = lab.blob_count().await;
    let plain_memories_before = lab.world.count("SELECT COUNT(*) FROM memories").await;
    let mut created = Vec::new();
    for kind in KINDS {
        let (aggregate, files) = created_draft(kind);
        let contents: Vec<_> = files.iter().map(|f| plain_bytes(&f.original)).collect();
        let outcome = create_memory(
            &lab.ctx(),
            &lab.sessions,
            &lab.vault_id,
            Some(session.epoch),
            MemoryDraft {
                aggregate,
                new_files: files,
                tag_spellings: Vec::new(),
            },
        )
        .await
        .unwrap_or_else(|e| panic!("creating a {kind}: {e}"));
        created.push((kind, outcome.memory_ids[0].clone(), contents));
    }

    assert_eq!(lab.blob_count().await, blobs_before + KINDS.len() as i64);
    assert_eq!(
        lab.world.count("SELECT COUNT(*) FROM memories").await,
        plain_memories_before
    );
    assert_eq!(
        lab.world.sentinel_hits(),
        Vec::<String>::new(),
        "while unlocked"
    );

    let reopened = lab.reopened().await;
    assert_eq!(
        lab.world.sentinel_hits(),
        Vec::<String>::new(),
        "after reopening"
    );
    let context = MediaContext {
        attachments_dir: &lab.world.dirs.attachments,
    };
    for (kind, id, contents) in &created {
        let projected = reopened
            .projection
            .get(id)
            .unwrap_or_else(|| panic!("created {kind} is gone after reopening"));
        assert_eq!(projected.aggregate.memory.kind, *kind);
        assert!(projected
            .aggregate
            .memory
            .title
            .as_deref()
            .unwrap()
            .contains(&format!("created-title-{kind}")));
        for (media_id, expected) in projected.media_ids.values().zip(contents) {
            let slice = reopened.read_media(&context, media_id, None).await.unwrap();
            assert_eq!(&slice.bytes[..], &expected[..], "{kind} file");
        }
    }
    lab.sessions.release_all();
    assert_eq!(
        lab.world.sentinel_hits(),
        Vec::<String>::new(),
        "after relock"
    );
}

#[tokio::test]
async fn a_new_memory_joins_the_space_after_the_existing_ones() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let highest = session
        .projection
        .list()
        .flat_map(|m| {
            m.aggregate
                .space_memberships
                .iter()
                .filter_map(|x| x.position)
        })
        .max()
        .unwrap();
    let (aggregate, files) = created_draft("note");

    let outcome = create_memory(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        None,
        MemoryDraft {
            aggregate,
            new_files: files,
            tag_spellings: Vec::new(),
        },
    )
    .await
    .unwrap();

    let current = lab.current();
    let memory = current.projection.get(&outcome.memory_ids[0]).unwrap();
    let membership = &memory.aggregate.space_memberships[0];
    assert_eq!(membership.space_id, lab.vault_id);
    assert_eq!(membership.position, Some(highest + 1));
    assert_eq!(current.epoch, session.epoch);
}

#[tokio::test]
async fn a_file_that_does_not_match_its_hash_is_refused_and_nothing_is_stored() {
    let lab = Lab::protected().await;
    lab.unlock().await;
    let blobs_before = lab.blob_count().await;
    let (aggregate, mut files) = created_draft("image");
    files[0].original = crate::vault_write::Original::bytes(b"other bytes".to_vec());

    let result = create_memory(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        None,
        MemoryDraft {
            aggregate,
            new_files: files,
            tag_spellings: Vec::new(),
        },
    )
    .await;

    assert!(result.is_err());
    assert_eq!(lab.blob_count().await, blobs_before);
    assert_eq!(lab.world.sentinel_hits(), Vec::<String>::new());
}
