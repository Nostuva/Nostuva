use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use sha2::{Digest, Sha256};
use sqlx::SqlitePool;
use tempfile::TempDir;

use super::*;
use crate::sync::exchange::{collect_garbage, GarbagePolicy, SyncContext};
use crate::sync::versions::DeviceId;
use crate::testing;

const PEER: [u8; 32] = [7; 32];
const PHOTO: &[u8] = b"the same pier at dusk";

struct Library {
    _root: TempDir,
    pool: SqlitePool,
    place: SnapshotPlace,
    config: PathBuf,
}

fn roomy(_: &Path) -> Option<u64> {
    Some(u64::MAX)
}

fn cramped(_: &Path) -> Option<u64> {
    Some(1024)
}

impl Library {
    async fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let pool = testing::migrated_pool_with_history(&root.path().join("live.db")).await;
        let attachments = root.path().join("local/attachments");
        fs::create_dir_all(&attachments).unwrap();
        let mut place = SnapshotPlace::beside(&attachments);
        place.free_space = roomy;
        Self {
            config: root.path().join("config"),
            _root: root,
            pool,
            place,
        }
    }

    async fn with_photo() -> (Self, String) {
        let library = Self::new().await;
        let hash = hex::encode(Sha256::digest(PHOTO));
        let relpath = format!("{}/{}.jpg", &hash[..2], hash);
        let file = library.place.attachments.join(&relpath);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, PHOTO).unwrap();
        testing::insert_memory(&library.pool, "photo", Some("Pier"), None).await;
        sqlx::query(
            "INSERT INTO attachments (id, content_hash, mime_type, byte_size, storage_relpath)
             VALUES ('pier', $1, 'image/jpeg', $2, $3)",
        )
        .bind(&hash)
        .bind(PHOTO.len() as i64)
        .bind(&relpath)
        .execute(&library.pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO memory_attachments (memory_id, attachment_id) VALUES ('photo', 'pier')",
        )
        .execute(&library.pool)
        .await
        .unwrap();
        (library, relpath)
    }

    async fn merges(&self) -> Vec<(String, Option<i64>, String)> {
        sqlx::query_as("SELECT snapshot, merged_at, review_state FROM sync_device_merges")
            .fetch_all(&self.pool)
            .await
            .unwrap()
    }
}

#[tokio::test]
async fn an_empty_library_needs_no_safety_copy() {
    let library = Library::new().await;
    let ready = before_first_pull(&library.pool, &library.place, &PEER, "Pixel").await;
    assert_eq!(ready.unwrap(), Readiness::Ready);
    assert!(list(&library.pool).await.unwrap().is_empty());
    assert_eq!(library.merges().await[0].0, "not_needed");
}

#[tokio::test]
async fn a_safety_copy_is_taken_once_before_the_first_sync() {
    let (library, _) = Library::with_photo().await;
    for _ in 0..2 {
        let ready = before_first_pull(&library.pool, &library.place, &PEER, "Pixel").await;
        assert_eq!(ready.unwrap(), Readiness::Ready);
    }
    let snapshots = list(&library.pool).await.unwrap();
    assert_eq!(snapshots.len(), 1);
    assert_eq!(snapshots[0].device_name, "Pixel");
    assert_eq!(
        snapshots[0].expires_at - snapshots[0].created_at,
        KEEP_FOR_MS
    );
    assert_eq!(
        library.merges().await,
        [("taken".into(), None, "none".into())]
    );
    assert!(note_merged(&library.pool, &PEER).await.unwrap());
    assert!(!note_merged(&library.pool, &PEER).await.unwrap());
    assert_eq!(
        library.merges().await[0].2,
        "none",
        "a device that didn't just join leaves the review to the one that did"
    );
}

#[tokio::test]
async fn only_the_device_that_just_joined_reviews_its_first_merge() {
    const LATER: [u8; 32] = [8; 32];
    let (library, _) = Library::with_photo().await;
    expect_duplicate_review(&library.pool).await.unwrap();
    for peer in [&PEER, &LATER] {
        before_first_pull(&library.pool, &library.place, peer, "Pixel")
            .await
            .unwrap();
        assert!(note_merged(&library.pool, peer).await.unwrap());
    }
    let states: Vec<String> = sqlx::query_scalar(
        "SELECT review_state FROM sync_device_merges ORDER BY device_pub",
    )
    .fetch_all(&library.pool)
    .await
    .unwrap();
    assert_eq!(states, vec!["pending", "none"]);
}

