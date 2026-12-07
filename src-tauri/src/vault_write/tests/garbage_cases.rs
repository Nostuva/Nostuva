use std::time::Duration;

use sha2::{Digest, Sha256};

use super::lab::{blank, memory_in, upload_file, with_file, Lab};
use crate::commands::spaces::protect::tests::fixture::s;
use crate::testing::png_of;
use crate::vault::{
    blob_ids, open_memory, put_blob, put_object_manifest, seal_memory, BlobId, ObjectId,
    SealedMemory, SpaceId, SpaceKeyDescriptor,
};
use crate::vault_files;
use crate::vault_session::{card_view, Lineage, MediaContext, Session};
use crate::vault_write::commit::{publish_staged, store, Prepared};
use crate::vault_write::files::seal_portable;
use crate::vault_write::garbage::apply_plan;
use crate::vault_write::header::{successor_header, Content};
use crate::vault_write::{
    collect_garbage, collect_garbage_aged, create_memory, delete_trashed, plan_garbage,
    save_memory, trash_memories, MemoryDraft, Retention,
};

fn content_hash_of(aggregate: &crate::aggregate::MemoryAggregateV1) -> String {
    hex::encode(Sha256::digest(
        crate::aggregate::Package::encode(aggregate).unwrap(),
    ))
}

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

