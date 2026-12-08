use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use sha2::{Digest, Sha256};

use super::fixture::*;
use crate::storage_paths::{attachment_relpath, thumbnail_relpath};
use crate::sync::exchange::{
    collect_garbage, DiskSpace, FaultPoint, Faults, GarbagePolicy, GarbageReport,
};
use crate::sync::protocol::{ProtocolError, CHUNK_BYTES};
use crate::sync::versions::{open_conflicts, prune_payloads, record_resolution};

const MIB: usize = 1024 * 1024;

fn size_mib() -> usize {
    std::env::var("NOSTUVA_B14_MIB")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(12)
}

fn noise(len: usize, seed: u64) -> Vec<u8> {
    let mut state = seed | 1;
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 32) as u8
        })
        .collect()
}

fn sha256_of_file(path: &Path) -> String {
    hex::encode(Sha256::digest(std::fs::read(path).unwrap()))
}

fn partial_dir(peer: &Peer) -> PathBuf {
    peer.attachments().join("sync").join("partial")
}

fn partial_files(peer: &Peer) -> Vec<PathBuf> {
    match std::fs::read_dir(partial_dir(peer)) {
        Ok(entries) => entries.map(|entry| entry.unwrap().path()).collect(),
        Err(_) => Vec::new(),
    }
}

fn destination_of(peer: &Peer, hash: &str) -> PathBuf {
    peer.attachments()
        .join(attachment_relpath(hash, "image/png"))
}

struct FixedDisk(AtomicU64);

impl FixedDisk {
    fn with_free(bytes: u64) -> Arc<Self> {
        Arc::new(Self(AtomicU64::new(bytes)))
    }
}

impl DiskSpace for FixedDisk {
    fn available_bytes(&self, _path: &Path) -> std::io::Result<u64> {
        Ok(self.0.load(Ordering::SeqCst))
    }
}

struct DiskFullAtChunk {
    chunk: u64,
    fired: Mutex<bool>,
}

impl Faults for DiskFullAtChunk {
    fn reached(&self, point: FaultPoint) -> Result<(), ProtocolError> {
        if let FaultPoint::ChunkReceived { total } = point {
            if total >= self.chunk {
                *self.fired.lock().unwrap() = true;
                return Err(ProtocolError::DiskFull("simulated full disk".to_string()));
            }
        }
        Ok(())
    }
}

async fn nothing_visible(peer: &Peer, hash: &str) {
    assert_eq!(peer.count("SELECT COUNT(*) FROM memories").await, 0);
    assert_eq!(peer.count("SELECT COUNT(*) FROM attachments").await, 0);
    assert_eq!(
        peer.count("SELECT COUNT(*) FROM memory_attachments").await,
        0
    );
    assert!(!destination_of(peer, hash).exists());
}

async fn sender_with_big_file(len: usize) -> (Peer, String, Vec<u8>) {
    let sender = Peer::new("device-a").await;
    sender
        .add_note("big", "Big", "has a large attachment")
        .await;
    let bytes = noise(len, 7);
    let hash = sender.add_file("big", &bytes, false).await;
    (sender, hash, bytes)
}

#[tokio::test]
#[ignore = "pre-release: 12 MiB resumable transfer cut three times, then hashed end to end (NOSTUVA_B14_MIB resizes it)"]
async fn a_large_file_interrupted_three_times_completes_with_a_matching_hash() {
    let (sender, hash, bytes) = sender_with_big_file(size_mib() * MIB + 12_345).await;
    let mut receiver = Peer::new("device-b").await;
    let total_chunks = bytes.len().div_ceil(CHUNK_BYTES) as u64;
    let cut = total_chunks / 4;
    let mut held = 0u64;

    for round in 1..=3 {
        let kill = FailAt::arm(FaultPoint::ChunkReceived { total: cut });
        receiver.with_faults(kill.clone());
        assert!(pull_between(&receiver, &sender).await.is_err());
        assert!(kill.fired());
        receiver.restart().await;
        nothing_visible(&receiver, &hash).await;
        let partials = partial_files(&receiver);
        assert_eq!(partials.len(), 1, "round {round}");
        let now = std::fs::metadata(&partials[0]).unwrap().len();
        assert!(now > held, "round {round}: {now} bytes after {held}");
        held = now;
    }

    receiver.without_faults();
    let report = pull_between(&receiver, &sender).await.unwrap();

    assert!(report.is_complete(), "{:?}", report.rejected);
    assert_eq!(report.resumed_bytes, held);
    assert_eq!(sha256_of_file(&destination_of(&receiver, &hash)), hash);
    assert_eq!(
        std::fs::read(destination_of(&receiver, &hash)).unwrap(),
        bytes
    );
    assert!(partial_files(&receiver).is_empty());
    assert_eq!(receiver.count("SELECT COUNT(*) FROM memories").await, 1);
    assert_eq!(receiver.count("SELECT COUNT(*) FROM attachments").await, 1);
}

