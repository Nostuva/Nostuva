use std::collections::BTreeSet;

use super::lab::{blank, upload_file, with_file, Lab, KINDS};
use crate::testing::png_of;
use crate::trash::{list_trash, trash_count};
use crate::vault::{blob_ids, get_blob, open_memory, SpaceId};
use crate::vault_files;
use crate::vault_session::{card_view, space_view, trashed_views, MediaContext, SessionError};
#[cfg(debug_assertions)]
use crate::vault_write::age_trash_for_dev;
use crate::vault_write::{
    create_memory, delete_trashed, now_ms, purge_expired, restore_memories, tidy_after_unlock,
    trash_memories, MemoryDraft, TRASH_RETENTION_MS,
};

const DAY_MS: i64 = 86_400_000;

fn media_context(lab: &Lab) -> MediaContext<'_> {
    MediaContext {
        attachments_dir: &lab.world.dirs.attachments,
    }
}

async fn create_photo(lab: &Lab, png: &[u8]) -> String {
    let session = lab.current();
    let file = upload_file(lab, &session, "photo.png", "image/png", png).await;
    let aggregate = with_file(blank("image"), &file);
    create_memory(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        None,
        MemoryDraft {
            aggregate,
            new_files: vec![file],
            tag_spellings: Vec::new(),
        },
    )
    .await
    .unwrap()
    .memory_ids
    .remove(0)
}

async fn trash(lab: &Lab, ids: &[String]) {
    trash_memories(&lab.ctx(), &lab.sessions, &lab.vault_id, None, ids)
        .await
        .unwrap();
}

async fn object_rows(lab: &Lab) -> Vec<String> {
    sqlx::query_scalar("SELECT object_id FROM vault_objects ORDER BY object_id")
        .fetch_all(&lab.world.pool)
        .await
        .unwrap()
}

fn object_files(lab: &Lab) -> Vec<String> {
    let mut ids = vault_files::published_object_ids(&lab.world.dirs.attachments).unwrap();
    ids.sort();
    ids
}

async fn versions_of(lab: &Lab, id: &str) -> (usize, usize) {
    let key = lab.current().key();
    let mut conn = lab.world.pool.acquire().await.unwrap();
    let space = SpaceId::parse(&lab.vault_id).unwrap();
    let (mut live, mut tombstones) = (0, 0);
    for blob_id in blob_ids(&mut conn, space).await.unwrap() {
        let bytes = get_blob(&mut conn, blob_id).await.unwrap().unwrap();
        if let Ok(memory) = open_memory(&key, &bytes) {
            if memory.header.memory_id == id {
                if memory.header.tombstone {
                    tombstones += 1;
                } else {
                    live += 1;
                }
            }
        }
    }
    (live, tombstones)
}

