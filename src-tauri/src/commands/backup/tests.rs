use super::*;
use crate::migrations::LATEST_VERSION;

#[test]
fn snapshot_archive_restores_content_without_credentials() {
    tauri::async_runtime::block_on(async {
        let work = tempfile::tempdir().unwrap();
        let original = work.path().join("original.db");
        let pool = crate::testing::migrated_pool_with_history(&original).await;
        sqlx::query("INSERT INTO memories (id, type, title, body) VALUES ('m1', 'future-type', 'A note', 'Text')")
            .execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO memories (id, type) VALUES ('m2', 'unknown-type')")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO spaces (id, name, slug) VALUES ('s1', 'Private Meaning', 'secret-slug')",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query("INSERT INTO space_memories (space_id, memory_id) VALUES ('s1', 'm2')")
            .execute(&pool)
            .await
            .unwrap();
        let automatic_query = crate::automatic_spaces::query::SpaceQuery {
            blocks: vec![crate::search::blocks::Block::word("note")],
            ..Default::default()
        };
        let (automatic_id, _) = crate::commands::spaces::automatic::save(
            &pool,
            Some("Automatic".into()),
            automatic_query,
        )
        .await
        .unwrap();
        crate::commands::spaces::automatic::hand_edit(
            &pool,
            &automatic_id,
            &["m2".into()],
            crate::commands::spaces::automatic::HandEdit::Add,
        )
        .await
        .unwrap();
        crate::commands::spaces::automatic::hand_edit(
            &pool,
            &automatic_id,
            &["m1".into()],
            crate::commands::spaces::automatic::HandEdit::Remove,
        )
        .await
        .unwrap();
        crate::automatic_spaces::engine::recompute_space(&pool, &automatic_id, None)
            .await
            .unwrap();
        let bytes = b"An attachment with binary payload\x00";
        let hash = hex::encode(Sha256::digest(bytes));
        let attachments = work.path().join("attachments");
        fs::create_dir_all(&attachments).unwrap();
        fs::write(attachments.join("file.bin"), bytes).unwrap();
        sqlx::query("INSERT INTO attachments (id, content_hash, mime_type, byte_size, storage_relpath) VALUES ('a1', ?, 'application/octet-stream', ?, 'file.bin')")
            .bind(&hash).bind(bytes.len() as i64).execute(&pool).await.unwrap();
        sqlx::query(
            "INSERT INTO memory_attachments (memory_id, attachment_id) VALUES ('m1', 'a1')",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query("INSERT INTO app_meta (key, value) VALUES ('enrichment_settings', ?)")
            .bind(r#"{"cloud_ai":{"api_key":"NOT_IN_ARCHIVE"}}"#)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO device_identity (id, device_index, device_name, device_platform, master_pub, device_pub, device_cert, x25519_pub) VALUES (1, 1, 'Local Device', 'test', X'01', X'02', X'03', X'04')")
            .execute(&pool).await.unwrap();
        assert_eq!(validate_database(&pool).await.unwrap(), LATEST_VERSION);
        let captured_link = crate::links::store::create(
            &pool,
            crate::links::model::CreateLinkInput {
                url: "https://example.com/page".into(),
                request_id: Some("local-receipt".into()),
                space_id: None,
            },
        )
        .await
        .unwrap();
        let link_details = crate::links::model::LinkDetails {
            readable_text: "A saved page".into(),
            ..Default::default()
        };
        sqlx::query("UPDATE memories SET payload_json = ? WHERE id = ?")
            .bind(serde_json::to_string(&link_details).unwrap())
            .bind(&captured_link.memory_id)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO automatic_space_pending_receives VALUES ('m1', 'interrupted-peer')",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query("INSERT INTO vault_format_requirements VALUES ('private_membership')")
            .execute(&pool)
            .await
            .unwrap();
        let first = work.path().join("first.sqlite");
        sqlx::query("VACUUM INTO ?")
            .bind(first.to_str().unwrap())
            .execute(&pool)
            .await
            .unwrap();
        let staged = snapshot_pool(&first).await.unwrap();
        scrub_device_state(&staged).await.unwrap();
        let sanitized = work.path().join("sanitized.sqlite");
        sqlx::query("VACUUM INTO ?")
            .bind(sanitized.to_str().unwrap())
            .execute(&staged)
            .await
            .unwrap();
        staged.close().await;
        pool.close().await;
        let clean = snapshot_pool(&sanitized).await.unwrap();
        let files = attachment_paths(&clean, &attachments).await.unwrap();
        assert_eq!(files, vec!["file.bin"]);
        let zipped = work.path().join("test.zip");
        archive::create(&sanitized, &attachments, &files, LATEST_VERSION, &zipped).unwrap();
        let mut encrypted = Vec::new();
        crypto::encrypt(
            File::open(&zipped).unwrap(),
            &mut encrypted,
            "archive passphrase",
        )
        .unwrap();
        assert!(!encrypted
            .windows(b"Private Meaning".len())
            .any(|v| v == b"Private Meaning"));
        assert!(!encrypted
            .windows(b"NOT_IN_ARCHIVE".len())
            .any(|v| v == b"NOT_IN_ARCHIVE"));
        let mut decrypted = Vec::new();
        crypto::decrypt(encrypted.as_slice(), &mut decrypted, "archive passphrase").unwrap();
        let restored_zip = work.path().join("restored.zip");
        fs::write(&restored_zip, &decrypted).unwrap();
        let restored = work.path().join("restored");
        fs::create_dir_all(&restored).unwrap();
        let manifest = archive::extract(&restored_zip, &restored).unwrap();
        let restored_db = snapshot_pool(&restored.join("database.sqlite"))
            .await
            .unwrap();
        assert_eq!(
            validate_database(&restored_db).await.unwrap(),
            LATEST_VERSION
        );
        check_imported_files(&restored_db, &restored.join("attachments"), &manifest)
            .await
            .unwrap();
        let title: String = sqlx::query_scalar("SELECT title FROM memories WHERE id = 'm1'")
            .fetch_one(&restored_db)
            .await
            .unwrap();
        let space: String = sqlx::query_scalar("SELECT name FROM spaces WHERE id = 's1'")
            .fetch_one(&restored_db)
            .await
            .unwrap();
        let key: String =
            sqlx::query_scalar("SELECT value FROM app_meta WHERE key = 'enrichment_settings'")
                .fetch_one(&restored_db)
                .await
                .unwrap();
        let devices: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM device_identity")
            .fetch_one(&restored_db)
            .await
            .unwrap();
        assert_eq!(title, "A note");
        assert_eq!(space, "Private Meaning");
        assert!(!key.contains("NOT_IN_ARCHIVE"));
        assert_eq!(devices, 0);
        assert!(crate::automatic_spaces::tests::removed(&restored_db, &automatic_id, "m1").await);
        assert_eq!(
            crate::automatic_spaces::engine::members(&restored_db, &automatic_id)
                .await
                .unwrap()
                .into_iter()
                .collect::<Vec<_>>(),
            ["m2"]
        );
        let computed: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM automatic_space_matches")
            .fetch_one(&restored_db)
            .await
            .unwrap();
        assert_eq!(computed, 0);
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM vault_format_requirements")
                .fetch_one(&restored_db)
                .await
                .unwrap(),
            1
        );
        assert_eq!(
            crate::links::store::get(&restored_db, &captured_link.memory_id)
                .await
                .unwrap()
                .details,
            link_details
        );
        for table in [
            "link_capture_jobs",
            "link_creation_receipts",
            "automatic_space_memory_queue",
            "automatic_space_query_queue",
            "automatic_space_pending_receives",
        ] {
            assert_eq!(
                sqlx::query_scalar::<_, i64>(&format!("SELECT COUNT(*) FROM {table}"))
                    .fetch_one(&restored_db)
                    .await
                    .unwrap(),
                0,
                "{table}"
            );
        }

        assert_eq!(
            fs::read(restored.join("attachments/file.bin")).unwrap(),
            bytes
        );
        assert_eq!(
            validate_database(&restored_db).await.unwrap(),
            LATEST_VERSION
        );
        let migrated_type: String = sqlx::query_scalar("SELECT type FROM memories WHERE id = 'm1'")
            .fetch_one(&restored_db)
            .await
            .unwrap();
        assert_eq!(migrated_type, "future-type");
        restored_db.close().await;
    });
}

#[test]
fn voice_note_audio_and_meta_survive_a_backup_round_trip() {
    tauri::async_runtime::block_on(async {
        let work = tempfile::tempdir().unwrap();
        let pool = crate::testing::migrated_pool_with_history(&work.path().join("live.db")).await;

        let audio = include_bytes!("../../../../src/lib/dev/fixtures/voice.ogg");
        let hash = hex::encode(Sha256::digest(audio));
        let attachments = work.path().join("attachments");
        fs::create_dir_all(&attachments).unwrap();
        fs::write(attachments.join("voice.ogg"), audio).unwrap();
        sqlx::query("INSERT INTO memories (id, type, title) VALUES ('v1', 'voice', 'Walk')")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO attachments (id, content_hash, mime_type, byte_size, storage_relpath) VALUES ('va1', ?, 'audio/ogg', ?, 'voice.ogg')")
            .bind(&hash)
            .bind(audio.len() as i64)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO memory_attachments (memory_id, attachment_id) VALUES ('v1', 'va1')",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query("INSERT INTO voice_meta (memory_id, attachment_id, duration_ms, sample_rate, channels, source, waveform) VALUES ('v1', 'va1', 5962, 48000, 1, 'microphone', '[4,50,100]')")
            .execute(&pool)
            .await
            .unwrap();

        assert_eq!(validate_database(&pool).await.unwrap(), LATEST_VERSION);
        let snapshot = work.path().join("snapshot.sqlite");
        sqlx::query("VACUUM INTO ?")
            .bind(snapshot.to_str().unwrap())
            .execute(&pool)
            .await
            .unwrap();
        pool.close().await;
        let clean = snapshot_pool(&snapshot).await.unwrap();
        let files = attachment_paths(&clean, &attachments).await.unwrap();
        assert_eq!(files, vec!["voice.ogg"]);

        let zipped = work.path().join("backup.zip");
        archive::create(&snapshot, &attachments, &files, LATEST_VERSION, &zipped).unwrap();
        let restored = work.path().join("restored");
        fs::create_dir_all(&restored).unwrap();
        let manifest = archive::extract(&zipped, &restored).unwrap();
        let restored_db = snapshot_pool(&restored.join("database.sqlite"))
            .await
            .unwrap();
        check_imported_files(&restored_db, &restored.join("attachments"), &manifest)
            .await
            .unwrap();

        let waveform: String =
            sqlx::query_scalar("SELECT waveform FROM voice_meta WHERE memory_id = 'v1'")
                .fetch_one(&restored_db)
                .await
                .unwrap();
        assert_eq!(waveform, "[4,50,100]");
        assert_eq!(
            fs::read(restored.join("attachments/voice.ogg")).unwrap(),
            audio
        );
        restored_db.close().await;
    });
}

#[test]
fn trashed_memories_stay_trashed_through_a_backup_round_trip() {
    tauri::async_runtime::block_on(async {
        let work = tempfile::tempdir().unwrap();
        let original = work.path().join("original.db");
        let pool = crate::testing::migrated_pool_with_history(&original).await;
        sqlx::query("INSERT INTO memories (id, type, title) VALUES ('kept', 'note', 'Kept')")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO memories (id, type, title, deleted_at) VALUES ('trashed', 'note', 'Trashed', 1799999000000)",
        )
        .execute(&pool)
        .await
        .unwrap();
        let bytes = b"image bytes of a trashed memory";
        let hash = hex::encode(Sha256::digest(bytes));
        let attachments = work.path().join("attachments");
        fs::create_dir_all(&attachments).unwrap();
        fs::write(attachments.join("trashed.bin"), bytes).unwrap();
        sqlx::query("INSERT INTO attachments (id, content_hash, mime_type, byte_size, storage_relpath) VALUES ('a1', ?, 'image/png', ?, 'trashed.bin')")
            .bind(&hash)
            .bind(bytes.len() as i64)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO memory_attachments (memory_id, attachment_id) VALUES ('trashed', 'a1')",
        )
        .execute(&pool)
        .await
        .unwrap();
        let snapshot = work.path().join("snapshot.sqlite");
        sqlx::query("VACUUM INTO ?")
            .bind(snapshot.to_str().unwrap())
            .execute(&pool)
            .await
            .unwrap();
        pool.close().await;

        let staged = snapshot_pool(&snapshot).await.unwrap();
        scrub_device_state(&staged).await.unwrap();
        let files = attachment_paths(&staged, &attachments).await.unwrap();
        staged.close().await;
        assert_eq!(files, vec!["trashed.bin"]);

        let zipped = work.path().join("backup.zip");
        archive::create(&snapshot, &attachments, &files, LATEST_VERSION, &zipped).unwrap();
        let restored = work.path().join("restored");
        fs::create_dir_all(&restored).unwrap();
        let manifest = archive::extract(&zipped, &restored).unwrap();
        let restored_db = snapshot_pool(&restored.join("database.sqlite"))
            .await
            .unwrap();
        check_imported_files(&restored_db, &restored.join("attachments"), &manifest)
            .await
            .unwrap();

        let deleted: Vec<(String, Option<i64>)> =
            sqlx::query_as("SELECT id, deleted_at FROM memories ORDER BY id")
                .fetch_all(&restored_db)
                .await
                .unwrap();
        assert_eq!(
            deleted,
            vec![
                ("kept".to_string(), None),
                ("trashed".to_string(), Some(1_799_999_000_000)),
            ]
        );
        assert!(restored.join("attachments/trashed.bin").exists());
    });
}

