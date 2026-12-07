use super::*;
use crate::migrations::LATEST_VERSION;
use crate::testing;
use tempfile::TempDir;

const AUDIO: &[u8] = b"synthetic voice payload";
const THUMB: &[u8] = b"synthetic thumbnail payload";
const SYNTHETIC_PASSWORD: &str = "synthetic-archive-password";

struct Library {
    work: TempDir,
    pool: SqlitePool,
    attachments: PathBuf,
}

impl Library {
    async fn new() -> Self {
        let work = tempfile::tempdir().unwrap();
        let pool = testing::migrated_pool_with_history(&work.path().join("live.db")).await;
        let attachments = work.path().join("attachments");
        fs::create_dir_all(&attachments).unwrap();
        Self {
            work,
            pool,
            attachments,
        }
    }

    fn export_dir(&self) -> PathBuf {
        let dir = self.work.path().join("export");
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    async fn execute(&self, sql: &str) {
        sqlx::query(sql).execute(&self.pool).await.unwrap();
    }

    async fn add_voice_memory_with_thumbnail(&self) {
        fs::write(self.attachments.join("voice.ogg"), AUDIO).unwrap();
        fs::write(self.attachments.join("voice.thumb"), THUMB).unwrap();
        let hash = hex::encode(Sha256::digest(AUDIO));
        self.execute("INSERT INTO memories (id, type, title) VALUES ('voice', 'voice', 'Walk')")
            .await;
        sqlx::query("INSERT INTO attachments (id, content_hash, mime_type, byte_size, storage_relpath) VALUES ('voice-file', ?, 'audio/ogg', ?, 'voice.ogg')")
            .bind(hash)
            .bind(AUDIO.len() as i64)
            .execute(&self.pool)
            .await
            .unwrap();
        self.execute("INSERT INTO attachment_thumbs (attachment_id, mime_type, byte_size, storage_relpath) VALUES ('voice-file', 'image/png', 27, 'voice.thumb')").await;
        self.execute("INSERT INTO memory_attachments (memory_id, attachment_id) VALUES ('voice', 'voice-file')").await;
        self.execute("INSERT INTO voice_meta (memory_id, attachment_id, duration_ms, sample_rate, channels, source, waveform) VALUES ('voice', 'voice-file', 5000, 48000, 1, 'microphone', '[4,50,100]')").await;
    }

    async fn add_trashed_memory(&self) {
        self.execute("INSERT INTO memories (id, type, title, deleted_at) VALUES ('trashed', 'note', 'Gone', 1799999000000)").await;
    }

    async fn add_unprotected_space(&self) {
        self.execute("INSERT INTO spaces (id, name, slug) VALUES ('open', 'Open', 'open')")
            .await;
        self.execute("INSERT INTO space_memories (space_id, memory_id) VALUES ('open', 'voice')")
            .await;
    }

    async fn export(&self, password: Option<&str>) -> Result<PathBuf, String> {
        build_archive(
            &self.pool,
            &self.attachments,
            &self.export_dir(),
            password.map(str::to_string),
        )
        .await
    }

    async fn snapshot(&self) -> PathBuf {
        let path = self.work.path().join("snapshot.sqlite");
        sqlx::query("VACUUM INTO ?")
            .bind(path.to_str().unwrap())
            .execute(&self.pool)
            .await
            .unwrap();
        path
    }
}

async fn import(archive: &Path, password: Option<&str>, work: &Path) -> Result<TempDir, String> {
    open_archive(
        archive,
        password.map(str::to_string),
        work,
        &work.join("staging"),
    )
    .await
}

async fn restore_into(extracted: TempDir, root: &Path) -> SqlitePool {
    let config = root.join("config");
    let local = root.join("local");
    restore::stage_at(&config, extracted.path()).unwrap();
    restore::apply_at(&config, &local).unwrap();
    snapshot_pool(&config.join("memories.db")).await.unwrap()
}

fn is_encrypted_file(path: &Path) -> bool {
    let mut header = [0u8; 8];
    File::open(path).unwrap().read_exact(&mut header).unwrap();
    crypto::is_encrypted(&header)
}

async fn scalar(pool: &SqlitePool, sql: &str) -> String {
    sqlx::query_scalar(sql).fetch_one(pool).await.unwrap()
}

#[test]
fn export_import_and_restore_round_trip_at_the_latest_schema() {
    tauri::async_runtime::block_on(async {
        let library = Library::new().await;
        library.add_voice_memory_with_thumbnail().await;
        library.add_trashed_memory().await;
        library.add_unprotected_space().await;

        let archive = library.export(None).await.unwrap();
        assert!(!is_encrypted_file(&archive));
        let manifest_check = tempfile::tempdir().unwrap();
        let manifest = archive::extract(&archive, manifest_check.path()).unwrap();
        assert_eq!(manifest.schema_version, LATEST_VERSION);

        let work = tempfile::tempdir().unwrap();
        let extracted = import(&archive, None, work.path()).await.unwrap();
        let restored_root = tempfile::tempdir().unwrap();
        let restored = restore_into(extracted, restored_root.path()).await;

        assert_eq!(validate_database(&restored).await.unwrap(), LATEST_VERSION);
        assert_eq!(
            scalar(
                &restored,
                "SELECT waveform FROM voice_meta WHERE memory_id = 'voice'"
            )
            .await,
            "[4,50,100]"
        );
        assert_eq!(
            scalar(
                &restored,
                "SELECT COUNT(*) || '' FROM memories WHERE deleted_at IS NOT NULL"
            )
            .await,
            "1"
        );
        assert_eq!(
            scalar(
                &restored,
                "SELECT space_id FROM space_memories WHERE memory_id = 'voice'"
            )
            .await,
            "open"
        );
        let local = restored_root.path().join("local/attachments");
        assert_eq!(fs::read(local.join("voice.ogg")).unwrap(), AUDIO);
        assert_eq!(fs::read(local.join("voice.thumb")).unwrap(), THUMB);
        assert!(!restored_root.path().join("config/import-pending").exists());
    });
}

#[test]
fn restore_keeps_the_previous_library_beside_the_restored_one() {
    tauri::async_runtime::block_on(async {
        let library = Library::new().await;
        library.add_voice_memory_with_thumbnail().await;
        let archive = library.export(None).await.unwrap();
        let work = tempfile::tempdir().unwrap();
        let extracted = import(&archive, None, work.path()).await.unwrap();

        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("config")).unwrap();
        fs::write(root.path().join("config/memories.db"), b"previous library").unwrap();
        restore_into(extracted, root.path()).await;

        assert_eq!(
            fs::read(root.path().join("config/restore-previous/memories.db")).unwrap(),
            b"previous library"
        );
    });
}

