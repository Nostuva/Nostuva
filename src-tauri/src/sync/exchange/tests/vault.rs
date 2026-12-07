use std::path::Path;
use std::sync::{Arc, Mutex};

use sha2::{Digest, Sha256};

use super::fixture::*;
use crate::aggregate::{MemoryAggregateV1, MemoryRecord, Package, SpaceDescriptorV1};
use crate::sync::exchange::{FaultPoint, OpenedBlob, VaultSessions};
use crate::sync::session_vaults::SessionVaults;
use crate::sync::versions::VersionVector;
use crate::vault::{
    put_blob, put_descriptor, put_object_manifest, seal_memory, seal_object_bytes, seal_profile,
    KdfParams, ObjectId, ObjectRole, SealedHeaderV1, SealedMemory, SealedProfile, SpaceId,
    SpaceKeyDescriptor, UnlockedSpace, OBJECT_HEADER_LEN,
};
use crate::vault_files;
use crate::vault_session::{unlock_space, Sessions};

const PASSWORD: &str = "synthetic password for tests only";
const SENTINEL: &str = "SENTINEL-needle-4f2c9a";

struct SealedSpace {
    descriptor: SpaceKeyDescriptor,
    unlocked: UnlockedSpace,
    object_id: ObjectId,
}

fn memory_for(space: &UnlockedSpace, origin: &str, index: usize) -> SealedMemory {
    let id = format!("protected-memory-{index}");
    let aggregate = MemoryAggregateV1 {
        memory: MemoryRecord {
            id: id.clone(),
            kind: "note".to_string(),
            title: Some(format!("{SENTINEL} title {index}")),
            body: Some(format!("{SENTINEL} body {index}")),
            description: None,
            source_url: None,
            source_kind: None,
            payload_json: None,
            is_pinned: false,
            created_at: 1_760_000_000_001,
            updated_at: 1_760_000_000_002,
            deleted_at: None,
            date_at: 1_760_000_000_001,
            date_source: crate::aggregate::DateSource::Saved,
        },
        tags: vec![],
        removed_tags: vec![],
        files: vec![],
        attachments: vec![],
        pdf_annotations: Vec::new(),
        voice: None,
        signals: vec![],
        todo: None,
        task_items: vec![],
        counter: None,
        counter_entries: vec![],
        schedules: vec![],
        reset_events: vec![],
        outgoing_links: vec![],
        space_memberships: vec![],
        space_removals: vec![],
        space_layouts: vec![],
    };
    let _ = space;
    SealedMemory {
        header: SealedHeaderV1 {
            format: 1,
            memory_id: id,
            version_id: format!("{:032x}", 0xabc000 + index),
            origin_device: origin.to_string(),
            parents: vec![],
            vector: VersionVector::from_entries([(origin.to_string(), 1)]).unwrap(),
            version_created_at: 1_760_000_000_003,
            memory_updated_at: 1_760_000_000_002,
            tombstone: false,
            content_hash: Some(hex::encode(Sha256::digest(aggregate.encode().unwrap()))),
            object_refs: vec![],
        },
        aggregate: Some(aggregate),
    }
}

async fn seed_sealed_space(peer: &Peer, memories: usize, object_len: usize) -> SealedSpace {
    let kdf = KdfParams::new(19_456, 1, 4).unwrap();
    let (descriptor, unlocked) = SpaceKeyDescriptor::create(PASSWORD, kdf).unwrap();
    let mut conn = peer.pool().acquire().await.unwrap();
    put_descriptor(&mut conn, &descriptor).await.unwrap();
    for index in 0..memories {
        let blob = seal_memory(&unlocked, &memory_for(&unlocked, peer.id.as_str(), index)).unwrap();
        put_blob(&mut conn, &blob.bytes).await.unwrap();
    }
    let object_id = ObjectId::random();
    let plaintext: Vec<u8> = SENTINEL.bytes().cycle().take(object_len).collect();
    let (sealed, digest) =
        seal_object_bytes(&unlocked, object_id, ObjectRole::Original, &plaintext).unwrap();
    let path = vault_files::object_path(&peer.attachments(), &object_id.to_hex()).unwrap();
    vault_files::write_durably(&path, &sealed).unwrap();
    put_object_manifest(&mut conn, &sealed[..OBJECT_HEADER_LEN], &digest)
        .await
        .unwrap();
    SealedSpace {
        descriptor,
        unlocked,
        object_id,
    }
}

