use std::sync::Mutex;

use super::fixture::*;
use crate::commands::spaces::protect::sealing::{is_still_unchanged, seal_space, SealSettings};
use crate::commands::spaces::protect::{
    protect_space, protect_space_observed, ProtectError, Stage,
};
use crate::sync::versions::DeviceId;
use crate::vault::{open_object_bytes, ObjectRole};
use crate::vault_files;

const SEALED_LABELS: &[&str] = &[
    "title",
    "body",
    "description",
    "source-url",
    "source-kind",
    "payload",
    "user-tag",
    "locked-tag",
    "voice-title",
    "todo-title",
    "counter-title",
    "trashed-title",
    "tag-locked-title",
    "other-body",
    "transcript",
    "waveform",
    "ocr-text",
    "auto-tag",
    "hex-color",
    "task-text",
    "task-comment",
    "custom-title",
    "custom-body",
    "action",
    "reset-comment",
    "reset-task-comment",
    "link-label",
    "counter-note",
    "space-name",
    "space-slug",
    "space-query",
    "space-icon",
    "tag-color",
    "tag-icon",
    "a-name",
    "image-name",
    "voice-name",
    "inline-name",
];

async fn seeded_world() -> (tempfile::TempDir, World, Seeded) {
    let dir = tempfile::tempdir().unwrap();
    let world = World::open(dir.path()).await;
    let seeded = world.seed_space(PLAIN_SPACE_ID, 1_000).await;
    (dir, world, seeded)
}

#[tokio::test]
async fn protecting_a_link_retires_its_receipt_without_breaking_share_ack_or_backup() {
    use crate::links::{model::CreateLinkInput, share_receipts, store};
    use std::io::Read;

    let (_dir, world, _seeded) = seeded_world().await;
    let url = format!("https://example.com/{}", s("receipt-url"));
    let input = || CreateLinkInput {
        url: url.clone(),
        request_id: Some("protect-link-share".into()),
        space_id: Some(PLAIN_SPACE_ID.into()),
    };
    let memory = store::create(&world.pool, input()).await.unwrap();
    protect_space(
        &world.pool,
        &world.dirs,
        world.protect_request(PLAIN_SPACE_ID),
    )
    .await
    .unwrap();
    let receipt: (String, String, Option<String>) = sqlx::query_as(
        "SELECT memory_id, source_url, space_id FROM link_creation_receipts WHERE request_id = 'protect-link-share'",
    )
    .fetch_one(&world.pool)
    .await
    .unwrap();
    assert_eq!(receipt, (memory.memory_id.clone(), String::new(), None));
    assert!(store::create(&world.pool, input()).await.is_err());
    assert_eq!(
        world.count("SELECT count(*) FROM link_capture_jobs").await,
        0
    );
    assert!(world.sentinel_hits().is_empty());
    let opened = open_vault(&world, &only_vault_space(&world).await).await;
    assert_eq!(
        opened
            .memories
            .iter()
            .find(|item| item.header.memory_id == memory.memory_id)
            .unwrap()
            .aggregate
            .as_ref()
            .unwrap()
            .memory
            .source_url
            .as_deref(),
        Some(url.as_str())
    );

    crate::testing::record_applied_migrations(&world.pool).await;
    let backup = tempfile::tempdir().unwrap();
    let archive = crate::commands::backup::build_archive(
        &world.pool,
        &world.dirs.attachments,
        backup.path(),
        Some("synthetic backup password".into()),
    )
    .await
    .unwrap();
    let mut zip_bytes = Vec::new();
    crate::commands::backup::crypto::decrypt(
        std::fs::File::open(archive).unwrap(),
        &mut zip_bytes,
        "synthetic backup password",
    )
    .unwrap();
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(zip_bytes)).unwrap();
    let mut database = Vec::new();
    archive
        .by_name("database.sqlite")
        .unwrap()
        .read_to_end(&mut database)
        .unwrap();
    assert_eq!(
        database,
        std::fs::read(backup.path().join("database.sqlite")).unwrap()
    );
    assert!(!database
        .windows(url.len())
        .any(|bytes| bytes == url.as_bytes()));
    let snapshot = crate::commands::backup::snapshot_pool(&backup.path().join("database.sqlite"))
        .await
        .unwrap();
    let receipts: i64 = sqlx::query_scalar("SELECT count(*) FROM link_creation_receipts")
        .fetch_one(&snapshot)
        .await
        .unwrap();
    assert_eq!(receipts, 0);
    snapshot.close().await;
    world.pool.close().await;
    let reopened = World::open(&world.root).await;
    assert!(
        share_receipts::committed(&reopened.pool, "protect-link-share", &url)
            .await
            .unwrap()
    );
    assert!(
        !share_receipts::committed(&reopened.pool, "unknown-share", &url)
            .await
            .unwrap()
    );
    assert!(store::create(&reopened.pool, input()).await.is_err());
}