#[tokio::test]
async fn trashing_every_kind_hides_it_but_keeps_it_sealed() {
    let lab = Lab::protected().await;
    lab.unlock().await;
    let ids: Vec<String> = KINDS.iter().map(|kind| lab.memory_id(kind)).collect();
    let before = lab.current();
    let titles: Vec<String> = ids
        .iter()
        .map(|id| {
            before
                .projection
                .get(id)
                .unwrap()
                .aggregate
                .memory
                .title
                .clone()
                .unwrap()
        })
        .collect();
    for (id, title) in ids.iter().zip(&titles) {
        assert!(
            before
                .projection
                .search(title)
                .iter()
                .any(|(hit, _)| &hit.aggregate.memory.id == id),
            "{title} is searchable before it is trashed"
        );
    }
    let blobs_before = lab.blob_count().await;
    let carried_trash = before.projection.trashed_len();
    let objects_before = object_rows(&lab).await;
    let ordinary_before = list_trash(&lab.world.pool).await.unwrap().len();
    let ordinary_count_before = trash_count(&lab.world.pool).await.unwrap();
    let memories_before = lab.world.count("SELECT COUNT(*) FROM memories").await;

    let outcome = trash_memories(&lab.ctx(), &lab.sessions, &lab.vault_id, None, &ids)
        .await
        .unwrap();

    assert_eq!(outcome.memory_ids.len(), KINDS.len());
    let now = lab.current();
    for (id, title) in ids.iter().zip(&titles) {
        assert!(now.projection.get(id).is_none(), "{id} left the space");
        assert!(
            now.projection.search(title).is_empty(),
            "{title} is not searchable"
        );
        assert!(now
            .projection
            .get_trashed(id)
            .unwrap()
            .aggregate
            .memory
            .deleted_at
            .is_some());
    }
    let view = space_view(&now);
    assert!(view.memories.iter().all(|card| !ids.contains(&card.id)));
    assert_eq!(view.trashed_count, carried_trash + KINDS.len());
    assert_eq!(trashed_views(&now).len(), carried_trash + KINDS.len());
    assert_eq!(lab.blob_count().await, blobs_before + KINDS.len() as i64);
    assert_eq!(object_rows(&lab).await, objects_before);
    assert_eq!(
        list_trash(&lab.world.pool).await.unwrap().len(),
        ordinary_before
    );
    assert_eq!(
        trash_count(&lab.world.pool).await.unwrap(),
        ordinary_count_before
    );
    assert_eq!(
        lab.world.count("SELECT COUNT(*) FROM memories").await,
        memories_before
    );
    assert_eq!(
        lab.world.sentinel_hits(),
        Vec::<String>::new(),
        "while unlocked"
    );

    let reopened = lab.reopened().await;
    assert_eq!(
        reopened.projection.trashed_len(),
        carried_trash + KINDS.len()
    );
    for id in &ids {
        assert!(reopened.projection.get(id).is_none());
    }
    lab.sessions.release_all();
    assert_eq!(
        lab.world.sentinel_hits(),
        Vec::<String>::new(),
        "after relock"
    );
}

#[tokio::test]
async fn a_locked_vault_never_exposes_trashed_titles() {
    let lab = Lab::protected().await;
    lab.unlock().await;
    let ids = vec![lab.memory_id("note"), lab.memory_id("link")];
    let titles: Vec<String> = ids
        .iter()
        .map(|id| {
            lab.current()
                .projection
                .get(id)
                .unwrap()
                .aggregate
                .memory
                .title
                .clone()
                .unwrap()
        })
        .collect();
    trash(&lab, &ids).await;
    lab.sessions.release_all();

    assert!(matches!(
        lab.sessions.get(&lab.vault_id, None),
        Err(SessionError::Locked)
    ));
    assert_eq!(lab.world.sentinel_hits(), Vec::<String>::new());
    for title in &titles {
        let hits = lab
            .world
            .count(&format!(
                "SELECT COUNT(*) FROM memories WHERE title = '{}' OR body LIKE '%{}%'",
                title.replace('\'', "''"),
                title.replace('\'', "''")
            ))
            .await;
        assert_eq!(hits, 0, "{title} is not in any plaintext table");
    }
    assert!(list_trash(&lab.world.pool)
        .await
        .unwrap()
        .iter()
        .all(|item| item.title.as_ref().is_none_or(|t| !titles.contains(t))));
}

#[tokio::test]
async fn restoring_returns_the_memory_with_its_image() {
    let lab = Lab::protected().await;
    lab.unlock().await;
    let png = png_of(64, 48);
    let id = create_photo(&lab, &png).await;
    let live_before = lab.current().projection.len();
    let carried_trash = lab.current().projection.trashed_len();
    let original = lab.current().projection.get(&id).unwrap().aggregate.clone();
    trash(&lab, &[id.clone()]).await;
    assert_eq!(lab.current().projection.len(), live_before - 1);

    restore_memories(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        None,
        &[id.clone()],
    )
    .await
    .unwrap();

    for session in [lab.current(), lab.reopened().await] {
        let projected = session.projection.get(&id).unwrap();
        assert_eq!(session.projection.len(), live_before);
        assert_eq!(session.projection.trashed_len(), carried_trash);
        assert_eq!(projected.aggregate.memory.deleted_at, None);
        assert_eq!(projected.aggregate.memory.title, original.memory.title);
        assert_eq!(
            projected.aggregate.memory.created_at,
            original.memory.created_at
        );
        let card = card_view(projected);
        assert_eq!(card.attachments.len(), 1);
        let media_id = projected.media_ids.values().next().unwrap();
        let slice = session
            .read_media(&media_context(&lab), media_id, None)
            .await
            .unwrap();
        assert_eq!(&slice.bytes[..], &png[..]);
    }
}

