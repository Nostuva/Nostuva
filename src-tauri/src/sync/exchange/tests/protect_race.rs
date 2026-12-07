use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use sqlx::SqlitePool;

use super::fixture::*;
use crate::commands::spaces::protect::tests::fixture::{cheap_kdf, VAULT_PASSWORD};
use crate::commands::spaces::protect::{protect_space, Dirs, ProtectRequest};
use crate::sync::exchange::{FaultPoint, Faults};
use crate::sync::protocol::ProtocolError;

const SPACE: &str = "pv-space";
const MEMORIES: usize = 6;
const FILE_BYTES: &[u8] = b"protect-race plaintext bytes that must never come back ";

async fn library_with_files() -> Peer {
    let peer = Peer::new("device-a").await;
    peer.seed_library("pv", MEMORIES).await;
    peer.add_file("pv-m0", &FILE_BYTES.repeat(100), true).await;
    peer.add_file("pv-m1", &FILE_BYTES.repeat(200), false).await;
    peer
}

fn dirs_of(peer: &Peer) -> Dirs {
    Dirs {
        attachments: peer.attachments(),
        opened_copies: None,
    }
}

async fn protect(pool: &SqlitePool, dirs: &Dirs) {
    protect_space(
        pool,
        dirs,
        ProtectRequest {
            space_id: SPACE.to_string(),
            password: VAULT_PASSWORD.to_string(),
            device: device("device-a"),
            kdf: cheap_kdf(),
        },
    )
    .await
    .unwrap();
}

fn plaintext_on_disk(peer: &Peer) -> usize {
    fn walk(dir: &std::path::Path, found: &mut usize) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, found);
            } else if std::fs::read(&path)
                .map(|bytes| bytes.windows(20).any(|w| w == &FILE_BYTES[..20]))
                .unwrap_or(false)
            {
                *found += 1;
            }
        }
    }
    let mut found = 0;
    walk(&peer.attachments(), &mut found);
    found
}

async fn assert_nothing_came_back(a: &Peer) {
    assert_eq!(
        a.count("SELECT COUNT(*) FROM memories WHERE id LIKE 'pv-%'")
            .await,
        0
    );
    assert_eq!(
        a.count("SELECT COUNT(*) FROM spaces WHERE id = 'pv-space'")
            .await,
        0
    );
    assert_eq!(
        a.count("SELECT COUNT(*) FROM tag_meta WHERE tag_key = 'pv-tag'")
            .await,
        0
    );
    assert_eq!(a.count("SELECT COUNT(*) FROM attachments").await, 0);
    assert_eq!(plaintext_on_disk(a), 0);
}

#[tokio::test]
async fn a_peer_that_pulled_the_plain_space_before_it_was_protected_cannot_push_it_back() {
    let a = library_with_files().await;
    let b = Peer::new("device-b").await;
    pull_between(&b, &a).await.unwrap();
    assert_eq!(b.memory_ids().await.len(), MEMORIES);

    protect(a.pool(), &dirs_of(&a)).await;
    let back = pull_between(&a, &b).await.unwrap();

    assert!(back.is_complete(), "{:?}", back.rejected);
    assert!(back.kept_sealed > 0);
    assert_eq!(back.requested_files, 0);
    assert_nothing_came_back(&a).await;
    let again = pull_between(&a, &b).await.unwrap();
    assert_eq!(again.requested_files, 0);
    assert_nothing_came_back(&a).await;
}

#[tokio::test]
async fn a_peer_that_never_saw_the_space_has_nothing_to_push_back() {
    let a = library_with_files().await;
    let b = Peer::new("device-b").await;

    protect(a.pool(), &dirs_of(&a)).await;
    pull_between(&b, &a).await.unwrap();
    let back = pull_between(&a, &b).await.unwrap();

    assert!(back.is_complete());
    assert_eq!(back.kept_sealed, 0);
    assert_nothing_came_back(&a).await;
    assert_eq!(b.count("SELECT COUNT(*) FROM vault_spaces").await, 1);
}

struct ProtectAt {
    point: FaultPoint,
    pool: SqlitePool,
    dirs: Dirs,
    fired: AtomicBool,
}

impl Faults for ProtectAt {
    fn reached(&self, point: FaultPoint) -> Result<(), ProtocolError> {
        if point == self.point && !self.fired.swap(true, Ordering::SeqCst) {
            tokio::task::block_in_place(|| {
                tokio::runtime::Handle::current().block_on(protect(&self.pool, &self.dirs))
            });
        }
        Ok(())
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn protecting_between_fetching_the_files_and_applying_them_keeps_the_plaintext_out() {
    let mut a = library_with_files().await;
    let b = Peer::new("device-b").await;
    pull_between(&b, &a).await.unwrap();
    b.add_file("pv-m2", &FILE_BYTES.repeat(300), true).await;
    b.set_body("pv-m2", "edited on b while a is pulling").await;
    a.with_faults(Arc::new(ProtectAt {
        point: FaultPoint::FilesPublished,
        pool: a.pool().clone(),
        dirs: dirs_of(&a),
        fired: AtomicBool::new(false),
    }));

    let report = pull_between(&a, &b).await.unwrap();

    assert!(report.is_complete(), "{:?}", report.rejected);
    assert!(report.requested_files > 0, "the edit brought a file along");
    assert!(report.kept_sealed > 0);
    assert_nothing_came_back(&a).await;
    a.without_faults();
    let after = pull_between(&a, &b).await.unwrap();
    assert!(after.is_complete());
    assert_nothing_came_back(&a).await;
}