#[tokio::test]
async fn a_device_synced_before_the_update_gets_no_copy_and_no_review() {
    let (library, _) = Library::with_photo().await;
    sqlx::query(
        "INSERT INTO sync_device_merges (device_pub, snapshot) VALUES ($1, 'before_update')",
    )
    .bind(&PEER[..])
    .execute(&library.pool)
    .await
    .unwrap();
    let ready = before_first_pull(&library.pool, &library.place, &PEER, "Pixel").await;
    assert_eq!(ready.unwrap(), Readiness::Ready);
    assert!(list(&library.pool).await.unwrap().is_empty());
    assert!(note_merged(&library.pool, &PEER).await.unwrap());
    assert_eq!(library.merges().await[0].2, "none");
}

#[tokio::test]
async fn no_room_asks_and_skipping_lets_sync_go_on() {
    let (mut library, _) = Library::with_photo().await;
    library.place.free_space = cramped;
    let ready = before_first_pull(&library.pool, &library.place, &PEER, "Pixel").await;
    assert!(matches!(
        ready.unwrap(),
        Readiness::NoRoom {
            available: 1024,
            ..
        }
    ));
    assert!(library.merges().await.is_empty());
    skip(&library.pool, &PEER).await.unwrap();
    let ready = before_first_pull(&library.pool, &library.place, &PEER, "Pixel").await;
    assert_eq!(ready.unwrap(), Readiness::Ready);
    assert!(list(&library.pool).await.unwrap().is_empty());
}

async fn delete_photo_for_good(library: &Library) {
    let vectors = crate::vectors::VectorIndex::new();
    let env = crate::trash::TrashEnv {
        pool: &library.pool,
        attachments_dir: &library.place.attachments,
        vectors: &vectors,
    };
    let ids = vec!["photo".to_string()];
    crate::trash::trash_memories(&library.pool, &ids, 1)
        .await
        .unwrap();
    crate::trash::delete_permanently(&env, crate::trash::Selection::Ids(&ids))
        .await
        .unwrap();
    let left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM attachments")
        .fetch_one(&library.pool)
        .await
        .unwrap();
    assert_eq!(left, 0, "the library no longer names the photo");
}

async fn collect(library: &Library) {
    collect_in(&library.pool, &library.place.attachments).await;
}

async fn collect_in(pool: &SqlitePool, attachments: &Path) {
    let device = DeviceId::parse(&"ab".repeat(32)).unwrap();
    let context = SyncContext::new(pool.clone(), device, attachments.to_path_buf());
    let policy = GarbagePolicy {
        grace: Duration::ZERO,
        unlinked_row_grace: Duration::ZERO,
        ..GarbagePolicy::default()
    };
    collect_garbage(&context, &policy).await.unwrap();
}

#[tokio::test]
async fn a_photo_deleted_for_good_stays_for_the_copy_and_comes_back_with_it() {
    let (library, relpath) = Library::with_photo().await;
    before_first_pull(&library.pool, &library.place, &PEER, "Pixel")
        .await
        .unwrap();
    let copy = library.place.root.join(&list(&library.pool).await.unwrap()[0].id);
    assert!(
        !copy.join("attachments").exists(),
        "a copy is its database; the files stay where they are"
    );
    delete_photo_for_good(&library).await;
    collect(&library).await;
    let file = library.place.attachments.join(&relpath);
    assert_eq!(fs::read(&file).unwrap(), PHOTO, "held for the copy");

    let id = list(&library.pool).await.unwrap()[0].id.clone();
    let staged = prepare_restore(&library.pool, &library.place, &id, &library.config, false)
        .await
        .unwrap();
    assert!(staged.path().join(KEEP_ATTACHMENTS).exists());
    let local = library.place.attachments.parent().unwrap().to_path_buf();
    crate::commands::backup::restore::stage_at(&library.config, staged.path()).unwrap();
    crate::commands::backup::restore::apply_at(&library.config, &local).unwrap();

    let restored = snapshot_pool(&library.config.join("memories.db"))
        .await
        .unwrap();
    let named: String =
        sqlx::query_scalar("SELECT storage_relpath FROM attachments WHERE id = 'pier'")
            .fetch_one(&restored)
            .await
            .unwrap();
    assert_eq!(fs::read(local.join("attachments").join(named)).unwrap(), PHOTO);
    assert_eq!(
        holds::all_relpaths(&restored).await.unwrap(),
        [relpath],
        "the restored library keeps holding the copy's files"
    );
}