#[tokio::test]
async fn a_partial_whose_prefix_was_damaged_is_restarted_and_still_verifies() {
    let (sender, hash, bytes) = sender_with_big_file(5 * MIB + 99).await;
    let mut receiver = Peer::new("device-b").await;
    receiver.with_faults(FailAt::arm(FaultPoint::ChunkReceived { total: 8 }));
    assert!(pull_between(&receiver, &sender).await.is_err());
    receiver.restart().await;
    let partial = partial_files(&receiver).remove(0);
    let mut damaged = std::fs::read(&partial).unwrap();
    damaged[1000] ^= 0xff;
    std::fs::write(&partial, damaged).unwrap();

    receiver.without_faults();
    let report = pull_between(&receiver, &sender).await.unwrap();

    assert!(report.is_complete(), "{:?}", report.rejected);
    assert_eq!(report.resumed_bytes, 0);
    assert_eq!(
        std::fs::read(destination_of(&receiver, &hash)).unwrap(),
        bytes
    );
}

#[tokio::test]
async fn a_partial_longer_than_the_file_or_not_a_file_is_discarded() {
    let (sender, hash, bytes) = sender_with_big_file(2 * MIB + 5).await;
    let receiver = Peer::new("device-b").await;
    std::fs::create_dir_all(partial_dir(&receiver)).unwrap();
    let planted = partial_dir(&receiver).join(format!("file-{hash}.part"));
    std::fs::write(&planted, vec![9u8; 10 * MIB]).unwrap();

    let report = pull_between(&receiver, &sender).await.unwrap();

    assert!(report.is_complete(), "{:?}", report.rejected);
    assert_eq!(
        std::fs::read(destination_of(&receiver, &hash)).unwrap(),
        bytes
    );
    assert!(!planted.exists());
}

#[tokio::test]
async fn a_nearly_full_disk_refuses_the_transfer_and_leaves_nothing_behind() {
    let (sender, hash, _) = sender_with_big_file(size_mib() * MIB).await;
    let mut receiver = Peer::new("device-b").await;
    let disk = FixedDisk::with_free((size_mib() * MIB) as u64 + 100);
    receiver.ctx = receiver.ctx.clone().with_disk(disk.clone(), 8 * MIB as u64);

    let report = pull_between(&receiver, &sender).await.unwrap();

    assert!(report.disk_full);
    assert!(!report.is_complete());
    assert!(report
        .rejected
        .iter()
        .any(|r| r.reason.contains("available")));
    nothing_visible(&receiver, &hash).await;
    assert!(partial_files(&receiver).is_empty());

    disk.0.store(u64::MAX / 2, Ordering::SeqCst);
    let retried = pull_between(&receiver, &sender).await.unwrap();
    assert!(retried.is_complete(), "{:?}", retried.rejected);
    assert!(destination_of(&receiver, &hash).is_file());
}