#[test]
fn restore_accepts_every_schema_version_from_the_oldest_to_this_build() {
    for version in crate::migrations::OLDEST_VERSION..=LATEST_VERSION {
        assert_eq!(check_restorable_version(version, "too old"), Ok(()));
    }
    assert_eq!(
        check_restorable_version(crate::migrations::OLDEST_VERSION - 1, "too old"),
        Err("too old".to_string())
    );
    assert_eq!(
        check_restorable_version(LATEST_VERSION + 1, "too old"),
        Err(BACKUP_FROM_NEWER_APP.to_string())
    );
}

#[test]
fn a_backup_from_any_supported_schema_restores_at_the_latest() {
    tauri::async_runtime::block_on(async {
        for version in crate::migrations::OLDEST_VERSION..=LATEST_VERSION {
            let work = tempfile::tempdir().unwrap();
            let database = work.path().join("older.sqlite");
            let pool = testing::open_pool(&database).await;
            let registry = crate::migrations::REGISTRY;
            crate::migrations::sqlx_migrator(&registry[..1])
                .run(&pool)
                .await
                .unwrap();
            sqlx::query("INSERT INTO memories (id, type, title) VALUES ('kept', 'note', 'Kept')")
                .execute(&pool)
                .await
                .unwrap();
            crate::migrations::sqlx_migrator(&registry[..version as usize])
                .run(&pool)
                .await
                .unwrap();
            pool.close().await;
            let attachments = work.path().join("attachments");
            fs::create_dir_all(&attachments).unwrap();
            let archive_path = work.path().join("older.zip");
            archive::create(&database, &attachments, &[], version, &archive_path).unwrap();

            let extracted = import(&archive_path, None, work.path()).await.unwrap();
            let root = tempfile::tempdir().unwrap();
            let restored = restore_into(extracted, root.path()).await;
            assert_eq!(validate_database(&restored).await.unwrap(), LATEST_VERSION);
            assert_eq!(
                scalar(&restored, "SELECT title FROM memories WHERE id = 'kept'").await,
                "Kept"
            );
        }
    });
}