#[test]
fn date_and_tag_chips_survive_a_backup_round_trip() {
    tauri::async_runtime::block_on(async {
        let work = tempfile::tempdir().unwrap();
        let original = work.path().join("original.db");
        let pool = crate::testing::migrated_pool_with_history(&original).await;
        let body = r##"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"Dentist "},{"type":"dateChip","attrs":{"date":"2026-10-27","label":"Oct 27, 2026"}},{"type":"text","text":" "},{"type":"tagChip","attrs":{"name":"dentist-visit"}}]}]}"##;
        sqlx::query(
            "INSERT INTO memories (id, type, title, body) VALUES ('chips', 'note', 'Chips', ?)",
        )
        .bind(body)
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO memory_tags (memory_id, tag_name, tag_key, added_by) VALUES ('chips', 'dentist-visit', 'dentist-visit', 'user')",
        )
        .execute(&pool)
        .await
        .unwrap();
        let attachments = work.path().join("attachments");
        fs::create_dir_all(&attachments).unwrap();
        let snapshot = work.path().join("snapshot.sqlite");
        sqlx::query("VACUUM INTO ?")
            .bind(snapshot.to_str().unwrap())
            .execute(&pool)
            .await
            .unwrap();
        pool.close().await;

        let staged = snapshot_pool(&snapshot).await.unwrap();
        scrub_device_state(&staged).await.unwrap();
        let files = attachment_paths(&staged, &attachments).await.unwrap();
        staged.close().await;

        let zipped = work.path().join("backup.zip");
        archive::create(&snapshot, &attachments, &files, LATEST_VERSION, &zipped).unwrap();
        let restored = work.path().join("restored");
        fs::create_dir_all(&restored).unwrap();
        archive::extract(&zipped, &restored).unwrap();
        let restored_db = snapshot_pool(&restored.join("database.sqlite"))
            .await
            .unwrap();

        let restored_body: String =
            sqlx::query_scalar("SELECT body FROM memories WHERE id = 'chips'")
                .fetch_one(&restored_db)
                .await
                .unwrap();
        assert_eq!(restored_body, body);
        let tags: Vec<String> =
            sqlx::query_scalar("SELECT tag_name FROM memory_tags WHERE memory_id = 'chips'")
                .fetch_all(&restored_db)
                .await
                .unwrap();
        assert_eq!(tags, vec!["dentist-visit".to_string()]);
    });
}

#[test]
fn a_backup_never_carries_a_phrase_join_in_progress() {
    tauri::async_runtime::block_on(async {
        let work = tempfile::tempdir().unwrap();
        let pool = crate::testing::migrated_pool_with_history(&work.path().join("live.db")).await;
        crate::app_meta::write_meta(&pool, crate::identity::PHRASE_JOIN_PENDING, "1")
            .await
            .unwrap();
        scrub_device_state(&pool).await.unwrap();
        let pending = crate::app_meta::read_meta(&pool, crate::identity::PHRASE_JOIN_PENDING)
            .await
            .unwrap();
        assert_eq!(pending, None);
    });
}