#[tokio::test]
async fn inline_only_images_in_every_address_form_are_sealed() {
    for prefix in [
        "attachment://localhost/",
        "attachment://",
        "http://attachment.localhost/",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let world = World::open(dir.path()).await;
        let seeded = world
            .seed_space_with_inline_image_url(PLAIN_SPACE_ID, 1_000, prefix)
            .await;
        let inline = &seeded.files[4];
        let links: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM memory_attachments WHERE attachment_id = $1")
                .bind(&inline.attachment_id)
                .fetch_one(&world.pool)
                .await
                .unwrap();
        assert_eq!(links, 0);

        protect_space(
            &world.pool,
            &world.dirs,
            world.protect_request(PLAIN_SPACE_ID),
        )
        .await
        .unwrap();
        let opened = open_vault(&world, &only_vault_space(&world).await).await;
        assert!(
            opened.memories.iter().any(|memory| memory
                .header
                .object_refs
                .iter()
                .any(|object| object.role == ObjectRole::Original
                    && object.content_hash == inline.content_hash)),
            "inline image missing for {prefix}"
        );
        assert!(
            world.sentinel_hits().is_empty(),
            "plaintext survived for {prefix}"
        );
    }
}

#[tokio::test]
async fn a_protected_space_becomes_a_vault_and_no_sentinel_survives_anywhere() {
    let (_dir, world, _seeded) = seeded_world().await;
    let before = world.sentinel_hits();
    assert!(
        !before.is_empty(),
        "the byte search must find the seeded plaintext before the space is protected"
    );
    println!("hits before protecting: {before:#?}");

    let at_commit = Mutex::new(Vec::new());
    let root = world.root.clone();
    let report = protect_space_observed(
        &world.pool,
        &world.dirs,
        world.protect_request(PLAIN_SPACE_ID),
        &|stage| {
            if stage == Stage::Committed {
                *at_commit.lock().unwrap() = sentinel_hits_under(&root);
            }
        },
    )
    .await
    .unwrap();
    println!(
        "hits between commit and the final checkpoint: {:#?}",
        at_commit.lock().unwrap()
    );
    assert!(
        !at_commit.lock().unwrap().is_empty(),
        "plaintext is still on disk until the scrub and checkpoint run"
    );

    let after = world.sentinel_hits();
    assert!(after.is_empty(), "sentinel survived: {after:#?}");
    assert_eq!(report.memories, 6);
    assert_eq!(report.missing_files, 0);

    assert_eq!(world.count("SELECT COUNT(*) FROM spaces").await, 0);
    assert_eq!(
        world
            .count("SELECT COUNT(*) FROM memories WHERE id LIKE 'SENTINEL%'")
            .await,
        0
    );
    for table in [
        "sync_pending_references",
        "sync_versions",
        "sync_version_payloads",
        "sync_local_heads",
        "vault_conversion_scrub",
        "space_locked_tags",
        "memory_tags",
    ] {
        let remaining = world.count(&format!("SELECT COUNT(*) FROM {table}")).await;
        let expected = i64::from(table == "memory_tags");
        assert_eq!(remaining, expected, "{table}");
    }
    assert_eq!(
        world
            .count("SELECT COUNT(*) FROM vault_conversions WHERE stage = 'complete'")
            .await,
        1
    );
    assert_eq!(
        world
            .count("SELECT COUNT(*) FROM sync_resource_versions WHERE resource_id LIKE 'SENTINEL%'")
            .await,
        0
    );
    assert_eq!(
        world
            .count("SELECT COUNT(*) FROM sync_tombstones WHERE resource_id LIKE 'SENTINEL%'")
            .await,
        0
    );
    let search_hits = world
        .count("SELECT COUNT(*) FROM memories_fts WHERE memories_fts MATCH 'SENTINEL'")
        .await;
    assert_eq!(search_hits, 0);
    let wal = world.root.join("config/memories.db-wal");
    assert_eq!(
        std::fs::metadata(&wal).map_or(0, |m| m.len()),
        0,
        "the WAL is empty"
    );
}