#[tokio::test]
async fn a_disk_that_fills_up_mid_transfer_fails_cleanly_and_the_retry_succeeds() {
    let (sender, hash, bytes) = sender_with_big_file(size_mib() * MIB).await;
    let mut receiver = Peer::new("device-b").await;
    let fault = Arc::new(DiskFullAtChunk {
        chunk: 10,
        fired: Mutex::new(false),
    });
    receiver.with_faults(fault.clone());

    let outcome = pull_between(&receiver, &sender).await;

    assert!(*fault.fired.lock().unwrap());
    assert!(matches!(outcome, Err(ProtocolError::DiskFull(_))));
    receiver.restart().await;
    nothing_visible(&receiver, &hash).await;
    assert!(partial_files(&receiver).is_empty());

    receiver.without_faults();
    let retried = pull_between(&receiver, &sender).await.unwrap();
    assert!(retried.is_complete(), "{:?}", retried.rejected);
    assert_eq!(
        std::fs::read(destination_of(&receiver, &hash)).unwrap(),
        bytes
    );
}

#[cfg(unix)]
mod symlinks {
    use std::os::unix::fs::symlink;

    use super::*;

    #[tokio::test]
    async fn a_symlinked_destination_folder_is_refused_and_nothing_lands_outside() {
        let (sender, hash, _) = sender_with_big_file(300_000).await;
        let receiver = Peer::new("device-b").await;
        let outside = tempfile::tempdir().unwrap();
        symlink(outside.path(), receiver.attachments().join(&hash[0..2])).unwrap();

        let report = pull_between(&receiver, &sender).await.unwrap();

        assert!(!report.is_complete());
        assert!(report
            .rejected
            .iter()
            .any(|r| r.reason.contains("symbolic link")));
        assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 0);
        assert_eq!(receiver.count("SELECT COUNT(*) FROM memories").await, 0);
    }

    #[tokio::test]
    async fn a_symlink_planted_as_the_partial_is_never_written_through() {
        let (sender, hash, bytes) = sender_with_big_file(600_000).await;
        let receiver = Peer::new("device-b").await;
        let outside = tempfile::tempdir().unwrap();
        let target = outside.path().join("precious");
        std::fs::write(&target, b"keep me").unwrap();
        std::fs::create_dir_all(partial_dir(&receiver)).unwrap();
        symlink(
            &target,
            partial_dir(&receiver).join(format!("file-{hash}.part")),
        )
        .unwrap();

        let report = pull_between(&receiver, &sender).await.unwrap();

        assert!(report.is_complete(), "{:?}", report.rejected);
        assert_eq!(std::fs::read(&target).unwrap(), b"keep me");
        assert_eq!(
            std::fs::read(destination_of(&receiver, &hash)).unwrap(),
            bytes
        );
    }

    #[tokio::test]
    async fn a_provider_never_serves_a_file_that_is_a_symlink() {
        let (sender, hash, _) = sender_with_big_file(300_000).await;
        let receiver = Peer::new("device-b").await;
        let secret = tempfile::tempdir().unwrap();
        let secret_file = secret.path().join("secret.txt");
        std::fs::write(&secret_file, vec![1u8; 300_000]).unwrap();
        let original = destination_of(&sender, &hash);
        std::fs::remove_file(&original).unwrap();
        symlink(&secret_file, &original).unwrap();

        let report = pull_between(&receiver, &sender).await.unwrap();

        assert!(!report.is_complete());
        assert_eq!(receiver.count("SELECT COUNT(*) FROM attachments").await, 0);
        assert!(!destination_of(&receiver, &hash).exists());
    }
}

fn eager() -> GarbagePolicy {
    GarbagePolicy {
        grace: std::time::Duration::ZERO,
        unlinked_row_grace: std::time::Duration::ZERO,
        ..GarbagePolicy::default()
    }
}

async fn collect(peer: &Peer, policy: &GarbagePolicy) -> GarbageReport {
    collect_garbage(&peer.ctx, policy).await.unwrap()
}