#[tokio::test]
async fn a_trashed_image_can_still_be_read_inside_the_unlocked_vault() {
    let lab = Lab::protected().await;
    lab.unlock().await;
    let png = png_of(64, 48);
    let id = create_photo(&lab, &png).await;
    trash(&lab, &[id.clone()]).await;

    for session in [lab.current(), lab.reopened().await] {
        let projected = session.projection.get_trashed(&id).unwrap();
        let media_id = projected.media_ids.values().next().unwrap();
        let slice = session
            .read_media(&media_context(&lab), media_id, None)
            .await
            .unwrap();
        assert_eq!(&slice.bytes[..], &png[..]);
    }
}

#[tokio::test]
async fn delete_now_seals_a_tombstone_and_leaves_no_orphan_objects_or_rows() {
    let lab = Lab::protected().await;
    lab.unlock().await;
    let objects_before = object_rows(&lab).await;
    let files_before = object_files(&lab);
    assert_eq!(objects_before, files_before);
    let id = create_photo(&lab, &png_of(640, 480)).await;
    let added: BTreeSet<String> = object_rows(&lab)
        .await
        .into_iter()
        .filter(|object| !objects_before.contains(object))
        .collect();
    assert!(!added.is_empty());
    trash(&lab, &[id.clone()]).await;
    assert_eq!(versions_of(&lab, &id).await.1, 0);

    delete_trashed(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        None,
        &[id.clone()],
    )
    .await
    .unwrap();

    assert_eq!(versions_of(&lab, &id).await, (0, 1));
    let rows = object_rows(&lab).await;
    assert_eq!(rows, objects_before, "SELECT object_id FROM vault_objects");
    assert_eq!(
        object_files(&lab),
        rows,
        "published object files match the rows"
    );
    for object in &added {
        assert!(
            !vault_files::object_path(&lab.world.dirs.attachments, object)
                .unwrap()
                .exists()
        );
    }
    let current = lab.current();
    assert!(current.projection.get(&id).is_none());
    assert!(current.projection.get_trashed(&id).is_none());
    assert!(current
        .media_table()
        .keys()
        .all(|media| !added.contains(media)));
    let reopened = lab.reopened().await;
    assert!(reopened.projection.get_trashed(&id).is_none());
    assert_eq!(lab.world.sentinel_hits(), Vec::<String>::new());
}

#[tokio::test]
async fn delete_now_and_restore_only_accept_what_is_in_the_trash() {
    let lab = Lab::protected().await;
    lab.unlock().await;
    let id = lab.memory_id("note");
    let blobs_before = lab.blob_count().await;

    let deleted = delete_trashed(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        None,
        &[id.clone()],
    )
    .await;
    let restored = restore_memories(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        None,
        &[id.clone()],
    )
    .await;
    trash(&lab, &[id.clone()]).await;
    let trashed_twice = trash_memories(&lab.ctx(), &lab.sessions, &lab.vault_id, None, &[id]).await;

    assert!(matches!(deleted, Err(SessionError::NotFound(_))));
    assert!(matches!(restored, Err(SessionError::NotFound(_))));
    assert!(matches!(trashed_twice, Err(SessionError::NotFound(_))));
    assert_eq!(lab.blob_count().await, blobs_before + 1);
}

#[tokio::test]
async fn one_missing_id_leaves_a_bulk_trash_untouched() {
    let lab = Lab::protected().await;
    lab.unlock().await;
    let ids = vec![lab.memory_id("note"), "no-such-memory".to_string()];
    let blobs_before = lab.blob_count().await;
    let carried_trash = lab.current().projection.trashed_len();

    let outcome = trash_memories(&lab.ctx(), &lab.sessions, &lab.vault_id, None, &ids).await;

    assert!(outcome.is_err());
    assert_eq!(lab.blob_count().await, blobs_before);
    assert_eq!(lab.current().projection.trashed_len(), carried_trash);
}