#[test]
fn an_archive_from_an_unsupported_schema_version_is_refused() {
    tauri::async_runtime::block_on(async {
        let library = Library::new().await;
        let snapshot = library.snapshot().await;
        for (version, refusal) in [
            (
                crate::migrations::OLDEST_VERSION - 1,
                "different app version",
            ),
            (LATEST_VERSION + 1, BACKUP_FROM_NEWER_APP),
        ] {
            let work = tempfile::tempdir().unwrap();
            let archive_path = work.path().join("incompatible.zip");
            archive::create(&snapshot, &library.attachments, &[], version, &archive_path).unwrap();
            let error = import(&archive_path, None, work.path()).await.unwrap_err();
            assert!(error.contains(refusal), "{error}");
            assert!(!work
                .path()
                .join("staging")
                .read_dir()
                .unwrap()
                .any(|_| true));
        }
    });
}

#[test]
fn database_ahead_of_this_build_cannot_be_exported_or_imported() {
    tauri::async_runtime::block_on(async {
        let library = Library::new().await;
        library
            .execute(&format!(
                "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time) VALUES ({}, 'future', 1, X'00', 0)",
                LATEST_VERSION + 1
            ))
            .await;

        let export_error = library.export(None).await.unwrap_err();
        assert!(
            export_error.contains("Unsupported database schema version"),
            "{export_error}"
        );

        let snapshot = library.snapshot().await;
        let work = tempfile::tempdir().unwrap();
        let forged = work.path().join("forged.zip");
        archive::create(
            &snapshot,
            &library.attachments,
            &[],
            LATEST_VERSION,
            &forged,
        )
        .unwrap();
        let import_error = import(&forged, None, work.path()).await.unwrap_err();
        assert_eq!(import_error, BACKUP_FROM_NEWER_APP);
    });
}

#[test]
fn missing_attachment_file_blocks_export() {
    tauri::async_runtime::block_on(async {
        let library = Library::new().await;
        library.add_voice_memory_with_thumbnail().await;
        fs::remove_file(library.attachments.join("voice.ogg")).unwrap();

        let error = library.export(None).await.unwrap_err();
        assert!(error.contains("missing or unreadable"), "{error}");
    });
}

#[test]
fn missing_thumbnail_file_blocks_export() {
    tauri::async_runtime::block_on(async {
        let library = Library::new().await;
        library.add_voice_memory_with_thumbnail().await;
        fs::remove_file(library.attachments.join("voice.thumb")).unwrap();

        let error = library.export(None).await.unwrap_err();
        assert!(error.contains("Thumbnail is missing"), "{error}");
    });
}

#[test]
fn changed_attachment_file_blocks_export() {
    tauri::async_runtime::block_on(async {
        let library = Library::new().await;
        library.add_voice_memory_with_thumbnail().await;
        fs::write(library.attachments.join("voice.ogg"), b"tampered").unwrap();

        let error = library.export(None).await.unwrap_err();
        assert!(error.contains("failed its checksum"), "{error}");
    });
}

#[test]
fn archive_without_a_referenced_attachment_is_refused_on_import() {
    tauri::async_runtime::block_on(async {
        let library = Library::new().await;
        library.add_voice_memory_with_thumbnail().await;
        let snapshot = library.snapshot().await;
        let work = tempfile::tempdir().unwrap();
        let incomplete = work.path().join("incomplete.zip");
        archive::create(
            &snapshot,
            &library.attachments,
            &[],
            LATEST_VERSION,
            &incomplete,
        )
        .unwrap();

        let error = import(&incomplete, None, work.path()).await.unwrap_err();
        assert!(error.contains("missing or unreadable"), "{error}");
    });
}

