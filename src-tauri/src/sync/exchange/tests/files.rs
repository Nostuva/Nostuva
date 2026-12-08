use super::fixture::*;

#[tokio::test]
async fn attachment_files_and_thumbnails_arrive_whole_before_the_memory_appears() {
    let sender = Peer::new("device-a").await;
    let receiver = Peer::new("device-b").await;
    sender.add_note("pictured", "Pictured", "with a file").await;
    let big: Vec<u8> = (0..700_000u32).map(|i| (i % 253) as u8).collect();
    let hash = sender.add_file("pictured", &big, true).await;

    let report = pull_between(&receiver, &sender).await.unwrap();

    assert!(report.is_complete(), "{:?}", report.rejected);
    assert_eq!(report.requested_files, 2);
    assert_eq!(receiver.file_bytes(&hash).as_deref(), Some(big.as_slice()));
    let thumbnail = crate::storage_paths::thumbnail_relpath(&hash);
    assert_eq!(
        std::fs::read(receiver.attachments().join(thumbnail)).unwrap(),
        b"thumbnail bytes"
    );
    assert_eq!(
        receiver
            .count("SELECT COUNT(*) FROM memory_attachments")
            .await,
        1
    );
    assert_eq!(
        receiver.aggregate_bytes("pictured").await,
        sender.aggregate_bytes("pictured").await
    );
}

#[tokio::test]
async fn a_file_the_other_device_lacks_blocks_that_memory_and_is_reported() {
    let sender = Peer::new("device-a").await;
    let receiver = Peer::new("device-b").await;
    sender
        .add_note("pictured", "Pictured", "file missing")
        .await;
    sender.add_note("plain", "Plain", "no file").await;
    let hash = sender.add_file("pictured", b"will vanish", false).await;
    std::fs::remove_file(
        sender
            .attachments()
            .join(crate::storage_paths::attachment_relpath(&hash, "image/png")),
    )
    .unwrap();

    let report = pull_between(&receiver, &sender).await.unwrap();

    assert!(!report.is_complete());
    assert!(report.rejected.iter().any(|r| r.what.starts_with("file ")));
    assert_eq!(receiver.memory_ids().await, vec!["plain".to_string()]);
    assert_eq!(receiver.count("SELECT COUNT(*) FROM attachments").await, 0);
}

#[tokio::test]
async fn a_corrupted_file_is_refused_and_never_published() {
    let sender = Peer::new("device-a").await;
    let receiver = Peer::new("device-b").await;
    sender.add_note("pictured", "Pictured", "corrupt").await;
    let hash = sender.add_file("pictured", b"original bytes", false).await;
    std::fs::write(
        sender
            .attachments()
            .join(crate::storage_paths::attachment_relpath(&hash, "image/png")),
        b"tampered bytes",
    )
    .unwrap();

    let report = pull_between(&receiver, &sender).await.unwrap();

    assert!(!report.is_complete());
    assert!(receiver.file_bytes(&hash).is_none());
    assert_eq!(receiver.count("SELECT COUNT(*) FROM memories").await, 0);
}

fn thumbnail_path(peer: &Peer, hash: &str) -> std::path::PathBuf {
    peer.attachments()
        .join(crate::storage_paths::thumbnail_relpath(hash))
}

#[tokio::test]
async fn a_thumbnail_damaged_at_rest_on_the_sender_is_refused_and_never_published() {
    let sender = Peer::new("device-a").await;
    let receiver = Peer::new("device-b").await;
    sender.add_note("pictured", "Pictured", "thumb").await;
    let hash = sender.add_file("pictured", b"original bytes", true).await;
    std::fs::write(thumbnail_path(&sender, &hash), b"thumbnail bytez").unwrap();

    let report = pull_between(&receiver, &sender).await.unwrap();

    assert!(!report.is_complete());
    assert!(report
        .rejected
        .iter()
        .any(|r| r.what == format!("file {hash}") && r.reason.contains("does not match")));
    assert!(!thumbnail_path(&receiver, &hash).exists());
    assert_eq!(
        receiver.file_bytes(&hash).as_deref(),
        Some(&b"original bytes"[..])
    );
}