fn files_under(dir: &Path, found: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files_under(&path, found);
        } else {
            found.push(path);
        }
    }
}

fn sentinel_hits(peer: &Peer) -> usize {
    let mut files = Vec::new();
    files_under(&peer.data_dir(), &mut files);
    let hits: Vec<_> = files
        .iter()
        .filter(|path| {
            let bytes = std::fs::read(path).unwrap();
            bytes
                .windows(SENTINEL.len())
                .any(|w| w == SENTINEL.as_bytes())
        })
        .collect();
    assert!(hits.is_empty(), "{hits:?}");
    hits.len()
}

async fn vault_counts(peer: &Peer) -> (i64, i64, i64) {
    (
        peer.count("SELECT COUNT(*) FROM vault_spaces").await,
        peer.count("SELECT COUNT(*) FROM vault_blobs").await,
        peer.count("SELECT COUNT(*) FROM vault_objects").await,
    )
}

struct Recorder {
    held: Arc<UnlockedSpace>,
    opened: Mutex<Vec<String>>,
}

impl Recorder {
    fn unlocking(space: &SealedSpace) -> Arc<Self> {
        Arc::new(Self {
            held: Arc::new(space.descriptor.unlock(PASSWORD).unwrap()),
            opened: Mutex::new(Vec::new()),
        })
    }

    fn with_wrong_key(space: &SealedSpace) -> Arc<Self> {
        let kdf = KdfParams::new(19_456, 1, 4).unwrap();
        let (_, other) =
            SpaceKeyDescriptor::create_for(space.unlocked.space_id(), "another password", kdf)
                .unwrap();
        Arc::new(Self {
            held: Arc::new(other),
            opened: Mutex::new(Vec::new()),
        })
    }

    fn opened_ids(&self) -> Vec<String> {
        let mut ids = self.opened.lock().unwrap().clone();
        ids.sort();
        ids
    }
}

impl VaultSessions for Recorder {
    fn unlocked(&self, space: SpaceId) -> Option<Arc<UnlockedSpace>> {
        (self.held.space_id() == space).then(|| Arc::clone(&self.held))
    }

    fn opened(&self, _space: SpaceId, blob: OpenedBlob) {
        if let OpenedBlob::Memory(memory) = blob {
            self.opened.lock().unwrap().push(memory.header.memory_id);
        }
    }
}

#[tokio::test]
async fn a_locked_receiver_stores_the_sealed_space_without_a_single_sentinel_hit() {
    let sender = Peer::new("device-a").await;
    let receiver = Peer::new("device-b").await;
    let space = seed_sealed_space(&sender, 5, 300_000).await;

    let report = pull_between(&receiver, &sender).await.unwrap();

    assert!(report.is_complete(), "{:?}", report.rejected);
    assert_eq!(report.descriptors_stored, 1);
    assert_eq!(report.blobs_stored, 5);
    assert_eq!(report.objects_stored, 1);
    assert_eq!(vault_counts(&receiver).await, (1, 5, 1));
    let stored =
        vault_files::object_path(&receiver.attachments(), &space.object_id.to_hex()).unwrap();
    assert!(stored.is_file());
    assert_eq!(sentinel_hits(&receiver), 0);
    assert_eq!(receiver.count("SELECT COUNT(*) FROM memories").await, 0);
    assert_eq!(
        receiver
            .count("SELECT COUNT(*) FROM sync_versions WHERE resource_kind = 'memory'")
            .await,
        0
    );
    assert_eq!(sentinel_hits(&sender), 0);
}