#[tokio::test]
async fn an_expired_copy_lets_go_of_files_nothing_else_uses() {
    let (library, relpath) = Library::with_photo().await;
    before_first_pull(&library.pool, &library.place, &PEER, "Pixel")
        .await
        .unwrap();
    let taken = list(&library.pool).await.unwrap()[0].clone();
    delete_photo_for_good(&library).await;
    let file = library.place.attachments.join(&relpath);
    assert!(file.exists());

    prune(&library.pool, &library.place, taken.created_at + KEEP_FOR_MS).await;
    assert!(!file.exists(), "released with the copy");
    assert!(holds::all_relpaths(&library.pool).await.unwrap().is_empty());
}

#[tokio::test]
async fn ending_a_copy_keeps_files_the_library_still_uses() {
    let (library, relpath) = Library::with_photo().await;
    before_first_pull(&library.pool, &library.place, &PEER, "Pixel")
        .await
        .unwrap();
    delete_all(&library.pool, &library.place).await.unwrap();
    assert_eq!(
        fs::read(library.place.attachments.join(&relpath)).unwrap(),
        PHOTO
    );
}

#[tokio::test]
async fn deleting_the_copies_when_protecting_removes_the_plain_files_they_kept() {
    let (library, relpath) = Library::with_photo().await;
    before_first_pull(&library.pool, &library.place, &PEER, "Pixel")
        .await
        .unwrap();
    // Protecting seals the memory and removes its plain rows; the scrub skips held files.
    for table in ["memory_attachments", "attachments", "memories"] {
        sqlx::query(&format!("DELETE FROM {table}"))
            .execute(&library.pool)
            .await
            .unwrap();
    }
    let file = library.place.attachments.join(&relpath);
    assert!(file.exists());

    assert_eq!(delete_all(&library.pool, &library.place).await.unwrap(), 1);
    assert!(!file.exists(), "no plain copy outlives the protection");
}

#[tokio::test]
async fn restoring_turns_sync_off_and_can_remove_the_device() {
    let (library, _) = Library::with_photo().await;
    crate::sync::preferences::set_enabled(&library.pool, true)
        .await
        .unwrap();
    let store = crate::secrets::testing::MemoryStore::default();
    let phrase = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";
    crate::identity::create_identity(&library.pool, &store, phrase, "Laptop")
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO account_devices (device_index, device_name, device_platform, device_pub, device_cert)
         VALUES (9, 'Device 9', 'unknown', $1, x'')",
    )
    .bind(&PEER[..])
    .execute(&library.pool)
    .await
    .unwrap();
    crate::app_meta::write_meta(&library.pool, crate::identity::PHRASE_JOIN_PENDING, "1")
        .await
        .unwrap();
    before_first_pull(&library.pool, &library.place, &PEER, "Device 9")
        .await
        .unwrap();
    sqlx::query("UPDATE account_devices SET device_name = 'Pixel', device_platform = 'android' WHERE device_index = 9")
        .execute(&library.pool)
        .await
        .unwrap();
    let id = list(&library.pool).await.unwrap()[0].id.clone();
    let staged = prepare_restore(&library.pool, &library.place, &id, &library.config, true)
        .await
        .unwrap();
    let restored = snapshot_pool(&staged.path().join("database.sqlite"))
        .await
        .unwrap();
    assert!(!crate::sync::preferences::is_enabled(&restored).await);
    assert_eq!(
        crate::app_meta::read_meta(&restored, crate::identity::PHRASE_JOIN_PENDING)
            .await
            .unwrap(),
        None,
        "a copy taken mid phrase join doesn't reopen the search with sync off"
    );
    let removed = devices::removed_devices(&restored).await.unwrap();
    assert_eq!(removed[0].device_pub_hex, hex::encode(PEER));
    assert_eq!(
        removed[0].device_name, "Pixel",
        "named as the live library knows it"
    );
    assert_eq!(
        list(&restored).await.unwrap().len(),
        1,
        "the list of copies carries over"
    );
    let floor: String =
        sqlx::query_scalar("SELECT value FROM app_meta WHERE key = 'sync_counter_floor'")
            .fetch_one(&restored)
            .await
            .unwrap();
    assert!(
        floor.parse::<i64>().unwrap() >= 1_700_000_000_000,
        "counters after the restore start above any this device issued"
    );
}