#[tokio::test]
async fn the_vault_holds_every_seeded_column_and_file_once_unlocked() {
    let (_dir, world, seeded) = seeded_world().await;
    protect_space(
        &world.pool,
        &world.dirs,
        world.protect_request(PLAIN_SPACE_ID),
    )
    .await
    .unwrap();
    let vault_hex = only_vault_space(&world).await;
    assert_ne!(vault_hex, PLAIN_SPACE_ID);
    let opened = open_vault(&world, &vault_hex).await;

    assert_eq!(opened.memories.len(), 6);
    let mut everything = serde_json::to_string(&opened.profile).unwrap();
    for memory in &opened.memories {
        everything.push_str(&serde_json::to_string(&memory.aggregate).unwrap());
    }
    for label in SEALED_LABELS {
        assert!(
            everything.contains(&s(label)),
            "missing {label} inside the seal"
        );
    }
    assert!(!everything.contains("delivery-error"));

    let mut object_refs: Vec<_> = opened
        .memories
        .iter()
        .flat_map(|m| m.header.object_refs.clone())
        .chain(opened.profile.object_refs.clone())
        .collect();
    object_refs.sort_by_key(|r| r.object_id);
    object_refs.dedup_by_key(|r| r.object_id);
    let originals: Vec<_> = object_refs
        .iter()
        .filter(|r| r.role == ObjectRole::Original)
        .collect();
    assert_eq!(originals.len(), seeded.files.len());
    for object in &object_refs {
        let path =
            vault_files::object_path(&world.dirs.attachments, &object.object_id.to_hex()).unwrap();
        let sealed = std::fs::read(path).unwrap();
        let plain =
            open_object_bytes(&opened.unlocked, object.object_id, object.role, &sealed).unwrap();
        match object.role {
            ObjectRole::Original => {
                let file = seeded
                    .files
                    .iter()
                    .find(|f| f.content_hash == object.content_hash)
                    .expect("a seeded file");
                assert_eq!(*plain, file.bytes);
            }
            ObjectRole::Thumbnail => assert!(plain.starts_with(SENTINEL.as_bytes())),
        }
    }
    let thumbnails = object_refs
        .iter()
        .filter(|r| r.role == ObjectRole::Thumbnail)
        .count();
    assert_eq!(thumbnails, 2);
    assert_eq!(
        world.count("SELECT COUNT(*) FROM vault_objects").await,
        object_refs.len() as i64
    );
    let stray = world.dirs.attachments.join("vault/staging");
    assert!(!stray.exists() || std::fs::read_dir(stray).unwrap().next().is_none());
}

#[tokio::test]
async fn unprotected_neighbours_and_system_data_are_left_alone() {
    let (_dir, world, seeded) = seeded_world().await;
    protect_space(
        &world.pool,
        &world.dirs,
        world.protect_request(PLAIN_SPACE_ID),
    )
    .await
    .unwrap();
    let title: String = sqlx::query_scalar("SELECT title FROM memories WHERE id = 'unprotected-1'")
        .fetch_one(&world.pool)
        .await
        .unwrap();
    assert_eq!(title, UNPROTECTED_TITLE);
    assert_eq!(
        world
            .count("SELECT COUNT(*) FROM tag_meta WHERE tag_name IN ('todo', 'reminder', 'common')")
            .await,
        3
    );
    assert_eq!(
        world
            .count("SELECT COUNT(*) FROM tag_meta WHERE tag_name LIKE 'SENTINEL%'")
            .await,
        0
    );
    let shared = seeded
        .files
        .iter()
        .find(|f| f.attachment_id == seeded.shared_attachment_id)
        .unwrap();
    assert_eq!(
        std::fs::read(world.attachment_file(&shared.relpath)).unwrap(),
        shared.bytes
    );
    assert_eq!(
        world
            .count(&format!(
                "SELECT COUNT(*) FROM held_attachments WHERE attachment_id = '{}'",
                shared.attachment_id
            ))
            .await,
        0
    );
    assert_eq!(
        world
            .count(&format!(
                "SELECT COUNT(*) FROM attachments WHERE id = '{}'",
                shared.attachment_id
            ))
            .await,
        1
    );
    assert_eq!(world.count("SELECT COUNT(*) FROM attachments").await, 1);
    assert_eq!(world.count("SELECT COUNT(*) FROM memory_links").await, 0);
    assert_eq!(world.count("SELECT COUNT(*) FROM memories").await, 1);
}