#[tokio::test]
async fn protected_sets_reconcile_both_ways_and_a_second_run_moves_nothing() {
    let a = Peer::new("device-a").await;
    let b = Peer::new("device-b").await;
    seed_sealed_space(&a, 3, 5_000).await;
    seed_sealed_space(&b, 2, 5_000).await;

    settle(&a, &b).await;

    assert_eq!(vault_counts(&a).await, (2, 5, 2));
    assert_eq!(vault_counts(&b).await, (2, 5, 2));
    let (into_a, into_b) = sync_both(&a, &b).await;
    for report in [into_a, into_b] {
        assert_eq!(report.requested_blobs + report.requested_objects, 0);
    }
    assert_eq!(sentinel_hits(&a), 0);
    assert_eq!(sentinel_hits(&b), 0);
}

#[tokio::test]
async fn an_unlocked_receiver_also_opens_each_blob_it_stores() {
    let sender = Peer::new("device-a").await;
    let mut receiver = Peer::new("device-b").await;
    let space = seed_sealed_space(&sender, 3, 1_000).await;
    let sessions = Recorder::unlocking(&space);
    receiver.ctx = receiver.ctx.clone().with_vault(sessions.clone());

    let report = pull_between(&receiver, &sender).await.unwrap();

    assert!(report.is_complete(), "{:?}", report.rejected);
    assert_eq!(
        sessions.opened_ids(),
        vec![
            "protected-memory-0",
            "protected-memory-1",
            "protected-memory-2"
        ]
    );
    assert_eq!(vault_counts(&receiver).await.1, 3);
    assert_eq!(sentinel_hits(&receiver), 0);
}

#[tokio::test]
async fn an_unlocked_receiver_refuses_a_blob_that_does_not_open_with_its_key() {
    let sender = Peer::new("device-a").await;
    let mut receiver = Peer::new("device-b").await;
    let space = seed_sealed_space(&sender, 2, 1_000).await;
    receiver.ctx = receiver
        .ctx
        .clone()
        .with_vault(Recorder::with_wrong_key(&space));

    let report = pull_between(&receiver, &sender).await.unwrap();

    assert!(!report.is_complete());
    assert_eq!(report.rejected.len(), 2);
    assert_eq!(vault_counts(&receiver).await.1, 0);
}

async fn receiver_with_open_session(receiver: &mut Peer, space: &SealedSpace) -> &'static Sessions {
    let sessions: &'static Sessions = Box::leak(Box::new(Sessions::default()));
    let mut conn = receiver.pool().acquire().await.unwrap();
    put_descriptor(&mut conn, &space.descriptor).await.unwrap();
    let profile = SealedProfile::new(
        SpaceDescriptorV1 {
            id: space.descriptor.space_id().to_hex(),
            name: Some("Receiver view".to_string()),
            slug: "receiver-view".to_string(),
            query_string: String::new(),
            hide_from_dashboard: false,
            backdrop: None,
            icon: None,
            image: None,
            created_at: 1,
            updated_at: 1,
            locked_tags: Vec::new(),
        },
        Vec::new(),
        Vec::new(),
    );
    let blob = seal_profile(&space.unlocked, &profile).unwrap();
    put_blob(&mut conn, &blob.bytes).await.unwrap();
    drop(conn);
    unlock_space(
        sessions,
        receiver.pool(),
        &space.descriptor.space_id().to_hex(),
        PASSWORD,
    )
    .await
    .unwrap();
    receiver.ctx = receiver
        .ctx
        .clone()
        .with_vault(Arc::new(SessionVaults::new(sessions)));
    sessions
}

