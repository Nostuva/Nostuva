use std::fs;
use std::sync::atomic::{AtomicBool, Ordering};

use super::fixture::{exists, BreaksAfterWriting, Damage, Library, PASSWORD};
use crate::commands::backup::fingerprint;
use crate::migrations::LATEST_VERSION;
use crate::sync::first_backup::coordinator::{self, Outcome};
use crate::sync::first_backup::destination::FileDestination;
use crate::sync::first_backup::error::FirstBackupError;
use crate::sync::first_backup::gate::{self, Blocker};
use crate::sync::first_backup::marker;

async fn no_destination_chosen() -> Result<Option<FileDestination>, String> {
    Ok(None)
}

#[tokio::test]
async fn success_writes_the_marker_only_for_a_verified_encrypted_archive() {
    let library = Library::new().await;
    assert!(marker::read(&library.pool).await.unwrap().is_none());

    let Outcome::Completed(backup) = library.back_up().await.unwrap() else {
        panic!("backup should complete");
    };

    let recorded = marker::read(&library.pool).await.unwrap().unwrap();
    assert_eq!(recorded, backup);
    assert_eq!(recorded.archive_path, library.saved.to_string_lossy());
    assert_eq!(recorded.schema_version, LATEST_VERSION);
    let (bytes, sha256) = fingerprint(fs::File::open(&library.saved).unwrap()).unwrap();
    assert_eq!(
        (recorded.archive_bytes, recorded.archive_sha256),
        (bytes, sha256)
    );
    let header = fs::read(&library.saved).unwrap();
    assert!(header.starts_with(b"NOSTENC1"));
    assert!(!exists(&library.work));
    assert!(!exists(&library.saved.with_extension("nostuva.partial")));
}

#[tokio::test]
async fn sync_start_is_refused_without_a_marker_and_allowed_after_a_verified_backup() {
    let library = Library::new().await;

    let refused = gate::require_ready(&library.pool, &library.config)
        .await
        .unwrap_err();
    assert!(refused.contains("verified, password-protected backup"));

    library.back_up().await.unwrap();

    gate::require_ready(&library.pool, &library.config)
        .await
        .unwrap();
}

#[tokio::test]
async fn cancel_leaves_sync_disabled_and_no_staging_behind() {
    let library = Library::new().await;

    let outcome = coordinator::create(&library.context(), PASSWORD, no_destination_chosen)
        .await
        .unwrap();

    assert_eq!(outcome, Outcome::Cancelled);
    assert!(marker::read(&library.pool).await.unwrap().is_none());
    assert!(!exists(&library.work));
    assert!(!exists(&library.saved));
    assert!(gate::require_ready(&library.pool, &library.config)
        .await
        .is_err());
}

#[tokio::test]
async fn a_backup_without_a_password_is_refused_before_anything_is_built() {
    let library = Library::new().await;

    let error = coordinator::create(&library.context(), "", no_destination_chosen)
        .await
        .unwrap_err();

    assert_eq!(error, FirstBackupError::PasswordRequired);
    assert!(!exists(&library.work));
    assert!(marker::read(&library.pool).await.unwrap().is_none());
}

#[tokio::test]
async fn wrong_password_does_not_open_the_recorded_backup_and_keeps_the_marker() {
    let library = Library::new().await;
    library.back_up().await.unwrap();
    let before = marker::read(&library.pool).await.unwrap();

    let error = coordinator::verify_recorded(
        &library.context(),
        &library.file_destination(),
        "not-the-password",
    )
    .await
    .unwrap_err();

    assert_eq!(error, FirstBackupError::WrongPassword);
    assert_eq!(marker::read(&library.pool).await.unwrap(), before);
    coordinator::verify_recorded(&library.context(), &library.file_destination(), PASSWORD)
        .await
        .unwrap();
}

#[tokio::test]
async fn low_disk_in_the_staging_area_stops_before_any_archive_is_built() {
    let library = Library::new().await;

    let error = coordinator::create(
        &library.context_with_space(|_| Some(1024)),
        PASSWORD,
        no_destination_chosen,
    )
    .await
    .unwrap_err();

    assert!(matches!(
        error,
        FirstBackupError::LowDisk {
            available: Some(1024),
            ..
        }
    ));
    assert!(marker::read(&library.pool).await.unwrap().is_none());
    assert!(!exists(&library.work.join("archive.nostuva")));
}