#[test]
fn missing_archive_file_is_reported_not_staged() {
    tauri::async_runtime::block_on(async {
        let work = tempfile::tempdir().unwrap();

        let error = import(&work.path().join("absent.nostuva"), None, work.path())
            .await
            .unwrap_err();
        assert!(!error.is_empty());
        assert!(!work.path().join("staging").exists());
    });
}

const MARKER_ROW: &str = "INSERT INTO first_sync_backup (id, archive_path, archive_sha256, archive_bytes, schema_version, validated_at) VALUES (1, '/old/backup.nostuva', 'aa11aa11aa11aa11aa11aa11aa11aa11aa11aa11aa11aa11aa11aa11aa11aa11', 10, 1, 1)";

#[test]
fn exported_archives_never_carry_the_first_sync_marker() {
    tauri::async_runtime::block_on(async {
        let library = Library::new().await;
        library.execute(MARKER_ROW).await;

        let archive = library.export(None).await.unwrap();

        let unpacked = tempfile::tempdir().unwrap();
        archive::extract(&archive, unpacked.path()).unwrap();
        let exported = snapshot_pool(&unpacked.path().join("database.sqlite"))
            .await
            .unwrap();
        assert_eq!(
            scalar(&exported, "SELECT COUNT(*) || '' FROM first_sync_backup").await,
            "0"
        );
    });
}

#[test]
fn restoring_an_archive_that_carries_a_marker_resets_it_and_blocks_sync_again() {
    tauri::async_runtime::block_on(async {
        let library = Library::new().await;
        library.execute(MARKER_ROW).await;
        let snapshot = library.snapshot().await;
        let work = tempfile::tempdir().unwrap();
        let zip = work.path().join("with-marker.zip");
        archive::create(&snapshot, &library.attachments, &[], LATEST_VERSION, &zip).unwrap();

        let extracted = import(&zip, None, work.path()).await.unwrap();
        let staged = snapshot_pool(&extracted.path().join("database.sqlite"))
            .await
            .unwrap();
        assert_eq!(
            scalar(&staged, "SELECT COUNT(*) || '' FROM first_sync_backup").await,
            "0"
        );
        staged.close().await;

        let root = tempfile::tempdir().unwrap();
        let restored = restore_into(extracted, root.path()).await;
        assert_eq!(
            scalar(&restored, "SELECT COUNT(*) || '' FROM first_sync_backup").await,
            "0"
        );
        let refused =
            crate::sync::first_backup::gate::require_ready(&restored, &root.path().join("config"))
                .await
                .unwrap_err();
        assert!(
            refused.contains("verified, password-protected backup"),
            "{refused}"
        );
    });
}

#[test]
fn restoring_a_first_sync_backup_resets_the_marker_of_the_restored_library() {
    tauri::async_runtime::block_on(async {
        let library = Library::new().await;
        library.add_voice_memory_with_thumbnail().await;
        let archive = library.export(Some(SYNTHETIC_PASSWORD)).await.unwrap();
        library.execute(MARKER_ROW).await;

        let work = tempfile::tempdir().unwrap();
        let extracted = import(&archive, Some(SYNTHETIC_PASSWORD), work.path())
            .await
            .unwrap();
        let root = tempfile::tempdir().unwrap();
        let restored = restore_into(extracted, root.path()).await;

        assert_eq!(
            scalar(&restored, "SELECT COUNT(*) || '' FROM first_sync_backup").await,
            "0"
        );
        assert_eq!(
            scalar(
                &library.pool,
                "SELECT COUNT(*) || '' FROM first_sync_backup"
            )
            .await,
            "1"
        );
    });
}

struct Recorder {
    seen: std::sync::Mutex<Vec<(progress::Stage, u64, u64)>>,
    cancel_at: Option<progress::Stage>,
}

impl Recorder {
    fn new(cancel_at: Option<progress::Stage>) -> Arc<Self> {
        Arc::new(Self {
            seen: std::sync::Mutex::new(Vec::new()),
            cancel_at,
        })
    }

    fn stages(&self) -> Vec<progress::Stage> {
        let mut stages = Vec::new();
        for (stage, _, _) in self.seen.lock().unwrap().iter() {
            if stages.last() != Some(stage) {
                stages.push(*stage);
            }
        }
        stages
    }
}