#[tokio::test]
async fn offline_name_scene_and_cover_edits_converge_after_vault_sync() {
    use crate::commands::spaces::protect::Dirs;
    use crate::vault_session::MediaContext;
    use crate::vault_stream::UploadRequest;
    use crate::vault_write::{
        collect_garbage, patch_space_profile, SpaceProfilePatch, WriteContext,
    };

    let a = Peer::new("device-a").await;
    let mut b = Peer::new("device-b").await;
    let sealed = seed_sealed_space(&a, 0, 32).await;
    let vault_id = sealed.descriptor.space_id().to_hex();
    let b_sessions = receiver_with_open_session(&mut b, &sealed).await;
    assert!(pull_between(&a, &b).await.unwrap().is_complete());
    let a_sessions = Sessions::default();
    let a_open = unlock_space(&a_sessions, a.pool(), &vault_id, PASSWORD)
        .await
        .unwrap();
    let b_open = b_sessions.get(&vault_id, None).unwrap();
    let private_name = format!("{SENTINEL} renamed");
    let cover = crate::testing::png_of(20, 16);
    let upload_id = b_open
        .uploads
        .begin(
            b_open.key(),
            &b.attachments(),
            UploadRequest {
                name: Some(format!("{SENTINEL} cover.png")),
                mime_type: "image/png".into(),
                declared_len: cover.len() as u64,
            },
        )
        .unwrap();
    b_open
        .uploads
        .push(&upload_id, zeroize::Zeroizing::new(cover.clone()))
        .unwrap();
    b_open.uploads.finish(&upload_id).unwrap();
    for (peer, sessions, epoch, patch) in [
        (
            &a,
            &a_sessions,
            a_open.epoch,
            SpaceProfilePatch {
                name: Some(private_name.clone()),
                ..Default::default()
            },
        ),
        (
            &b,
            b_sessions,
            b_open.epoch,
            serde_json::from_value(serde_json::json!({
                "backdrop": "station", "icon": "🚉", "cover": { "kind": "upload", "uploadId": upload_id }
            })).unwrap(),
        ),
    ] {
        let dirs = Dirs {
            attachments: peer.attachments(),
            opened_copies: None,
        };
        let ctx = WriteContext {
            pool: peer.pool(),
            dirs: &dirs,
            device: &peer.id,
        };
        patch_space_profile(&ctx, sessions, &vault_id, epoch, patch)
            .await
            .unwrap();
        sessions.release_all();
    }
    assert!(pull_between(&a, &b).await.unwrap().is_complete());
    assert!(pull_between(&b, &a).await.unwrap().is_complete());
    for (peer, sessions) in [(&a, &a_sessions), (&b, b_sessions)] {
        assert!(sessions.get(&vault_id, None).is_err());
        assert_eq!(sentinel_hits(peer), 0);
        let opened = unlock_space(sessions, peer.pool(), &vault_id, PASSWORD)
            .await
            .unwrap();
        let dirs = Dirs {
            attachments: peer.attachments(),
            opened_copies: None,
        };
        let ctx = WriteContext {
            pool: peer.pool(),
            dirs: &dirs,
            device: &peer.id,
        };
        collect_garbage(&ctx, sessions, &vault_id, Some(opened.epoch))
            .await
            .unwrap();
        sessions.release_all();
        let opened = unlock_space(sessions, peer.pool(), &vault_id, PASSWORD)
            .await
            .unwrap();
        assert_eq!(
            opened.projection.space.name.as_deref(),
            Some(private_name.as_str())
        );
        assert_eq!(opened.projection.space.backdrop.as_deref(), Some("station"));
        assert_eq!(opened.projection.space.icon.as_deref(), Some("🚉"));
        let cover_id = opened.projection.space.image_media_id.as_ref().unwrap();
        let media = opened
            .read_media(
                &MediaContext {
                    attachments_dir: &dirs.attachments,
                },
                cover_id,
                None,
            )
            .await
            .unwrap();
        assert_eq!(*media.bytes, cover);
    }
}

async fn flip_a_byte_of_a_sealed_blob(peer: &Peer) {
    let (blob_id, mut bytes): (String, Vec<u8>) =
        sqlx::query_as("SELECT blob_id, bytes FROM vault_blobs ORDER BY blob_id LIMIT 1")
            .fetch_one(peer.pool())
            .await
            .unwrap();
    let middle = bytes.len() / 2;
    bytes[middle] ^= 0xff;
    sqlx::query("UPDATE vault_blobs SET bytes = $2 WHERE blob_id = $1")
        .bind(blob_id)
        .bind(bytes)
        .execute(peer.pool())
        .await
        .unwrap();
}