#[tokio::test]
async fn an_unknown_space_is_refused() {
    let (_dir, world, _seeded) = seeded_world().await;
    let ghost = protect_space(&world.pool, &world.dirs, world.protect_request("ghost")).await;
    assert!(matches!(ghost, Err(ProtectError::UnknownSpace(_))));
    assert_eq!(world.count("SELECT COUNT(*) FROM vault_spaces").await, 0);
}

#[tokio::test]
async fn a_hex_space_id_is_kept_as_the_opaque_id() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::open(dir.path()).await;
    world.seed_space(HEX_SPACE_ID, 1_000).await;
    protect_space(
        &world.pool,
        &world.dirs,
        world.protect_request(HEX_SPACE_ID),
    )
    .await
    .unwrap();
    assert_eq!(only_vault_space(&world).await, HEX_SPACE_ID);
    let opened = open_vault(&world, HEX_SPACE_ID).await;
    let m1 = opened
        .memories
        .iter()
        .find(|m| m.header.memory_id == s("m1"))
        .unwrap();
    let memberships = &m1.aggregate.as_ref().unwrap().space_memberships;
    assert!(memberships.iter().all(|m| m.space_id == HEX_SPACE_ID));
}

#[tokio::test]
async fn a_memory_tagged_with_another_spelling_of_the_locked_tag_is_sealed_with_the_space() {
    let (_dir, world, _seeded) = seeded_world().await;
    sqlx::query("UPDATE space_locked_tags SET tag_name = upper(tag_name) WHERE space_id = $1")
        .bind(PLAIN_SPACE_ID)
        .execute(&world.pool)
        .await
        .unwrap();

    let report = protect_space(
        &world.pool,
        &world.dirs,
        world.protect_request(PLAIN_SPACE_ID),
    )
    .await
    .unwrap();

    assert_eq!(report.memories, 6);
    let opened = open_vault(&world, &only_vault_space(&world).await).await;
    assert!(opened
        .memories
        .iter()
        .any(|memory| memory.header.memory_id == s("m6-tag-locked")));
    assert!(world.sentinel_hits().is_empty());
}

#[tokio::test]
async fn an_edit_made_while_the_space_was_being_sealed_is_detected() {
    let (_dir, world, _seeded) = seeded_world().await;
    let mut conn = world.pool.acquire().await.unwrap();
    let device = DeviceId::parse("test-device-a").unwrap();
    let settings = SealSettings {
        attachments_dir: &world.dirs.attachments,
        sessions: &crate::vault_session::Sessions::default(),
        device: &device,
        kdf: cheap_kdf(),
        now_ms: 1,
        exact_matches: Default::default(),
    };
    let sealed = seal_space(&mut conn, PLAIN_SPACE_ID, VAULT_PASSWORD, &settings)
        .await
        .unwrap();
    assert!(is_still_unchanged(&mut conn, &sealed).await.unwrap());
    sqlx::query("UPDATE memory_task_items SET text = 'edited meanwhile'")
        .execute(&mut *conn)
        .await
        .unwrap();
    assert!(!is_still_unchanged(&mut conn, &sealed).await.unwrap());
}

#[tokio::test]
async fn sync_versions_stay_immutable_outside_a_protection() {
    let (_dir, world, _seeded) = seeded_world().await;
    let delete = sqlx::query("DELETE FROM sync_versions")
        .execute(&world.pool)
        .await;
    assert!(delete.is_err());
    let update = sqlx::query("UPDATE sync_versions SET dot = 2")
        .execute(&world.pool)
        .await;
    assert!(update.is_err());
    let parents = sqlx::query("DELETE FROM sync_version_parents")
        .execute(&world.pool)
        .await;
    assert!(parents.is_ok());
}

#[tokio::test]
async fn protecting_a_hidden_space_keeps_the_original_vault_profile_format() {
    use crate::aggregate::Package;
    let (_dir, world, _seeded) = seeded_world().await;
    crate::commands::spaces::dashboard::set_visibility(&world.pool, PLAIN_SPACE_ID, true)
        .await
        .unwrap();
    protect_space(
        &world.pool,
        &world.dirs,
        world.protect_request(PLAIN_SPACE_ID),
    )
    .await
    .unwrap();
    let opened = open_vault(&world, &only_vault_space(&world).await).await;
    assert!(!opened.profile.space.hide_from_dashboard);
    let json = String::from_utf8(opened.profile.space.encode().unwrap()).unwrap();
    assert!(!json.contains("hide_from_dashboard"));
}