impl Report for Recorder {
    fn report(&self, stage: progress::Stage, done: u64, total: u64) -> Result<(), String> {
        if self.cancel_at == Some(stage) {
            return Err(progress::CANCELLED.to_string());
        }
        self.seen.lock().unwrap().push((stage, done, total));
        Ok(())
    }
}

#[test]
fn export_reports_every_stage_in_order_and_ends_each_counted_stage_complete() {
    use progress::Stage::*;
    tauri::async_runtime::block_on(async {
        let library = Library::new().await;
        library.add_voice_memory_with_thumbnail().await;
        let recorder = Recorder::new(None);

        build_archive_reporting(
            &library.pool,
            &library.attachments,
            &library.export_dir(),
            Some(SYNTHETIC_PASSWORD.to_string()),
            recorder.clone(),
        )
        .await
        .unwrap();

        assert_eq!(
            recorder.stages(),
            vec![Snapshot, Checking, Packing, Verifying, Matching, Encrypting]
        );
        let seen = recorder.seen.lock().unwrap();
        for stage in [Checking, Packing, Verifying, Matching] {
            let (_, done, total) = seen.iter().rev().find(|entry| entry.0 == stage).unwrap();
            assert!(*total > 0, "{stage:?} has a total");
            assert_eq!(done, total, "{stage:?} finishes at its total");
        }
    });
}

#[test]
fn cancelling_during_packing_stops_the_export_with_the_cancel_message() {
    tauri::async_runtime::block_on(async {
        let library = Library::new().await;
        library.add_voice_memory_with_thumbnail().await;

        let outcome = build_archive_reporting(
            &library.pool,
            &library.attachments,
            &library.export_dir(),
            None,
            Recorder::new(Some(progress::Stage::Packing)),
        )
        .await;

        assert_eq!(outcome.unwrap_err(), progress::CANCELLED);
        assert!(!library.export_dir().join("archive.nostuva").exists());
    });
}

#[test]
fn protected_spaces_are_detected_from_the_vault_table() {
    tauri::async_runtime::block_on(async {
        let library = Library::new().await;
        assert!(!has_protected_spaces(&library.pool).await.unwrap());

        let descriptor = vec![7u8; 131];
        sqlx::query("INSERT INTO vault_spaces (space_id, descriptor, epoch) VALUES (?, ?, 1)")
            .bind("a".repeat(32))
            .bind(descriptor)
            .execute(&library.pool)
            .await
            .unwrap();

        assert!(has_protected_spaces(&library.pool).await.unwrap());
    });
}

#[test]
fn pdf_original_and_editable_annotation_layer_survive_backup_export_import_and_schema_restore() {
    tauri::async_runtime::block_on(async {
        use crate::pdf_annotations::tests::{seed_pdf, layer, target, PDF_ORIGINAL};
        use crate::commands::pdf_annotations::{save_plain_layer, load_layer};
        use crate::storage_paths::attachment_relpath;
        let library = Library::new().await;
        let original = seed_pdf(&library.pool, &library.attachments, "pdf-memory").await;
        let layer = layer("backup-layer");
        let revision = save_plain_layer(&library.pool, &library.attachments, "pdf-memory", &original, None, &layer.encode().unwrap()).await.unwrap();
        let archive = library.export(Some(SYNTHETIC_PASSWORD)).await.unwrap();
        let work = tempfile::tempdir().unwrap();
        let extracted = import(&archive, Some(SYNTHETIC_PASSWORD), work.path()).await.unwrap();
        let root = tempfile::tempdir().unwrap();
        let restored = restore_into(extracted, root.path()).await;
        assert_eq!(validate_database(&restored).await.unwrap(), LATEST_VERSION);
        let attachments = root.path().join("local/attachments");
        let state = load_layer(&restored, &attachments, &crate::vault_session::Sessions::default(), &target("pdf-memory", &original)).await.unwrap();
        assert_eq!(state.layer, Some(layer));
        assert_eq!(state.revision, Some(revision));
        assert_eq!(fs::read(attachments.join(attachment_relpath(&original, "application/pdf"))).unwrap(), PDF_ORIGINAL);
    });
}