#[tokio::test]
async fn a_receiver_whose_session_is_open_stores_the_blobs_without_writing_plaintext() {
    let sender = Peer::new("device-a").await;
    let mut receiver = Peer::new("device-b").await;
    let space = seed_sealed_space(&sender, 3, 1_000).await;
    receiver_with_open_session(&mut receiver, &space).await;

    let report = pull_between(&receiver, &sender).await.unwrap();

    assert!(report.is_complete(), "{:?}", report.rejected);
    assert_eq!(report.blobs_stored, 3);
    assert_eq!(receiver.count("SELECT COUNT(*) FROM memories").await, 0);
    assert_eq!(sentinel_hits(&receiver), 0);
}

#[tokio::test]
async fn a_receiver_whose_session_is_open_refuses_a_damaged_sealed_blob() {
    let sender = Peer::new("device-a").await;
    let mut receiver = Peer::new("device-b").await;
    let space = seed_sealed_space(&sender, 3, 1_000).await;
    flip_a_byte_of_a_sealed_blob(&sender).await;
    receiver_with_open_session(&mut receiver, &space).await;

    let report = pull_between(&receiver, &sender).await.unwrap();

    assert!(!report.is_complete());
    assert_eq!(report.rejected.len(), 1);
    assert_eq!(report.blobs_stored, 2);
}

#[tokio::test]
async fn a_relocked_receiver_stores_a_damaged_sealed_blob_it_cannot_judge() {
    let sender = Peer::new("device-a").await;
    let mut receiver = Peer::new("device-b").await;
    let space = seed_sealed_space(&sender, 3, 1_000).await;
    flip_a_byte_of_a_sealed_blob(&sender).await;
    let sessions = receiver_with_open_session(&mut receiver, &space).await;
    sessions.release(&space.descriptor.space_id().to_hex());

    let report = pull_between(&receiver, &sender).await.unwrap();

    assert!(report.is_complete(), "{:?}", report.rejected);
    assert_eq!(report.blobs_stored, 3);
}

#[tokio::test]
async fn a_conflicting_descriptor_blocks_that_space_and_is_reported() {
    let a = Peer::new("device-a").await;
    let b = Peer::new("device-b").await;
    let space = seed_sealed_space(&a, 2, 1_000).await;
    let other_kdf = KdfParams::new(19_456, 2, 4).unwrap();
    let (rival, _) =
        SpaceKeyDescriptor::create_for(space.unlocked.space_id(), PASSWORD, other_kdf).unwrap();
    let mut conn = b.pool().acquire().await.unwrap();
    put_descriptor(&mut conn, &rival).await.unwrap();
    drop(conn);

    let report = pull_between(&b, &a).await.unwrap();

    assert_eq!(
        report.descriptor_mismatches,
        vec![space.unlocked.space_id().to_hex()]
    );
    assert_eq!(vault_counts(&b).await, (1, 0, 0));
}

#[tokio::test]
async fn a_sealed_object_killed_mid_transfer_is_not_published_and_resumes() {
    let sender = Peer::new("device-a").await;
    let mut receiver = Peer::new("device-b").await;
    let space = seed_sealed_space(&sender, 2, 1_500_000).await;
    let kill = FailAt::arm(FaultPoint::ChunkReceived { total: 5 });
    receiver.with_faults(kill.clone());

    assert!(pull_between(&receiver, &sender).await.is_err());
    receiver.restart().await;
    let published =
        vault_files::object_path(&receiver.attachments(), &space.object_id.to_hex()).unwrap();
    assert!(!published.exists());
    assert_eq!(
        receiver.count("SELECT COUNT(*) FROM vault_objects").await,
        0
    );

    receiver.without_faults();
    let resumed = pull_between(&receiver, &sender).await.unwrap();
    assert!(resumed.is_complete(), "{:?}", resumed.rejected);
    assert_eq!(vault_counts(&receiver).await, (1, 2, 1));
    assert_eq!(
        std::fs::read(&published).unwrap().len() as i64,
        receiver
            .count("SELECT ciphertext_len FROM vault_objects")
            .await
    );
    assert_eq!(sentinel_hits(&receiver), 0);
}