#[tokio::test]
async fn an_unreferenced_attachment_is_collected_only_after_the_grace_period() {
    let (sender, hash, _) = sender_with_big_file(400_000).await;
    sender.add_file("big", b"second file", true).await;
    let receiver = Peer::new("device-b").await;
    pull_between(&receiver, &sender).await.unwrap();
    receiver.exec("DELETE FROM memories WHERE id = 'big'").await;
    assert_eq!(receiver.count("SELECT COUNT(*) FROM attachments").await, 2);

    let early = collect(&receiver, &GarbagePolicy::default()).await;

    assert_eq!(early.attachment_rows_removed, 0);
    assert!(destination_of(&receiver, &hash).is_file());

    let later = collect(&receiver, &eager()).await;

    assert_eq!(later.attachment_rows_removed, 2);
    assert_eq!(receiver.count("SELECT COUNT(*) FROM attachments").await, 0);
    assert_eq!(
        receiver
            .count("SELECT COUNT(*) FROM attachment_thumbs")
            .await,
        0
    );
    assert!(!destination_of(&receiver, &hash).exists());
    let second_hash = hex::encode(Sha256::digest(b"second file"));
    assert!(!receiver
        .attachments()
        .join(thumbnail_relpath(&second_hash))
        .exists());
}

#[tokio::test]
async fn a_referenced_attachment_survives_collection() {
    let (sender, hash, _) = sender_with_big_file(400_000).await;
    let receiver = Peer::new("device-b").await;
    pull_between(&receiver, &sender).await.unwrap();

    let report = collect(&receiver, &eager()).await;

    assert_eq!(report.attachment_rows_removed, 0);
    assert_eq!(report.stray_files_removed, 0);
    assert!(destination_of(&receiver, &hash).is_file());
}

#[tokio::test]
async fn a_file_of_an_unresolved_conflict_branch_is_kept_until_the_conflict_is_resolved() {
    let a = Peer::new("device-a").await;
    let b = Peer::new("device-b").await;
    a.add_note("shared", "Shared", "original").await;
    settle(&a, &b).await;
    let bytes = noise(500_000, 3);
    let hash = a.add_file("shared", &bytes, false).await;
    a.set_body("shared", "edited on a with a picture").await;
    b.set_body("shared", "edited on b").await;

    pull_between(&b, &a).await.unwrap();

    assert_eq!(b.open_conflicts().await, 1);
    assert_eq!(b.count("SELECT COUNT(*) FROM attachments").await, 0);
    assert!(
        destination_of(&b, &hash).is_file(),
        "the branch file arrived"
    );

    let kept = collect(&b, &eager()).await;
    assert_eq!(kept.stray_files_removed, 0);
    assert_eq!(kept.kept_for_open_conflicts, 1);
    assert!(destination_of(&b, &hash).is_file());

    let mut conn = b.pool().acquire().await.unwrap();
    let conflict = open_conflicts(&mut conn).await.unwrap().remove(0);
    let mine = b.aggregate_bytes("shared").await.unwrap();
    record_resolution(
        &mut conn,
        &b.id,
        &conflict.conflict_id,
        &conflict.local_version_id,
        &conflict.remote_version_id,
        Some(&mine),
    )
    .await
    .unwrap();
    prune_payloads(&mut conn).await.unwrap();
    drop(conn);

    let released = collect(&b, &eager()).await;
    assert_eq!(released.stray_files_removed, 1);
    assert!(!destination_of(&b, &hash).exists());
}