#[test]
fn pdf_layers_survive_protection_and_encrypted_backup_without_retired_plaintext() {
    tauri::async_runtime::block_on(async {
        use crate::pdf_annotations::tests::{seed_pdf, layer, target};
        use crate::commands::pdf_annotations::{save_plain_layer, load_layer, PdfAnnotationTarget};
        use crate::commands::spaces::protect::{protect_space, Dirs};
        use crate::commands::spaces::protect::tests::fixture::{cheap_kdf, VAULT_PASSWORD};
        use crate::vault_session::{unlock_space, Sessions};
        let library = Library::new().await;
        let original = seed_pdf(&library.pool, &library.attachments, "pdf-memory").await;
        library.execute("INSERT INTO spaces (id, slug) VALUES ('pdf-space', 'pdf-space')").await;
        library.execute("INSERT INTO space_memories (space_id, memory_id) VALUES ('pdf-space', 'pdf-memory')").await;
        let old = layer("retired-pdf-layer");
        let old_revision = save_plain_layer(&library.pool, &library.attachments, "pdf-memory", &original, None, &old.encode().unwrap()).await.unwrap();
        let current = layer("protected-pdf-layer");
        let revision = save_plain_layer(&library.pool, &library.attachments, "pdf-memory", &original, Some(&old_revision), &current.encode().unwrap()).await.unwrap();
        assert!(!library.attachments.join(crate::storage_paths::attachment_relpath(&old_revision, crate::pdf_annotations::LAYER_MIME)).exists());
        let dirs = Dirs { attachments: library.attachments.clone(), opened_copies: None };
        let device = crate::sync::versions::DeviceId::parse("pdf-device").unwrap();
        protect_space(&library.pool, &dirs, crate::commands::spaces::protect::ProtectRequest { space_id: "pdf-space".to_string(), password: VAULT_PASSWORD.to_string(), device, kdf: cheap_kdf() }).await.unwrap();
        assert!(load_layer(&library.pool, &library.attachments, &Sessions::default(), &target("pdf-memory", &original)).await.is_err());
        assert!(!library.attachments.join(crate::storage_paths::attachment_relpath(&revision, crate::pdf_annotations::LAYER_MIME)).exists());
        let vault: String = sqlx::query_scalar("SELECT space_id FROM vault_spaces").fetch_one(&library.pool).await.unwrap();
        let sessions = Sessions::default();
        let opened = unlock_space(&sessions, &library.pool, &vault, VAULT_PASSWORD).await.unwrap();
        let id = opened.projection.list().next().unwrap().aggregate.memory.id.clone();
        let archive = library.export(Some(SYNTHETIC_PASSWORD)).await.unwrap();
        let work = tempfile::tempdir().unwrap();
        let extracted = import(&archive, Some(SYNTHETIC_PASSWORD), work.path()).await.unwrap();
        let root = tempfile::tempdir().unwrap();
        let restored = restore_into(extracted, root.path()).await;
        let sessions = Sessions::default();
        let opened = unlock_space(&sessions, &restored, &vault, VAULT_PASSWORD).await.unwrap();
        let target = PdfAnnotationTarget { memory_id: id, original_content_hash: original, space_id: Some(vault), epoch: Some(opened.epoch.0) };
        let state = load_layer(&restored, &root.path().join("local/attachments"), &sessions, &target).await.unwrap();
        assert_eq!(state.layer, Some(current));
        assert_eq!(state.revision, Some(revision));
    });
}