#[tokio::test]
async fn a_damaged_thumbnail_is_accepted_once_the_sender_holds_it_intact_again() {
    let sender = Peer::new("device-a").await;
    let receiver = Peer::new("device-b").await;
    sender.add_note("pictured", "Pictured", "thumb").await;
    let hash = sender.add_file("pictured", b"original bytes", true).await;
    std::fs::write(thumbnail_path(&sender, &hash), b"thumbnail bytez").unwrap();
    pull_between(&receiver, &sender).await.unwrap();
    std::fs::write(thumbnail_path(&sender, &hash), b"thumbnail bytes").unwrap();

    let report = pull_between(&receiver, &sender).await.unwrap();

    assert!(report.is_complete(), "{:?}", report.rejected);
    assert_eq!(
        std::fs::read(thumbnail_path(&receiver, &hash)).unwrap(),
        b"thumbnail bytes"
    );
    assert_eq!(receiver.count("SELECT COUNT(*) FROM memories").await, 1);
}

#[tokio::test]
async fn a_thumbnail_without_a_recorded_hash_is_hashed_by_its_owner_before_it_is_offered() {
    let sender = Peer::new("device-a").await;
    let receiver = Peer::new("device-b").await;
    sender.add_note("pictured", "Pictured", "thumb").await;
    let hash = sender.add_file("pictured", b"original bytes", true).await;
    sender
        .exec("UPDATE attachment_thumbs SET content_sha256 = NULL")
        .await;

    let report = pull_between(&receiver, &sender).await.unwrap();

    assert!(report.is_complete(), "{:?}", report.rejected);
    assert_eq!(
        std::fs::read(thumbnail_path(&receiver, &hash)).unwrap(),
        b"thumbnail bytes"
    );
    let recorded: Option<String> =
        sqlx::query_scalar("SELECT content_sha256 FROM attachment_thumbs")
            .fetch_one(sender.pool())
            .await
            .unwrap();
    assert_eq!(
        recorded,
        Some(crate::thumbnail_hash::of_bytes(b"thumbnail bytes"))
    );
}

#[tokio::test]
async fn recording_a_thumbnail_hash_does_not_mark_the_memory_for_a_new_version() {
    let sender = Peer::new("device-a").await;
    sender.add_note("pictured", "Pictured", "thumb").await;
    sender.add_file("pictured", b"original bytes", true).await;
    sender
        .exec("UPDATE sync_resource_versions SET committed_revision = local_revision")
        .await;

    sender
        .exec("UPDATE attachment_thumbs SET content_sha256 = 'a'")
        .await;

    assert_eq!(
        sender
            .count("SELECT COUNT(*) FROM sync_resource_versions WHERE is_dirty = 1")
            .await,
        0
    );
}

#[tokio::test]
async fn a_file_that_is_already_present_is_not_requested_again() {
    let sender = Peer::new("device-a").await;
    let receiver = Peer::new("device-b").await;
    sender.add_note("one", "One", "first").await;
    let hash = sender.add_file("one", b"shared bytes", false).await;
    sender.add_note("two", "Two", "second").await;
    sender.add_file("two", b"shared bytes", false).await;
    pull_between(&receiver, &sender).await.unwrap();
    assert_eq!(
        receiver.file_bytes(&hash).as_deref(),
        Some(&b"shared bytes"[..])
    );

    sender.add_note("three", "Three", "third").await;
    sender.add_file("three", b"shared bytes", false).await;
    let report = pull_between(&receiver, &sender).await.unwrap();

    assert_eq!(report.requested_files, 0);
    assert_eq!(report.inserted, 1);
}