#[tokio::test]
async fn a_safety_copy_taken_during_a_conflict_keeps_the_other_side_s_file_through_restore() {
    use crate::sync::snapshots::{before_first_pull, list, prepare_restore, SnapshotPlace};
    let a = Peer::new("device-a").await;
    let b = Peer::new("device-b").await;
    a.add_note("shared", "Shared", "original").await;
    settle(&a, &b).await;
    let hash = a.add_file("shared", &noise(500_000, 4), false).await;
    a.set_body("shared", "edited on a with a picture").await;
    b.set_body("shared", "edited on b").await;
    pull_between(&b, &a).await.unwrap();
    assert_eq!(b.open_conflicts().await, 1);

    crate::testing::record_applied_migrations(b.pool()).await;
    let mut place = SnapshotPlace::beside(&b.attachments());
    place.free_space = |_| Some(u64::MAX);
    before_first_pull(b.pool(), &place, &[9; 32], "Tablet")
        .await
        .unwrap();
    let mut conn = b.pool().acquire().await.unwrap();
    let conflict = open_conflicts(&mut conn).await.unwrap().remove(0);
    let mine = b.aggregate_bytes("shared").await.unwrap();
    record_resolution(
        &mut conn,
        &b.id,
        &conflict.conflict_id,
        &conflict.local_version_id,
        &conflict.remote_version_id,
        Some(&mine),
    )
    .await
    .unwrap();
    prune_payloads(&mut conn).await.unwrap();
    drop(conn);
    let swept = collect(&b, &eager()).await;
    assert_eq!(swept.stray_files_removed, 0);
    assert!(destination_of(&b, &hash).is_file(), "held for the copy");

    let config = tempfile::tempdir().unwrap();
    let id = list(b.pool()).await.unwrap()[0].id.clone();
    let staged = prepare_restore(b.pool(), &place, &id, config.path(), false)
        .await
        .unwrap();
    let local = b.attachments().parent().unwrap().to_path_buf();
    crate::commands::backup::restore::stage_at(config.path(), staged.path()).unwrap();
    crate::commands::backup::restore::apply_at(config.path(), &local).unwrap();
    assert!(
        destination_of(&b, &hash).is_file(),
        "the restored conflict still has its file"
    );
}

#[tokio::test]
async fn collection_sweeps_stale_and_foreign_partials_and_keeps_fresh_ones() {
    let receiver = Peer::new("device-b").await;
    let dir = partial_dir(&receiver);
    std::fs::create_dir_all(&dir).unwrap();
    let fresh = dir.join(format!("file-{}.part", "a".repeat(64)));
    let stale = dir.join(format!("object-{}.part", "b".repeat(32)));
    let foreign = dir.join("notes.txt");
    let folder = dir.join("folder");
    for path in [&fresh, &stale, &foreign] {
        std::fs::write(path, b"partial bytes").unwrap();
    }
    std::fs::create_dir_all(&folder).unwrap();
    let long_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(30 * 86_400);
    std::fs::File::options()
        .write(true)
        .open(&stale)
        .unwrap()
        .set_modified(long_ago)
        .unwrap();

    let report = collect(&receiver, &GarbagePolicy::default()).await;

    assert_eq!(report.partials_removed, 3);
    assert!(fresh.exists());
    assert!(!stale.exists() && !foreign.exists() && !folder.exists());
}

#[tokio::test]
async fn partials_over_the_budget_are_trimmed_oldest_first() {
    let receiver = Peer::new("device-b").await;
    let dir = partial_dir(&receiver);
    std::fs::create_dir_all(&dir).unwrap();
    let older = dir.join(format!("file-{}.part", "a".repeat(64)));
    let newer = dir.join(format!("file-{}.part", "b".repeat(64)));
    std::fs::write(&older, vec![0u8; 1000]).unwrap();
    std::fs::write(&newer, vec![0u8; 1000]).unwrap();
    std::fs::File::options()
        .write(true)
        .open(&older)
        .unwrap()
        .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(600))
        .unwrap();
    let policy = GarbagePolicy {
        partial_max_total_bytes: 1500,
        ..GarbagePolicy::default()
    };

    let report = collect(&receiver, &policy).await;

    assert_eq!(report.partials_removed, 1);
    assert!(!older.exists() && newer.exists());
}

#[tokio::test]
async fn a_sealed_object_file_without_a_manifest_row_is_collected_after_the_grace_period() {
    let receiver = Peer::new("device-b").await;
    let stray = receiver
        .attachments()
        .join(crate::vault_files::object_relpath(&"c".repeat(32)).unwrap());
    std::fs::create_dir_all(stray.parent().unwrap()).unwrap();
    std::fs::write(&stray, b"sealed bytes that no manifest names").unwrap();

    let early = collect(&receiver, &GarbagePolicy::default()).await;
    assert_eq!(early.vault_object_files_removed, 0);
    assert!(stray.exists());

    let later = collect(&receiver, &eager()).await;
    assert_eq!(later.vault_object_files_removed, 1);
    assert!(!stray.exists());
}