#[tokio::test]
async fn unlock_purges_what_stayed_in_the_trash_for_thirty_days() {
    let lab = Lab::protected().await;
    lab.unlock().await;
    let png = png_of(640, 480);
    let objects_before = object_rows(&lab).await;
    let photo = create_photo(&lab, &png).await;
    let kept = lab.memory_id("note");
    let carried: Vec<String> = lab
        .current()
        .projection
        .trashed()
        .map(|memory| memory.aggregate.memory.id.clone())
        .collect();
    trash(&lab, &[photo.clone()]).await;
    let trashed_at = lab
        .current()
        .projection
        .get_trashed(&photo)
        .unwrap()
        .aggregate
        .memory
        .deleted_at
        .unwrap();
    assert!(trashed_at <= now_ms());

    let early = purge_expired(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        None,
        trashed_at + TRASH_RETENTION_MS - DAY_MS,
    )
    .await
    .unwrap();
    assert!(!early.contains(&photo));
    assert!(lab.current().projection.get_trashed(&photo).is_some());

    let tidied = tidy_after_unlock(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        None,
        trashed_at + TRASH_RETENTION_MS + DAY_MS,
    )
    .await
    .unwrap();
    let purged = tidied.purged;

    assert!(purged.contains(&photo));
    assert!(purged.iter().all(|id| id == &photo || carried.contains(id)));
    assert_eq!(versions_of(&lab, &photo).await, (0, 1));
    assert_eq!(object_rows(&lab).await, objects_before);
    assert_eq!(object_files(&lab), objects_before);
    let reopened = lab.reopened().await;
    assert!(reopened.projection.get_trashed(&photo).is_none());
    assert!(reopened.projection.get(&kept).is_some());
}

#[tokio::test]
async fn a_locked_vault_keeps_its_trash_until_the_next_unlock() {
    let lab = Lab::protected().await;
    lab.unlock().await;
    let id = lab.memory_id("note");
    trash(&lab, &[id.clone()]).await;
    lab.sessions.release_all();
    let blobs_while_locked = lab.blob_count().await;

    let purged = purge_expired(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        None,
        now_ms() + 90 * DAY_MS,
    )
    .await;

    assert!(matches!(purged, Err(SessionError::Locked)));
    assert_eq!(lab.blob_count().await, blobs_while_locked);
    let session = lab.unlock().await;
    assert!(session.projection.get_trashed(&id).is_some());
}

#[tokio::test]
async fn memories_trashed_before_protection_arrive_in_the_vault_trash_with_their_files() {
    let trashed_at = now_ms() - 40 * DAY_MS;
    let lab = Lab::protected_after(&[format!(
        "UPDATE memories SET deleted_at = {trashed_at} WHERE type = 'image'"
    )])
    .await;
    let session = lab.unlock().await;

    assert_eq!(session.projection.unreadable_blobs, 0);
    let image = session
        .projection
        .trashed()
        .find(|memory| memory.aggregate.memory.kind == "image")
        .expect("the image that was in Trash before protection");
    assert_eq!(image.aggregate.memory.deleted_at, Some(trashed_at));
    assert!(!image.media_ids.is_empty());
}

#[cfg(debug_assertions)]
#[tokio::test]
async fn the_dev_hook_ages_trash_in_an_unlocked_vault_and_the_next_unlock_purges_it() {
    let lab = Lab::protected().await;
    lab.unlock().await;
    let aged = lab.memory_id("note");
    let fresh = lab.memory_id("link");
    trash(&lab, &[aged.clone()]).await;
    age_trash_for_dev(&lab.ctx(), &lab.sessions, &lab.vault_id, None, 31)
        .await
        .unwrap();
    trash(&lab, &[fresh.clone()]).await;

    let reopened = lab.reopened().await;
    assert!(reopened.projection.get_trashed(&aged).is_some());
    let tidied = tidy_after_unlock(&lab.ctx(), &lab.sessions, &lab.vault_id, None, now_ms())
        .await
        .unwrap();

    assert!(tidied.purged.contains(&aged));
    assert!(!tidied.purged.contains(&fresh));
    let after = lab.reopened().await;
    assert!(after.projection.get_trashed(&aged).is_none());
    assert!(after.projection.get_trashed(&fresh).is_some());
}