#[tokio::test]
async fn a_thumbnail_that_differs_between_devices_is_kept_as_it_is_and_does_not_break_the_run() {
    let a = Peer::new("device-a").await;
    let b = Peer::new("device-b").await;
    a.add_note("on-a", "On A", "shares a file").await;
    let hash = a.add_file("on-a", b"identical bytes", true).await;
    b.add_note("on-b", "On B", "shares the same file").await;
    b.add_file("on-b", b"identical bytes", true).await;
    let thumbnail = b
        .attachments()
        .join(crate::storage_paths::thumbnail_relpath(&hash));
    std::fs::write(&thumbnail, b"another encoder's thumbnail, longer").unwrap();

    let (into_a, into_b) = sync_both(&a, &b).await;

    assert!(into_a.is_complete(), "{:?}", into_a.rejected);
    assert!(into_b.is_complete(), "{:?}", into_b.rejected);
    assert_eq!(into_b.requested_files, 0);
    assert_eq!(
        std::fs::read(&thumbnail).unwrap(),
        b"another encoder's thumbnail, longer"
    );
}

#[test]
fn paths_that_leave_the_attachments_folder_are_refused() {
    use crate::sync::exchange::safe_join_for_tests as safe_join;
    let root = std::path::Path::new("/data/attachments");
    assert!(safe_join(root, "../outside").is_err());
    assert!(safe_join(root, "/etc/passwd").is_err());
    assert!(safe_join(root, "ab/../../x").is_err());
    assert!(safe_join(root, "").is_err());
    assert!(safe_join(root, "ab/cd/file.png").is_ok());
}

#[tokio::test]
async fn metadata_removal_syncs_clean_content_and_keeps_the_memory_date() {
    use crate::commands::ingest::{compute_hash, replace_memory_media, store_import};
    use crate::media::location::{carries_location, clean};
    use crate::storage_paths::attachment_relpath;
    use crate::structs::IngestInput;

    let sender = Peer::new("metadata-source").await;
    let receiver = Peer::new("metadata-peer").await;
    let original = include_bytes!("../../../../fixtures/location/geotagged.jpg");
    let mime = "image/jpeg";
    let hash = compute_hash(original);
    let date = 1_700_000_000_000i64;
    let input = IngestInput {
        bytes_base64: String::new(),
        original_name: Some("metadata.jpg".into()),
        mime_type: mime.into(),
        create_memory: true,
        space_id: None,
        location_choice: None,
    };
    let imported = store_import(
        sender.pool(),
        &input,
        original,
        &sender.attachments(),
        &hash,
        original.len() as u64,
        Some(date),
    )
    .await
    .unwrap();
    let memory = imported.memory_id.unwrap();
    let first = pull_between(&receiver, &sender).await.unwrap();
    assert!(first.is_complete(), "{:?}", first.rejected);
    let received_original =
        std::fs::read(receiver.attachments().join(attachment_relpath(&hash, mime))).unwrap();
    assert!(carries_location(&received_original));

    let cleaned = clean(original.to_vec(), mime).unwrap();
    let new_hash = compute_hash(&cleaned);
    assert!(replace_memory_media(
        sender.pool(),
        &sender.attachments(),
        &memory,
        &imported.attachment_id,
        &hash,
        &cleaned,
        mime,
        false
    )
    .await
    .unwrap());
    let second = pull_between(&receiver, &sender).await.unwrap();
    assert!(second.is_complete(), "{:?}", second.rejected);
    let (received_hash, received_date): (String, i64) = sqlx::query_as(
        "SELECT a.content_hash, m.date_at
         FROM memories m JOIN memory_attachments link ON link.memory_id = m.id
         JOIN attachments a ON a.id = link.attachment_id WHERE m.id = ?",
    )
    .bind(&memory)
    .fetch_one(receiver.pool())
    .await
    .unwrap();
    assert_eq!(received_hash, new_hash);
    assert_eq!(received_date, date);
    let received = std::fs::read(
        receiver
            .attachments()
            .join(attachment_relpath(&received_hash, mime)),
    )
    .unwrap();
    assert_eq!(received, cleaned);
    assert!(!carries_location(&received));
    assert!(thumbnail_path(&receiver, &received_hash).is_file());
}