#[tokio::test]
async fn copies_expire_after_thirty_days() {
    let (library, _) = Library::with_photo().await;
    before_first_pull(&library.pool, &library.place, &PEER, "Pixel")
        .await
        .unwrap();
    fs::create_dir_all(library.place.root.join("left-over")).unwrap();
    let taken = list(&library.pool).await.unwrap()[0].clone();
    prune(
        &library.pool,
        &library.place,
        taken.created_at + KEEP_FOR_MS - 1,
    )
    .await;
    assert_eq!(list(&library.pool).await.unwrap().len(), 1);
    assert!(!library.place.root.join("left-over").exists());
    prune(
        &library.pool,
        &library.place,
        taken.created_at + KEEP_FOR_MS,
    )
    .await;
    assert!(list(&library.pool).await.unwrap().is_empty());
    assert!(!library.place.root.join(&taken.id).exists());
}

#[tokio::test]
async fn cleanup_leaves_a_copy_in_progress_alone() {
    let (library, _) = Library::with_photo().await;
    let in_progress = library.place.root.join(format!("abc{PARTIAL_SUFFIX}"));
    fs::create_dir_all(&in_progress).unwrap();

    prune(&library.pool, &library.place, now_millis()).await;
    assert!(in_progress.exists(), "cleanup never touches a copy being taken");

    before_first_pull(&library.pool, &library.place, &PEER, "Pixel")
        .await
        .unwrap();
    assert!(
        !in_progress.exists(),
        "the next copy clears what an interrupted one left"
    );
}

#[tokio::test]
async fn deleting_every_copy_removes_their_folders_and_rows() {
    let (library, _) = Library::with_photo().await;
    before_first_pull(&library.pool, &library.place, &PEER, "Pixel")
        .await
        .unwrap();
    let folder = library
        .place
        .root
        .join(&list(&library.pool).await.unwrap()[0].id);
    assert!(folder.exists());

    assert_eq!(delete_all(&library.pool, &library.place).await.unwrap(), 1);
    assert!(!folder.exists());
    assert!(list(&library.pool).await.unwrap().is_empty());
}

#[tokio::test]
async fn a_device_that_set_up_anyway_and_then_invites_does_not_review() {
    let (library, _) = Library::with_photo().await;
    let store = crate::secrets::testing::MemoryStore::default();
    let phrase = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";
    crate::identity::create_identity(&library.pool, &store, phrase, "Laptop")
        .await
        .unwrap();
    expect_duplicate_review(&library.pool).await.unwrap();

    let request = crate::sync::pairing::JoinRequest {
        invite_id: [1; 16],
        proof: [2; 32],
        device_name: "Pixel".to_string(),
        platform: "android".to_string(),
    };
    crate::commands::pairing::welcome_for(&library.pool, &store, &request)
        .await
        .unwrap();
    before_first_pull(&library.pool, &library.place, &PEER, "Pixel")
        .await
        .unwrap();
    assert!(note_merged(&library.pool, &PEER).await.unwrap());
    assert_eq!(library.merges().await[0].2, "none");
}

