//! A new backup saved over an earlier one: a failure before the new
//! file replaces the old one keeps the old file and its record; a failure after
//! it removes the new file and the record.

use std::fs;
use std::io;
use std::path::PathBuf;

use super::fixture::{exists, BreaksAfterWriting, Damage, Library};
use crate::sync::first_backup::coordinator;
use crate::sync::first_backup::destination::{write_failure, FileDestination};
use crate::sync::first_backup::error::FirstBackupError;
use crate::sync::first_backup::marker::{self, FirstSyncBackup};

use super::fixture::PASSWORD;

struct Earlier {
    bytes: Vec<u8>,
    record: FirstSyncBackup,
}

async fn back_up_once(library: &Library) -> Earlier {
    library.back_up().await.unwrap();
    Earlier {
        bytes: fs::read(&library.saved).unwrap(),
        record: marker::read(&library.pool).await.unwrap().unwrap(),
    }
}

async fn assert_earlier_backup_stands(library: &Library, earlier: &Earlier) {
    assert_eq!(fs::read(&library.saved).unwrap(), earlier.bytes);
    assert_eq!(
        marker::read(&library.pool).await.unwrap().as_ref(),
        Some(&earlier.record)
    );
    assert!(!exists(&partial_of(library)));
}

fn partial_of(library: &Library) -> PathBuf {
    library.saved.with_file_name("backup.nostuva.partial")
}

#[tokio::test]
async fn no_room_at_the_chosen_location_keeps_the_earlier_backup_and_its_record() {
    let library = Library::new().await;
    let earlier = back_up_once(&library).await;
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
    assert_earlier_backup_stands(&library, &earlier).await;
}

#[tokio::test]
async fn a_copy_cut_off_before_the_rename_keeps_the_earlier_backup_and_its_record() {
    let library = Library::new().await;
    let earlier = back_up_once(&library).await;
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
    assert_earlier_backup_stands(&library, &earlier).await;
}

#[tokio::test]
async fn a_partial_file_that_cannot_be_written_keeps_the_earlier_backup_and_its_record() {
    let library = Library::new().await;
    let earlier = back_up_once(&library).await;
    fs::create_dir(partial_of(&library)).unwrap();

    let error = coordinator::create(&library.context(), PASSWORD, || async {
        Ok(Some(library.file_destination()))
    })
    .await
    .unwrap_err();

    assert!(matches!(error, FirstBackupError::Destination(_)));
    fs::remove_dir(partial_of(&library)).unwrap();
    assert_earlier_backup_stands(&library, &earlier).await;
}

#[tokio::test]
async fn a_failure_after_the_rename_removes_the_new_file_and_the_record() {
    let library = Library::new().await;
    back_up_once(&library).await;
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
    assert!(!exists(&library.saved));
    assert!(!exists(&partial_of(&library)));
    assert!(marker::read(&library.pool).await.unwrap().is_none());
}

#[test]
fn a_full_disk_reports_the_backup_size_and_the_free_space() {
    let error = write_failure(
        io::Error::from(io::ErrorKind::StorageFull),
        250_000_000,
        Some(40_000_000),
    );

    assert_eq!(
        error,
        FirstBackupError::LowDisk {
            required: 250_000_000,
            available: Some(40_000_000)
        }
    );
    assert_eq!(
        error.to_string(),
        "Not enough free space for the backup: about 250 MB needed, 40 MB available."
    );
    assert_eq!(
        write_failure(
            io::Error::from(io::ErrorKind::StorageFull),
            250_000_000,
            None
        )
        .to_string(),
        "Not enough free space for the backup: about 250 MB needed."
    );
    assert!(matches!(
        write_failure(io::Error::from(io::ErrorKind::PermissionDenied), 1, None),
        FirstBackupError::Destination(_)
    ));
}