#[test]
fn a_current_schema_backup_restores_content_and_rejects_changed_history() {
    tauri::async_runtime::block_on(async {
        let work = tempfile::tempdir().unwrap();
        let database = work.path().join("current.db");
        let pool = testing::open_pool(&database).await;
        crate::migrations::sqlx_migrator(crate::migrations::REGISTRY)
            .run(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO spaces (id, slug) VALUES ('fresh-space', 'fresh-space')").execute(&pool).await.unwrap();
        testing::insert_memory(
            &pool,
            "retained",
            Some("Retained current library"),
            Some("Kept body"),
        )
        .await;
        pool.close().await;
        let attachments = work.path().join("attachments");
        fs::create_dir(&attachments).unwrap();
        let archive_path = work.path().join("current.zip");
        archive::create(&database, &attachments, &[], LATEST_VERSION, &archive_path).unwrap();
        let extracted = import(&archive_path, None, work.path()).await.unwrap();
        let restored = snapshot_pool(&extracted.path().join("database.sqlite"))
            .await
            .unwrap();
        assert_eq!(validate_database(&restored).await.unwrap(), LATEST_VERSION);
        let body: String = sqlx::query_scalar("SELECT body FROM memories WHERE id = 'retained'")
            .fetch_one(&restored)
            .await
            .unwrap();
        assert_eq!(body, "Kept body");
        let columns: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pragma_table_info('spaces') WHERE name = 'hide_from_dashboard'").fetch_one(&restored).await.unwrap();
        assert_eq!(columns, 1);
        let hidden: i64 = sqlx::query_scalar("SELECT hide_from_dashboard FROM spaces WHERE id = 'fresh-space'").fetch_one(&restored).await.unwrap();
        assert_eq!(hidden, 0);
        restored.close().await;
        let pool = testing::open_pool(&database).await;
        sqlx::query("UPDATE _sqlx_migrations SET checksum = X'00' WHERE version = 1")
            .execute(&pool)
            .await
            .unwrap();
        pool.close().await;
        let changed = work.path().join("changed-history.zip");
        archive::create(&database, &attachments, &[], LATEST_VERSION, &changed).unwrap();
        let error = import(&changed, None, work.path()).await.unwrap_err();
        assert!(error.contains("migration history"), "{error}");
    });
}

#[test]
fn hidden_space_setting_survives_archive_import_and_restore() {
    tauri::async_runtime::block_on(async {
        let library = Library::new().await;
        library.add_voice_memory_with_thumbnail().await;
        library.add_unprotected_space().await;
        crate::commands::spaces::dashboard::set_visibility(&library.pool, "open", true).await.unwrap();
        let archive = library.export(None).await.unwrap();
        let work = tempfile::tempdir().unwrap();
        let extracted = import(&archive, None, work.path()).await.unwrap();
        let root = tempfile::tempdir().unwrap();
        let restored = restore_into(extracted, root.path()).await;
        assert_eq!(crate::commands::spaces::dashboard::hidden_memory_ids(&restored).await.unwrap(), ["voice"]);
        assert_eq!(scalar(&restored, "SELECT COUNT(*) || '' FROM memories").await, "1");
    });
}

#[test]
fn ui_preferences_and_migration_marker_survive_archive_restore() {
    tauri::async_runtime::block_on(async {
        let library = Library::new().await;
        let legacy = [
            ("nostuva:scene", "off"),
            ("nostuva:scene-motion", "calm"),
            ("nostuva:scene-time", "lock"),
            ("nostuva:scene-hour", "7.5"),
            (
                "nostuva.writing-space",
                r#"{"countMode":"words","panelSection":"note"}"#,
            ),
            ("nostuva.keyboard-height", "355"),
            ("nostuva.panel-placement", "floating"),
            (
                "nostuva.counter.confirmedPastDays",
                r#"["memory:2026-11-15"]"#,
            ),
            (
                "nostuva.posterFailures.v1",
                r#"{"video:attachment":{"at":1799999999000,"strikes":2}}"#,
            ),
        ]
        .into_iter()
        .map(|(key, value)| (key.to_string(), Some(value.to_string())))
        .collect();
        let original =
            crate::commands::ui_preferences::initialize(&library.pool, &legacy, 1800000000000)
                .await
                .unwrap();
        let archive = library.export(None).await.unwrap();
        let work = tempfile::tempdir().unwrap();
        let extracted = import(&archive, None, work.path()).await.unwrap();
        let root = tempfile::tempdir().unwrap();
        let restored = restore_into(extracted, root.path()).await;
        let stale = [("nostuva:scene".to_string(), Some("on".to_string()))]
            .into_iter()
            .collect();
        let imported =
            crate::commands::ui_preferences::initialize(&restored, &stale, 1800000000000)
                .await
                .unwrap();
        assert_eq!(imported, original);
        assert_eq!(imported.keyboard_height, Some(355.0));
        assert_eq!(imported.panel_placement, "floating");
        assert_eq!(imported.poster_failures.len(), 1);
    });
}
