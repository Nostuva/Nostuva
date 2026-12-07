use std::fs;

use super::fixture::Library;
use crate::migrations::{LATEST_VERSION, OLDEST_VERSION};
use crate::sync::first_backup::gate::{self, Blocker};
use crate::sync::first_backup::marker::{self, FirstSyncBackup};

async fn record(library: &Library, schema_version: i64) -> FirstSyncBackup {
    library.back_up().await.unwrap();
    let mut backup = marker::read(&library.pool).await.unwrap().unwrap();
    backup.schema_version = schema_version;
    marker::write(&library.pool, &backup).await.unwrap();
    backup
}

#[tokio::test]
async fn a_recorded_backup_that_was_deleted_blocks_sync() {
    let library = Library::new().await;
    record(&library, LATEST_VERSION).await;
    fs::remove_file(&library.saved).unwrap();

    let status = gate::status(&library.pool, &library.config).await.unwrap();

    assert_eq!(status.blockers, vec![Blocker::BackupFileMissing]);
}

#[tokio::test]
async fn a_recorded_backup_whose_size_changed_blocks_sync() {
    let library = Library::new().await;
    record(&library, LATEST_VERSION).await;
    fs::write(&library.saved, b"replaced").unwrap();

    let status = gate::status(&library.pool, &library.config).await.unwrap();

    assert_eq!(status.blockers, vec![Blocker::BackupFileChanged]);
}

#[tokio::test]
async fn a_marker_from_a_newer_schema_blocks_sync() {
    let library = Library::new().await;
    record(&library, LATEST_VERSION + 1).await;

    let status = gate::status(&library.pool, &library.config).await.unwrap();

    assert_eq!(status.blockers, vec![Blocker::BackupSchemaUnsupported]);
}

#[tokio::test]
async fn a_marker_from_any_supported_schema_lets_sync_start() {
    for supported in [OLDEST_VERSION, LATEST_VERSION] {
        let library = Library::new().await;
        record(&library, supported).await;

        let status = gate::status(&library.pool, &library.config).await.unwrap();

        assert!(status.ready, "schema {supported}: {:?}", status.blockers);
    }
}

#[tokio::test]
async fn a_marker_for_an_on_device_uri_is_trusted_without_a_file_check() {
    let library = Library::new().await;
    let mut backup = record(&library, LATEST_VERSION).await;
    backup.archive_path = "content://documents/primary/backup.nostuva".into();
    marker::write(&library.pool, &backup).await.unwrap();

    let status = gate::status(&library.pool, &library.config).await.unwrap();

    assert!(status.ready);
}

#[tokio::test]
async fn the_marker_table_accepts_only_one_row() {
    let library = Library::new().await;
    let backup = record(&library, LATEST_VERSION).await;

    let duplicate = sqlx::query("INSERT INTO first_sync_backup VALUES (2, 'x', ?, 1, 1, 1)")
        .bind(&backup.archive_sha256)
        .execute(&library.pool)
        .await;

    assert!(duplicate.is_err());
}

#[tokio::test]
async fn a_current_schema_marker_allows_sync() {
    let library = Library::new().await;
    record(&library, LATEST_VERSION).await;
    assert!(gate::status(&library.pool, &library.config)
        .await
        .unwrap()
        .blockers
        .is_empty());
}

#[tokio::test]
async fn an_invalid_schema_marker_is_refused_without_replacing_the_valid_backup() {
    let library = Library::new().await;
    let valid = record(&library, LATEST_VERSION).await;
    let mut invalid = valid.clone();
    invalid.schema_version = 0;
    let error = marker::write(&library.pool, &invalid).await.unwrap_err();
    assert!(
        error.contains("CHECK constraint failed: schema_version >= 1"),
        "{error}"
    );
    assert_eq!(marker::read(&library.pool).await.unwrap(), Some(valid));
    assert!(
        gate::status(&library.pool, &library.config)
            .await
            .unwrap()
            .ready
    );
}
