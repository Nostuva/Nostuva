use std::collections::BTreeMap;

use sha2::{Digest, Sha256};

use super::lab::{second_vault, Lab, KINDS};
use crate::commands::spaces::protect::tests::fixture::VAULT_PASSWORD;
use crate::vault_session::{unlock_key_only, unlock_space, MediaContext, SessionError};
use crate::vault_write::{
    move_between_spaces, move_in_with_key, move_in_with_session, move_out_to_library,
};

async fn move_everything_out(lab: &Lab) -> (BTreeMap<String, String>, Vec<(String, String)>) {
    let session = lab.current();
    let ids: Vec<String> = KINDS.iter().map(|kind| lab.memory_id(kind)).collect();
    let titles = ids
        .iter()
        .map(|id| {
            (
                id.clone(),
                session
                    .projection
                    .get(id)
                    .unwrap()
                    .aggregate
                    .memory
                    .title
                    .clone()
                    .unwrap(),
            )
        })
        .collect();
    let outcome = move_out_to_library(&lab.ctx(), &lab.sessions, &lab.vault_id, None, &ids)
        .await
        .unwrap();
    (titles, outcome.moved)
}

#[tokio::test]
async fn moving_a_link_into_a_vault_retires_its_receipt_and_preserves_share_ack() {
    use crate::commands::spaces::protect::tests::fixture::s;
    use crate::links::{model::CreateLinkInput, share_receipts, store};

    let lab = Lab::protected().await;
    lab.unlock().await;
    let url = format!("https://example.com/{}", s("moved-receipt-url"));
    let input = || CreateLinkInput {
        url: url.clone(),
        request_id: Some("moved-link-share".into()),
        space_id: None,
    };
    let memory = store::create(&lab.world.pool, input()).await.unwrap();
    move_in_with_session(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        None,
        &[memory.memory_id.clone()],
    )
    .await
    .unwrap();
    let receipt: (String, String, Option<String>) = sqlx::query_as(
        "SELECT memory_id, source_url, space_id FROM link_creation_receipts WHERE request_id = 'moved-link-share'",
    ).fetch_one(&lab.world.pool).await.unwrap();
    assert_eq!(receipt, (memory.memory_id.clone(), String::new(), None));
    assert!(
        share_receipts::committed(&lab.world.pool, "moved-link-share", &url)
            .await
            .unwrap()
    );
    assert!(
        !share_receipts::committed(&lab.world.pool, "unknown-share", &url)
            .await
            .unwrap()
    );
    assert!(store::create(&lab.world.pool, input()).await.is_err());
    assert_eq!(
        lab.world
            .count("SELECT count(*) FROM link_capture_jobs")
            .await,
        0
    );
    assert_eq!(
        lab.world
            .count("SELECT count(*) FROM memories WHERE type = 'link'")
            .await,
        0
    );
    let current = lab.current();
    assert_eq!(
        current
            .projection
            .get(&memory.memory_id)
            .unwrap()
            .aggregate
            .memory
            .source_url
            .as_deref(),
        Some(url.as_str())
    );
    lab.sessions.release_all();
    assert!(lab.world.sentinel_hits().is_empty());
}

#[tokio::test]
async fn moving_out_copies_content_and_files_to_the_library_and_seals_a_tombstone() {
    let lab = Lab::protected().await;
    lab.unlock().await;
    let blobs_before = lab.blob_count().await;

    let (titles, moved) = move_everything_out(&lab).await;

    assert_eq!(moved.len(), KINDS.len());
    assert_eq!(lab.blob_count().await, blobs_before + KINDS.len() as i64);
    assert_eq!(
        lab.world
            .count("SELECT COUNT(*) FROM held_attachments")
            .await,
        0
    );
    let current = lab.current();
    for (old, new) in &moved {
        assert_ne!(old, new);
        assert!(current.projection.get(old).is_none());
        let title: String = sqlx::query_scalar("SELECT title FROM memories WHERE id = $1")
            .bind(new)
            .fetch_one(&lab.world.pool)
            .await
            .unwrap();
        assert_eq!(title, titles[old]);
        let linked: Vec<(String, String)> = sqlx::query_as(
            "SELECT a.content_hash, a.storage_relpath FROM attachments a
             JOIN memory_attachments ma ON ma.attachment_id = a.id WHERE ma.memory_id = $1",
        )
        .bind(new)
        .fetch_all(&lab.world.pool)
        .await
        .unwrap();
        for (hash, relpath) in linked {
            let bytes = std::fs::read(lab.world.attachment_file(&relpath)).unwrap();
            assert_eq!(hex::encode(Sha256::digest(&bytes)), hash);
        }
    }
    assert!(!lab.world.sentinel_hits().is_empty());
    assert_eq!(
        lab.world
            .count("SELECT COUNT(*) FROM memories WHERE id LIKE 'SENTINEL%'")
            .await,
        0
    );
}