#[tokio::test]
async fn an_annotation_layer_saved_over_after_the_copy_comes_back_with_it() {
    use crate::commands::pdf_annotations::{save_plain_layer, sweep_orphans};
    use crate::pdf_annotations::tests::{layer, seed_pdf};
    let library = Library::new().await;
    let dir = library.place.attachments.clone();
    let original = seed_pdf(&library.pool, &dir, "pdf").await;
    let first = layer("before").encode().unwrap();
    let kept = save_plain_layer(&library.pool, &dir, "pdf", &original, None, &first)
        .await
        .unwrap();
    before_first_pull(&library.pool, &library.place, &PEER, "Pixel")
        .await
        .unwrap();
    let second = layer("after").encode().unwrap();
    save_plain_layer(&library.pool, &dir, "pdf", &original, Some(&kept), &second)
        .await
        .unwrap();
    sweep_orphans(&library.pool, &dir, Duration::ZERO)
        .await
        .unwrap();
    let relpath =
        crate::storage_paths::attachment_relpath(&kept, crate::pdf_annotations::LAYER_MIME);
    assert!(dir.join(&relpath).exists(), "held for the copy");

    let id = list(&library.pool).await.unwrap()[0].id.clone();
    let staged = prepare_restore(&library.pool, &library.place, &id, &library.config, false)
        .await
        .unwrap();
    let local = dir.parent().unwrap().to_path_buf();
    crate::commands::backup::restore::stage_at(&library.config, staged.path()).unwrap();
    crate::commands::backup::restore::apply_at(&library.config, &local).unwrap();
    let restored = snapshot_pool(&library.config.join("memories.db"))
        .await
        .unwrap();
    let named: String =
        sqlx::query_scalar("SELECT storage_relpath FROM attachments WHERE content_hash = $1")
            .bind(&kept)
            .fetch_one(&restored)
            .await
            .unwrap();
    assert!(local.join("attachments").join(named).exists());
}

#[tokio::test]
async fn a_photo_added_after_the_copy_is_kept_aside_when_the_copy_is_restored() {
    let (library, relpath) = Library::with_photo().await;
    before_first_pull(&library.pool, &library.place, &PEER, "Pixel")
        .await
        .unwrap();
    let later = b"a later photo";
    let hash = hex::encode(Sha256::digest(later));
    let later_relpath = format!("{}/{}.jpg", &hash[..2], hash);
    let dir = library.place.attachments.clone();
    fs::create_dir_all(dir.join(&hash[..2])).unwrap();
    fs::write(dir.join(&later_relpath), later).unwrap();
    sqlx::query(
        "INSERT INTO attachments (id, content_hash, mime_type, byte_size, storage_relpath)
         VALUES ('later', $1, 'image/jpeg', $2, $3)",
    )
    .bind(&hash)
    .bind(later.len() as i64)
    .bind(&later_relpath)
    .execute(&library.pool)
    .await
    .unwrap();

    let id = list(&library.pool).await.unwrap()[0].id.clone();
    let staged = prepare_restore(&library.pool, &library.place, &id, &library.config, false)
        .await
        .unwrap();
    let local = dir.parent().unwrap().to_path_buf();
    crate::commands::backup::restore::stage_at(&library.config, staged.path()).unwrap();
    crate::commands::backup::restore::apply_at(&library.config, &local).unwrap();
    let restored = snapshot_pool(&library.config.join("memories.db"))
        .await
        .unwrap();
    collect_in(&restored, &dir).await;

    let aside = library.config.join("restore-previous/attachments");
    assert_eq!(fs::read(aside.join(&later_relpath)).unwrap(), later);
    assert!(!dir.join(&later_relpath).exists());
    assert_eq!(
        fs::read(dir.join(&relpath)).unwrap(),
        PHOTO,
        "the copy's photo stays"
    );
}

#[tokio::test]
async fn an_original_let_go_of_is_removed_even_while_its_copy_stays() {
    let (library, relpath) = Library::with_photo().await;
    before_first_pull(&library.pool, &library.place, &PEER, "Pixel")
        .await
        .unwrap();
    let taken = list(&library.pool).await.unwrap()[0].clone();
    let key = holds::file_key(&relpath).unwrap();
    assert_eq!(
        holds::held_between(&library.pool, &key).await.unwrap(),
        Some((taken.created_at, taken.created_at + KEEP_FOR_MS))
    );

    holds::let_go_of(&library.pool, &key).await.unwrap();
    assert_eq!(
        holds::held_between(&library.pool, &key).await.unwrap(),
        None
    );
    delete_photo_for_good(&library).await;
    assert!(!library.place.attachments.join(&relpath).exists());
    assert_eq!(
        list(&library.pool).await.unwrap().len(),
        1,
        "the copy stays"
    );
}