#[tokio::test]
async fn low_disk_at_the_chosen_location_leaves_no_file_and_no_marker() {
    let library = Library::new().await;
    let destination = FileDestination::with_space_probe(library.saved.clone(), |_| Some(10));

    let error = coordinator::create(&library.context(), PASSWORD, || async move {
        Ok(Some(destination))
    })
    .await
    .unwrap_err();

    assert!(matches!(
        error,
        FirstBackupError::LowDisk {
            available: Some(10),
            ..
        }
    ));
    assert!(marker::read(&library.pool).await.unwrap().is_none());
    assert!(!exists(&library.saved));
}

#[tokio::test]
async fn an_interrupted_copy_leaves_no_marker_and_the_next_attempt_succeeds() {
    let library = Library::new().await;
    fs::create_dir_all(library.work.join("isolated-restore")).unwrap();
    fs::write(
        library.work.join("archive.nostuva"),
        b"left by a killed run",
    )
    .unwrap();
    let interrupted = BreaksAfterWriting {
        inner: library.file_destination(),
        damage: Damage::InterruptedCopy,
    };

    let error = coordinator::create(&library.context(), PASSWORD, || async move {
        Ok(Some(interrupted))
    })
    .await
    .unwrap_err();

    assert!(matches!(error, FirstBackupError::Destination(_)));
    assert!(marker::read(&library.pool).await.unwrap().is_none());
    assert!(!exists(&library.saved));
    assert!(!exists(
        &library.saved.with_file_name("backup.nostuva.partial")
    ));

    fs::write(
        library.saved.with_file_name("backup.nostuva.partial"),
        b"stale",
    )
    .unwrap();
    assert!(matches!(
        library.back_up().await.unwrap(),
        Outcome::Completed(_)
    ));
    assert!(!exists(
        &library.saved.with_file_name("backup.nostuva.partial")
    ));
}

#[tokio::test]
async fn a_saved_file_that_differs_from_the_built_archive_is_not_recorded() {
    let library = Library::new().await;
    let damaged = BreaksAfterWriting {
        inner: library.file_destination(),
        damage: Damage::TruncatedOnDisk,
    };

    let error = coordinator::create(
        &library.context(),
        PASSWORD,
        || async move { Ok(Some(damaged)) },
    )
    .await
    .unwrap_err();

    assert!(matches!(error, FirstBackupError::Verification(_)));
    assert!(marker::read(&library.pool).await.unwrap().is_none());
    assert!(!exists(&library.saved));
}

#[tokio::test]
async fn a_failed_retry_over_the_recorded_file_does_not_leave_a_stale_marker() {
    let library = Library::new().await;
    library.back_up().await.unwrap();
    let damaged = BreaksAfterWriting {
        inner: library.file_destination(),
        damage: Damage::TruncatedOnDisk,
    };

    coordinator::create(
        &library.context(),
        PASSWORD,
        || async move { Ok(Some(damaged)) },
    )
    .await
    .unwrap_err();

    assert!(marker::read(&library.pool).await.unwrap().is_none());
}

#[tokio::test]
async fn a_pending_restore_blocks_both_the_backup_and_sync() {
    let library = Library::new().await;
    library.back_up().await.unwrap();
    library.start_pending_restore();

    let status = gate::status(&library.pool, &library.config).await.unwrap();
    assert!(!status.ready);
    assert_eq!(status.blockers, vec![Blocker::PendingRestore]);

    let error = coordinator::create(&library.context(), PASSWORD, no_destination_chosen)
        .await
        .unwrap_err();
    assert_eq!(error, FirstBackupError::Blocked(Blocker::PendingRestore));
}

#[tokio::test]
async fn an_interrupted_restore_staging_directory_still_counts_as_pending() {
    let library = Library::new().await;
    library.back_up().await.unwrap();
    let pending = library.config.join("import-pending");
    fs::create_dir_all(&pending).unwrap();
    fs::write(pending.join("database.sqlite"), b"half copied").unwrap();

    let error = gate::require_ready(&library.pool, &library.config)
        .await
        .unwrap_err();

    assert!(error.contains("restore is pending"));
}

#[tokio::test]
async fn the_destination_is_never_asked_for_when_the_archive_cannot_be_built() {
    let library = Library::new().await;
    fs::remove_file(library.attachments.join("photo.bin")).unwrap();
    let asked = AtomicBool::new(false);

    let error = coordinator::create(&library.context(), PASSWORD, || {
        asked.store(true, Ordering::SeqCst);
        no_destination_chosen()
    })
    .await
    .unwrap_err();

    assert!(matches!(error, FirstBackupError::Archive(message) if message.contains("missing")));
    assert!(!asked.load(Ordering::SeqCst));
    assert!(marker::read(&library.pool).await.unwrap().is_none());
}