#[tokio::test]
async fn moving_out_then_back_in_leaves_ciphertext_only_for_every_kind() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let (titles, moved) = move_everything_out(&lab).await;
    let new_ids: Vec<String> = moved.iter().map(|(_, new)| new.clone()).collect();

    move_in_with_session(&lab.ctx(), &lab.sessions, &lab.vault_id, None, &new_ids)
        .await
        .unwrap();

    assert_eq!(
        lab.world.sentinel_hits(),
        Vec::<String>::new(),
        "while unlocked"
    );
    for (old, new) in &moved {
        let plain: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM memories WHERE id = $1")
            .bind(new)
            .fetch_one(&lab.world.pool)
            .await
            .unwrap();
        assert_eq!(plain, 0);
        let projected = lab.current();
        let memory = projected.projection.get(new).unwrap();
        assert_eq!(memory.aggregate.memory.title.as_ref(), titles.get(old));
    }
    assert!(lab.sessions.is_current(&lab.vault_id, session.epoch));
    let reopened = lab.reopened().await;
    for (_, new) in &moved {
        assert!(reopened.projection.get(new).is_some());
    }
    lab.sessions.release_all();
    assert_eq!(
        lab.world.sentinel_hits(),
        Vec::<String>::new(),
        "after relock"
    );
    assert_eq!(
        lab.world
            .count("SELECT COUNT(*) FROM memories_fts WHERE memories_fts MATCH 'sentinel'")
            .await,
        0
    );
}

#[tokio::test]
async fn moving_in_with_only_the_password_needs_no_session_and_seals_the_memory() {
    let lab = Lab::protected().await;
    lab.unlock().await;
    let (_, moved) = move_everything_out(&lab).await;
    lab.sessions.release_all();
    let new_ids: Vec<String> = moved.iter().map(|(_, new)| new.clone()).collect();
    let key = unlock_key_only(&lab.world.pool, &lab.vault_id, VAULT_PASSWORD)
        .await
        .unwrap();

    let result = move_in_with_key(&lab.ctx(), &lab.sessions, &key, &new_ids)
        .await
        .unwrap();

    assert_eq!(result.projected.len(), KINDS.len());
    assert!(lab.sessions.get(&lab.vault_id, None).is_err());
    assert_eq!(lab.world.sentinel_hits(), Vec::<String>::new());
    let reopened = lab.unlock().await;
    for (_, new) in &moved {
        assert!(reopened.projection.get(new).is_some());
    }
}

#[tokio::test]
async fn a_memory_that_is_already_protected_cannot_be_moved_in() {
    let lab = Lab::protected().await;
    lab.unlock().await;
    let key = unlock_key_only(&lab.world.pool, &lab.vault_id, VAULT_PASSWORD)
        .await
        .unwrap();

    let result = move_in_with_key(&lab.ctx(), &lab.sessions, &key, &[lab.memory_id("note")]).await;

    assert!(matches!(result, Err(SessionError::NotFound(_))));
    assert_eq!(lab.world.sentinel_hits(), Vec::<String>::new());
}

#[tokio::test]
async fn moving_between_two_protected_spaces_re_encrypts_without_sharing_a_password() {
    let lab = Lab::protected().await;
    let first = lab.unlock().await;
    let second_id = second_vault(&lab, "second synthetic password").await;
    let second = unlock_space(
        &lab.sessions,
        &lab.world.pool,
        &second_id,
        "second synthetic password",
    )
    .await
    .unwrap();
    let ids: Vec<String> = KINDS.iter().map(|kind| lab.memory_id(kind)).collect();
    let source_bytes = file_bytes_by_title(&first, &lab).await;

    let outcome = move_between_spaces(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        Some(first.epoch),
        &second_id,
        Some(second.epoch),
        &ids,
    )
    .await
    .unwrap();

    assert_eq!(outcome.moved.len(), KINDS.len());
    let source_now = lab.sessions.get(&lab.vault_id, None).unwrap();
    let target_now = lab.sessions.get(&second_id, None).unwrap();
    let context = MediaContext {
        attachments_dir: &lab.world.dirs.attachments,
    };
    for (old, new) in &outcome.moved {
        assert!(source_now.projection.get(old).is_none());
        assert!(target_now.projection.get(old).is_none());
        let moved = target_now.projection.get(new).unwrap();
        assert_eq!(moved.aggregate.space_memberships[0].space_id, second_id);
        let title = moved.aggregate.memory.title.clone().unwrap();
        for media_id in moved.media_ids.values() {
            let slice = target_now
                .read_media(&context, media_id, None)
                .await
                .unwrap();
            assert!(source_bytes[&title].contains(&slice.bytes.to_vec()));
        }
    }
    assert_eq!(
        lab.world.sentinel_hits(),
        Vec::<String>::new(),
        "while unlocked"
    );

    lab.sessions.release_all();
    assert_eq!(
        lab.world.sentinel_hits(),
        Vec::<String>::new(),
        "after relock"
    );
    let wrong = unlock_space(&lab.sessions, &lab.world.pool, &second_id, VAULT_PASSWORD).await;
    assert!(matches!(wrong, Err(SessionError::WrongPassword)));
    let reopened = unlock_space(
        &lab.sessions,
        &lab.world.pool,
        &second_id,
        "second synthetic password",
    )
    .await
    .unwrap();
    assert_eq!(reopened.projection.len(), KINDS.len());
}