#[tokio::test]
async fn a_killed_blob_receiver_stores_each_blob_whole_or_not_at_all() {
    let sender = Peer::new("device-a").await;
    let mut receiver = Peer::new("device-b").await;
    seed_sealed_space(&sender, 6, 1_000).await;
    receiver.with_faults(FailAt::arm(FaultPoint::BeforeCommit));

    assert!(pull_between(&receiver, &sender).await.is_err());
    receiver.restart().await;
    assert_eq!(receiver.count("SELECT COUNT(*) FROM vault_blobs").await, 0);

    receiver.without_faults();
    pull_between(&receiver, &sender).await.unwrap();
    assert_eq!(receiver.count("SELECT COUNT(*) FROM vault_blobs").await, 6);
}

#[tokio::test]
async fn an_interrupted_sealed_object_resumes_and_every_file_on_the_receiver_stays_ciphertext() {
    let sender = Peer::new("device-a").await;
    let mut receiver = Peer::new("device-b").await;
    let space = seed_sealed_space(&sender, 2, 6 * 1024 * 1024 + 321).await;
    let object_hex = space.object_id.to_hex();
    let published = vault_files::object_path(&receiver.attachments(), &object_hex).unwrap();
    let partial = receiver
        .attachments()
        .join("sync")
        .join("partial")
        .join(format!("object-{object_hex}.part"));
    let mut held = 0u64;

    for round in 1..=2 {
        receiver.with_faults(FailAt::arm(FaultPoint::ChunkReceived { total: 8 }));
        assert!(pull_between(&receiver, &sender).await.is_err());
        receiver.restart().await;
        let now = std::fs::metadata(&partial).unwrap().len();
        assert!(now > held, "round {round}");
        held = now;
        assert!(!published.exists());
        assert_eq!(
            receiver.count("SELECT COUNT(*) FROM vault_objects").await,
            0
        );
        let partial_bytes = std::fs::read(&partial).unwrap();
        assert!(!partial_bytes
            .windows(SENTINEL.len())
            .any(|window| window == SENTINEL.as_bytes()));
        assert_eq!(sentinel_hits(&receiver), 0);
    }

    receiver.without_faults();
    let report = pull_between(&receiver, &sender).await.unwrap();

    assert!(report.is_complete(), "{:?}", report.rejected);
    assert_eq!(report.resumed_bytes, held);
    assert!(!partial.exists());
    assert_eq!(
        std::fs::read(&published).unwrap(),
        std::fs::read(vault_files::object_path(&sender.attachments(), &object_hex).unwrap())
            .unwrap()
    );
    assert_eq!(vault_counts(&receiver).await, vault_counts(&sender).await);
    assert_eq!(sentinel_hits(&receiver), 0);
    let _ = (&space.descriptor, &space.unlocked);
}

#[tokio::test]
async fn a_rejected_blob_of_a_held_vault_holds_plain_data_back_until_the_vault_syncs() {
    let sender = Peer::new("device-a").await;
    let mut receiver = Peer::new("device-b").await;
    let space = seed_sealed_space(&sender, 3, 1_000).await;
    sender
        .add_note("plain-note", "plain title", "plain body")
        .await;
    let (blob_id, intact): (String, Vec<u8>) =
        sqlx::query_as("SELECT blob_id, bytes FROM vault_blobs ORDER BY blob_id LIMIT 1")
            .fetch_one(sender.pool())
            .await
            .unwrap();
    flip_a_byte_of_a_sealed_blob(&sender).await;
    receiver_with_open_session(&mut receiver, &space).await;

    let report = pull_between(&receiver, &sender).await.unwrap();

    assert!(report.plain_held_back);
    assert_eq!(
        receiver
            .count("SELECT COUNT(*) FROM memories WHERE id = 'plain-note'")
            .await,
        0
    );
    sqlx::query("UPDATE vault_blobs SET bytes = $2 WHERE blob_id = $1")
        .bind(&blob_id)
        .bind(&intact)
        .execute(sender.pool())
        .await
        .unwrap();
    let report = pull_between(&receiver, &sender).await.unwrap();
    assert!(!report.plain_held_back);
    assert_eq!(
        receiver
            .count("SELECT COUNT(*) FROM memories WHERE id = 'plain-note'")
            .await,
        1
    );
}