async fn retitle(lab: &Lab, id: &str, title: &str) {
    let mut aggregate = memory_in(&lab.current(), id);
    aggregate.memory.title = Some(s(title));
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

async fn versions_of(lab: &Lab, id: &str) -> usize {
    let key = lab.current().key();
    let mut conn = lab.world.pool.acquire().await.unwrap();
    let mut count = 0;
    for blob_id in blob_ids(&mut conn, key.space_id()).await.unwrap() {
        let bytes = crate::vault::get_blob(&mut conn, blob_id)
            .await
            .unwrap()
            .unwrap();
        if open_memory(&key, &bytes).is_ok_and(|memory| memory.header.memory_id == id) {
            count += 1;
        }
    }
    count
}

async fn object_rows(lab: &Lab) -> Vec<String> {
    sqlx::query_scalar("SELECT object_id FROM vault_objects ORDER BY object_id")
        .fetch_all(&lab.world.pool)
        .await
        .unwrap()
}

fn object_file_exists(lab: &Lab, object_id: &str) -> bool {
    vault_files::object_path(&lab.world.dirs.attachments, object_id)
        .unwrap()
        .exists()
}

async fn collect_all(lab: &Lab) -> crate::vault_write::Collected {
    collect_garbage_aged(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        None,
        Duration::ZERO,
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn superseded_versions_go_while_the_head_keeps_its_shared_file_and_thumbnail() {
    let lab = Lab::protected().await;
    lab.unlock().await;
    let id = create_photo(&lab, &png_of(640, 480)).await;
    for round in 0..3 {
        retitle(&lab, &id, &format!("round-{round}")).await;
    }
    assert_eq!(versions_of(&lab, &id).await, 4);
    let objects_before = object_rows(&lab).await;

    let collected = collect_all(&lab).await;

    assert_eq!(versions_of(&lab, &id).await, 1);
    assert_eq!(collected.removed_blobs.len(), 3);
    assert!(collected.removed_objects.is_empty());
    assert_eq!(object_rows(&lab).await, objects_before);
    let current = lab.current();
    let attachment = card_view(current.projection.get(&id).unwrap())
        .attachments
        .remove(0);
    for media_id in [attachment.id, attachment.thumbnail_id.unwrap()] {
        current
            .read_media(&media_context(&lab), &media_id, None)
            .await
            .unwrap();
    }
    let reopened = lab.reopened().await;
    assert_eq!(
        reopened.projection.get(&id).unwrap().aggregate.memory.title,
        Some(s("round-2"))
    );
}

#[tokio::test]
async fn a_replaced_file_and_its_thumbnail_are_removed_from_the_database_and_the_disk() {
    let lab = Lab::protected().await;
    let session = lab.unlock().await;
    let id = create_photo(&lab, &png_of(640, 480)).await;
    let old_refs: Vec<String> = lab
        .current()
        .projection
        .get(&id)
        .unwrap()
        .lineage
        .object_refs
        .iter()
        .map(|r| r.object_id.to_hex())
        .collect();
    assert_eq!(old_refs.len(), 2);
    let replacement =
        upload_file(&lab, &session, "other.png", "image/png", &png_of(320, 240)).await;
    let mut aggregate = memory_in(&lab.current(), &id);
    aggregate.files.clear();
    aggregate.attachments.clear();
    let aggregate = with_file(aggregate, &replacement);
    save_memory(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        None,
        MemoryDraft {
            aggregate,
            new_files: vec![replacement],
            tag_spellings: Vec::new(),
        },
    )
    .await
    .unwrap();
    for object_id in &old_refs {
        assert!(object_file_exists(&lab, object_id));
    }

    let collected = collect_all(&lab).await;

    for object_id in &old_refs {
        assert!(!object_file_exists(&lab, object_id), "{object_id}");
        assert!(!object_rows(&lab).await.contains(object_id));
    }
    assert_eq!(collected.removed_objects.len(), 2);
    let current = lab.current();
    let attachment = card_view(current.projection.get(&id).unwrap())
        .attachments
        .remove(0);
    current
        .read_media(&media_context(&lab), &attachment.id, None)
        .await
        .unwrap();
}

struct Branch {
    ancestor: Lineage,
}

async fn remote_branch_with_file(lab: &Lab, id: &str, ancestor: &Lineage) -> (String, Vec<String>) {
    let session = lab.current();
    let key = session.key();
    let file = upload_file(lab, &session, "remote.png", "image/png", &png_of(256, 256)).await;
    let (record, references, staged) = seal_portable(lab.ctx().attachments(), &key, file)
        .await
        .unwrap();
    let mut aggregate = memory_in(&session, id);
    aggregate.files = vec![record];
    aggregate.attachments = vec![crate::aggregate::AttachmentRecord {
        content_hash: aggregate.files[0].content_hash.clone(),
        position: Some(0),
        created_at: 1,
    }];
    aggregate.memory.title = Some(s("remote-title"));
    aggregate.memory.updated_at += 1;
    let content_hash = content_hash_of(&aggregate);
    let remote_device = crate::sync::versions::DeviceId::parse("remote-device-b").unwrap();
    let header = successor_header(
        &remote_device,
        id,
        Some(ancestor),
        Content::Live {
            content_hash,
            object_refs: references.clone(),
        },
        aggregate.memory.updated_at,
        crate::vault_write::now_ms(),
    )
    .unwrap();
    let blob = seal_memory(
        &key,
        &SealedMemory {
            header,
            aggregate: Some(aggregate),
        },
    )
    .unwrap();
    let prepared = Prepared {
        blobs: vec![blob.bytes],
        objects: staged,
        private_spaces: Default::default(),
    };
    let mut conn = lab.world.pool.acquire().await.unwrap();
    store(&mut conn, &prepared).await.unwrap();
    publish_staged(lab.ctx().attachments(), &prepared.objects).unwrap();
    (
        blob.blob_id.to_hex(),
        references.iter().map(|r| r.object_id.to_hex()).collect(),
    )
}

#[tokio::test]
async fn both_heads_of_a_conflict_keep_their_versions_and_objects_until_one_is_chosen() {
    let lab = Lab::protected().await;
    lab.unlock().await;
    let id = create_photo(&lab, &png_of(640, 480)).await;
    let branch = Branch {
        ancestor: lab.current().projection.get(&id).unwrap().lineage.clone(),
    };
    retitle(&lab, &id, "local-title").await;
    let (remote_blob, remote_objects) = remote_branch_with_file(&lab, &id, &branch.ancestor).await;
    let session = lab.reopened().await;
    assert!(session.projection.get(&id).unwrap().conflicted);
    let versions_before = versions_of(&lab, &id).await;
    assert_eq!(versions_before, 3);

    let collected = collect_all(&lab).await;

    assert_eq!(
        collected.removed_blobs.len(),
        1,
        "only the shared ancestor is superseded"
    );
    assert!(!collected
        .removed_blobs
        .iter()
        .any(|b| b.to_hex() == remote_blob));
    for object_id in &remote_objects {
        assert!(object_file_exists(&lab, object_id));
        assert!(object_rows(&lab).await.contains(object_id));
    }
    let reopened = lab.reopened().await;
    assert!(reopened.projection.get(&id).unwrap().conflicted);

    choose_local(&lab, &reopened, &id).await;
    let resolved = collect_all(&lab).await;
    assert_eq!(versions_of(&lab, &id).await, 1);
    assert!(resolved.removed_blobs.len() >= 2);
    assert!(!lab.reopened().await.projection.get(&id).unwrap().conflicted);
}

#[tokio::test]
async fn a_delete_keeps_only_the_tombstone_and_frees_the_files() {
    let lab = Lab::protected().await;
    lab.unlock().await;
    let id = create_photo(&lab, &png_of(640, 480)).await;
    let refs: Vec<String> = lab
        .current()
        .projection
        .get(&id)
        .unwrap()
        .lineage
        .object_refs
        .iter()
        .map(|r| r.object_id.to_hex())
        .collect();
    let doomed = [id.clone()];
    trash_memories(&lab.ctx(), &lab.sessions, &lab.vault_id, None, &doomed)
        .await
        .unwrap();
    delete_trashed(&lab.ctx(), &lab.sessions, &lab.vault_id, None, &doomed)
        .await
        .unwrap();

    collect_all(&lab).await;

    assert_eq!(versions_of(&lab, &id).await, 1);
    for object_id in &refs {
        assert!(!object_file_exists(&lab, object_id));
    }
    assert!(lab.reopened().await.projection.get(&id).is_none());
}

#[tokio::test]
async fn an_unreadable_blob_stops_the_removal_of_objects_but_not_of_obsolete_versions() {
    let lab = Lab::protected().await;
    lab.unlock().await;
    let id = create_photo(&lab, &png_of(640, 480)).await;
    retitle(&lab, &id, "again").await;
    let space_id = SpaceId::parse(&lab.vault_id).unwrap();
    let (_, foreign_key) = SpaceKeyDescriptor::create_for(
        space_id,
        "a different password",
        crate::commands::spaces::protect::tests::fixture::cheap_kdf(),
    )
    .unwrap();
    let foreign = {
        let mut aggregate = blank("note");
        aggregate.memory.id = "foreign-memory".to_string();
        let header = successor_header(
            &crate::sync::versions::DeviceId::parse("remote-device-b").unwrap(),
            "foreign-memory",
            None,
            Content::Live {
                content_hash: content_hash_of(&aggregate),
                object_refs: Vec::new(),
            },
            1,
            1,
        )
        .unwrap();
        seal_memory(
            &foreign_key,
            &SealedMemory {
                header,
                aggregate: Some(aggregate),
            },
        )
        .unwrap()
    };
    let stray = lab_stray_object(&lab).await;
    let mut conn = lab.world.pool.acquire().await.unwrap();
    put_blob(&mut conn, &foreign.bytes).await.unwrap();
    drop(conn);

    let collected = collect_all(&lab).await;

    assert!(!collected.objects_were_swept);
    assert!(collected.removed_objects.is_empty());
    assert!(object_rows(&lab).await.contains(&stray));
    assert_eq!(collected.removed_blobs.len(), 1);
    let mut conn = lab.world.pool.acquire().await.unwrap();
    assert!(blob_ids(&mut conn, space_id)
        .await
        .unwrap()
        .contains(&foreign.blob_id));
}

async fn lab_stray_object(lab: &Lab) -> String {
    let session = lab.current();
    let file = upload_file(
        lab,
        &session,
        "stray.bin",
        "application/octet-stream",
        b"stray bytes",
    )
    .await;
    let crate::vault_write::Original::Presealed(sealed) = &file.original else {
        unreachable!("uploads are presealed");
    };
    let object = &sealed.original.object;
    let mut conn = lab.world.pool.acquire().await.unwrap();
    put_object_manifest(&mut conn, &object.header, &object.digest)
        .await
        .unwrap();
    drop(conn);
    publish_staged(lab.ctx().attachments(), std::slice::from_ref(object)).unwrap();
    sealed.original.reference.object_id.to_hex()
}

#[tokio::test]
async fn an_object_without_a_version_survives_the_default_retention_and_goes_when_it_is_old() {
    let lab = Lab::protected().await;
    lab.unlock().await;
    let stray = lab_stray_object(&lab).await;

    let young = collect_garbage(&lab.ctx(), &lab.sessions, &lab.vault_id, None)
        .await
        .unwrap();
    assert!(young.removed_objects.is_empty());
    assert!(object_rows(&lab).await.contains(&stray));

    let old = collect_all(&lab).await;
    assert_eq!(
        old.removed_objects
            .iter()
            .map(|o| o.to_hex())
            .collect::<Vec<_>>(),
        vec![stray.clone()]
    );
    assert!(!object_file_exists(&lab, &stray));
}

#[tokio::test]
async fn files_without_a_manifest_are_swept_only_when_they_are_old() {
    let lab = Lab::protected().await;
    lab.unlock().await;
    let orphan = ObjectId::random().to_hex();
    let path = vault_files::object_path(&lab.world.dirs.attachments, &orphan).unwrap();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, b"ciphertext of a transfer that never finished").unwrap();

    let young = collect_garbage(&lab.ctx(), &lab.sessions, &lab.vault_id, None)
        .await
        .unwrap();
    assert_eq!(young.removed_orphan_files, 0);
    assert!(path.exists());

    let old = collect_all(&lab).await;
    assert_eq!(old.removed_orphan_files, 1);
    assert!(!path.exists());
}

#[tokio::test]
async fn nothing_is_removed_once_the_space_is_locked_again() {
    let lab = Lab::protected().await;
    let session: std::sync::Arc<Session> = lab.unlock().await;
    let id = create_photo(&lab, &png_of(320, 240)).await;
    retitle(&lab, &id, "again").await;
    let blobs_before = lab.blob_count().await;
    lab.sessions.release_all();

    let outcome = collect_garbage_aged(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        Some(session.epoch),
        Duration::ZERO,
    )
    .await;

    assert!(outcome.is_err());
    assert_eq!(lab.blob_count().await, blobs_before);
}

#[tokio::test]
async fn a_blob_that_arrives_between_planning_and_applying_cancels_the_removal() {
    let lab = Lab::protected().await;
    lab.unlock().await;
    let id = create_photo(&lab, &png_of(320, 240)).await;
    retitle(&lab, &id, "again").await;
    let session = lab.current();
    let key = session.key();
    let ctx = lab.ctx();
    let retention = Retention {
        attachments: ctx.attachments(),
        unreferenced_min_age: Duration::ZERO,
    };
    let mut conn = lab.world.pool.acquire().await.unwrap();
    let plan = plan_garbage(&mut conn, &key, &retention).await.unwrap();
    assert!(!plan.obsolete_blobs.is_empty());
    let blobs_before = lab.blob_count().await;

    let late_arrival = {
        let header = successor_header(
            &crate::sync::versions::DeviceId::parse("remote-device-b").unwrap(),
            "late-memory",
            None,
            Content::Tombstone,
            1,
            1,
        )
        .unwrap();
        seal_memory(
            &key,
            &SealedMemory {
                header,
                aggregate: None,
            },
        )
        .unwrap()
    };
    put_blob(&mut conn, &late_arrival.bytes).await.unwrap();
    sqlx::query("BEGIN IMMEDIATE")
        .execute(&mut *conn)
        .await
        .unwrap();
    let outcome = apply_plan(&mut conn, &key, &plan, &|| Ok(()))
        .await
        .unwrap();
    sqlx::query("ROLLBACK").execute(&mut *conn).await.unwrap();

    assert!(outcome.is_none());
    assert_eq!(lab.blob_count().await, blobs_before + 1);
}

#[tokio::test]
async fn the_signed_list_names_exactly_the_removed_versions_in_order() {
    let lab = Lab::protected().await;
    lab.unlock().await;
    let id = create_photo(&lab, &png_of(320, 240)).await;
    for round in 0..3 {
        retitle(&lab, &id, &format!("list-{round}")).await;
    }
    let before: Vec<BlobId> = {
        let mut conn = lab.world.pool.acquire().await.unwrap();
        blob_ids(&mut conn, SpaceId::parse(&lab.vault_id).unwrap())
            .await
            .unwrap()
    };

    let collected = collect_all(&lab).await;

    let list = collected.gc_list(SpaceId::parse(&lab.vault_id).unwrap());
    assert_eq!(list.obsolete_blobs.len(), 3);
    assert!(list.obsolete_blobs.windows(2).all(|pair| pair[0] < pair[1]));
    assert!(list.obsolete_blobs.iter().all(|blob| before.contains(blob)));
}

async fn choose_local(lab: &Lab, session: &Session, id: &str) {
    crate::vault_conflicts::detect_on_unlock(&lab.world.pool, &lab.device, session)
        .await
        .unwrap();
    let entry = crate::vault_conflicts::list_protected(&lab.world.pool, &lab.sessions, &lab.device)
        .await
        .unwrap()
        .into_iter()
        .find(|entry| entry.memory_id.as_deref() == Some(id))
        .expect("the conflict is listed");
    crate::vault_write::resolve_protected(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        None,
        crate::sync::resolution::Pick {
            conflict_id: &entry.conflict_id,
            expected_local: &entry.mine.as_ref().unwrap().version_id,
            expected_remote: &entry.theirs.as_ref().unwrap().version_id,
            choice: crate::sync::resolution::Choice::Mine,
        },
    )
    .await
    .unwrap();
}