async fn file_bytes_by_title(
    session: &std::sync::Arc<crate::vault_session::Session>,
    lab: &Lab,
) -> BTreeMap<String, Vec<Vec<u8>>> {
    let context = MediaContext {
        attachments_dir: &lab.world.dirs.attachments,
    };
    let mut out = BTreeMap::new();
    for memory in session.projection.list() {
        let mut files = Vec::new();
        for media_id in memory.media_ids.values() {
            let slice = session.read_media(&context, media_id, None).await.unwrap();
            files.push(slice.bytes.to_vec());
        }
        out.insert(
            memory.aggregate.memory.title.clone().unwrap_or_default(),
            files,
        );
    }
    out
}

#[tokio::test]
async fn moving_into_the_same_space_is_refused() {
    let lab = Lab::protected().await;
    lab.unlock().await;

    let result = move_between_spaces(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        None,
        &lab.vault_id,
        None,
        &[lab.memory_id("note")],
    )
    .await;

    assert!(result.is_err());
    assert!(lab
        .current()
        .projection
        .get(&lab.memory_id("note"))
        .is_some());
}

#[tokio::test]
async fn a_named_plain_destination_is_committed_with_the_move_or_changes_nothing() {
    use crate::vault_write::move_out_to_space;
    let lab = Lab::protected().await;
    let source = lab.unlock().await;
    let id = lab.memory_id("note");
    let original_blobs = lab.blob_count().await;
    let ctx = lab.ctx();
    let invalid = move_out_to_space(
        &ctx,
        &lab.sessions,
        &lab.vault_id,
        Some(source.epoch),
        std::slice::from_ref(&id),
        Some("missing"),
    )
    .await;
    assert!(matches!(
        invalid,
        Err(SessionError::NotFound("destination space"))
    ));
    assert!(lab.current().projection.get(&id).is_some());
    assert_eq!(lab.blob_count().await, original_blobs);
    assert!(lab.world.sentinel_hits().is_empty());

    sqlx::query(
        "INSERT INTO spaces (id, slug, name) VALUES ('destination', 'destination', 'Destination')",
    )
    .execute(&lab.world.pool)
    .await
    .unwrap();
    let moved = move_out_to_space(
        &ctx,
        &lab.sessions,
        &lab.vault_id,
        Some(source.epoch),
        std::slice::from_ref(&id),
        Some("destination"),
    )
    .await
    .unwrap();
    let membership: String =
        sqlx::query_scalar("SELECT space_id FROM space_memories WHERE memory_id = ?")
            .bind(&moved.moved[0].1)
            .fetch_one(&lab.world.pool)
            .await
            .unwrap();
    assert_eq!(membership, "destination");
    assert!(lab.current().projection.get(&id).is_none());
}

#[tokio::test]
async fn a_bulk_move_to_a_locked_vault_keeps_its_projection_private() {
    use crate::vault_write::move_to_locked_space;
    let lab = Lab::protected().await;
    let source = lab.unlock().await;
    let password = "locked transfer fixture";
    let target_id = second_vault(&lab, password).await;
    assert!(matches!(
        unlock_key_only(&lab.world.pool, &target_id, "wrong password").await,
        Err(SessionError::WrongPassword)
    ));
    let key = unlock_key_only(&lab.world.pool, &target_id, password)
        .await
        .unwrap();
    let ids = [lab.memory_id("note"), lab.memory_id("image")];
    let moved = move_to_locked_space(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        source.epoch,
        key,
        &ids,
    )
    .await
    .unwrap();
    assert_eq!(moved.moved.len(), 2);
    assert!(lab.sessions.get(&target_id, None).is_err());
    assert!(ids
        .iter()
        .all(|id| lab.current().projection.get(id).is_none()));
    assert!(lab.world.sentinel_hits().is_empty());
    let target = unlock_space(&lab.sessions, &lab.world.pool, &target_id, password)
        .await
        .unwrap();
    assert!(moved
        .moved
        .iter()
        .all(|(_, id)| target.projection.get(id).is_some()));
}
