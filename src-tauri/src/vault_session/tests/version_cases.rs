use sha2::{Digest, Sha256};

use crate::aggregate::{MemoryAggregateV1, MemoryRecord, Package, SpaceDescriptorV1};
use crate::commands::spaces::protect::tests::fixture::{cheap_kdf, World, VAULT_PASSWORD};
use crate::sync::versions::{DeviceId, VersionVector};
use crate::vault::{
    put_blob, put_descriptor, seal_memory, seal_profile, SealedHeaderV1, SealedMemory,
    SealedProfile, SpaceId, SpaceKeyDescriptor, UnlockedSpace, HEADER_FORMAT,
};
use crate::vault_session::{unlock_space, SessionError, Sessions};

const DEVICE: &str = "test-device-a";

struct ManualVault {
    _dir: tempfile::TempDir,
    world: World,
    unlocked: UnlockedSpace,
    space_id: SpaceId,
    sessions: Sessions,
}

fn aggregate(memory_id: &str, title: &str, updated_at: i64) -> MemoryAggregateV1 {
    MemoryAggregateV1 {
        memory: MemoryRecord {
            id: memory_id.to_string(),
            kind: "note".to_string(),
            title: Some(title.to_string()),
            body: None,
            description: None,
            source_url: None,
            source_kind: None,
            payload_json: None,
            is_pinned: false,
            created_at: 1_000,
            updated_at,
            deleted_at: None,
            date_at: 1_000,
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
    }
}

fn header(
    memory_id: &str,
    version_id: &str,
    parents: &[&str],
    counter: i64,
    content: Option<&MemoryAggregateV1>,
) -> SealedHeaderV1 {
    SealedHeaderV1 {
        format: HEADER_FORMAT,
        memory_id: memory_id.to_string(),
        version_id: version_id.to_string(),
        origin_device: DEVICE.to_string(),
        parents: parents.iter().map(|p| p.to_string()).collect(),
        vector: VersionVector::from_entries([(DEVICE.to_string(), counter)]).unwrap(),
        version_created_at: 2_000 + counter,
        memory_updated_at: content.map_or(2_000 + counter, |c| c.memory.updated_at),
        tombstone: content.is_none(),
        content_hash: content.map(|c| hex::encode(Sha256::digest(c.encode().unwrap()))),
        object_refs: vec![],
    }
}

fn version_id(n: u8) -> String {
    format!("{n:032x}")
}

impl ManualVault {
    async fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let world = World::open(dir.path()).await;
        let space_id = SpaceId::random();
        let (descriptor, unlocked) =
            SpaceKeyDescriptor::create_for(space_id, VAULT_PASSWORD, cheap_kdf()).unwrap();
        let mut conn = world.pool.acquire().await.unwrap();
        put_descriptor(&mut conn, &descriptor).await.unwrap();
        drop(conn);
        let vault = Self {
            _dir: dir,
            world,
            unlocked,
            space_id,
            sessions: Sessions::default(),
        };
        vault.store_profile("manual space", 10).await;
        vault
    }

    async fn store_bytes(&self, bytes: &[u8]) {
        let mut conn = self.world.pool.acquire().await.unwrap();
        put_blob(&mut conn, bytes).await.unwrap();
    }

    async fn store_profile(&self, name: &str, updated_at: i64) {
        let mut conn = self.world.pool.acquire().await.unwrap();
        let previous = crate::vault_session::latest_profile(&mut conn, &self.unlocked)
            .await
            .ok();
        drop(conn);
        let space = SpaceDescriptorV1 {
            id: self.space_id.to_hex(),
            name: Some(name.to_string()),
            slug: format!("slug-{updated_at}"),
            query_string: String::new(),
            hide_from_dashboard: false,
            backdrop: None,
            icon: None,
            image: None,
            created_at: 1,
            updated_at,
            locked_tags: vec![],
        };
        let mut profile = SealedProfile::new(space, vec![], vec![]);
        profile
            .record_revision(&DeviceId::parse(DEVICE).unwrap(), previous.as_ref())
            .unwrap();
        let blob = seal_profile(&self.unlocked, &profile).unwrap();
        self.store_bytes(&blob.bytes).await;
    }

    async fn store_version(&self, header: SealedHeaderV1, aggregate: Option<MemoryAggregateV1>) {
        let blob = seal_memory(&self.unlocked, &SealedMemory { header, aggregate }).unwrap();
        self.store_bytes(&blob.bytes).await;
    }

    async fn open(&self) -> std::sync::Arc<crate::vault_session::Session> {
        unlock_space(
            &self.sessions,
            &self.world.pool,
            &self.space_id.to_hex(),
            VAULT_PASSWORD,
        )
        .await
        .unwrap()
    }
}

#[tokio::test]
async fn the_descendant_version_replaces_its_parent() {
    let vault = ManualVault::new().await;
    let first = aggregate("m", "first title", 100);
    let second = aggregate("m", "second title", 200);
    vault
        .store_version(
            header("m", &version_id(1), &[], 1, Some(&first)),
            Some(first),
        )
        .await;
    vault
        .store_version(
            header("m", &version_id(2), &[&version_id(1)], 2, Some(&second)),
            Some(second),
        )
        .await;

    let session = vault.open().await;

    assert_eq!(session.projection.len(), 1);
    let memory = session.projection.get("m").unwrap();
    assert_eq!(
        memory.aggregate.memory.title.as_deref(),
        Some("second title")
    );
    assert!(!memory.conflicted);
}

#[tokio::test]
async fn concurrent_heads_show_the_newest_and_flag_the_conflict() {
    let vault = ManualVault::new().await;
    let base = aggregate("m", "base", 100);
    let mine = aggregate("m", "mine", 300);
    let theirs = aggregate("m", "theirs", 200);
    vault
        .store_version(header("m", &version_id(1), &[], 1, Some(&base)), Some(base))
        .await;
    vault
        .store_version(
            header("m", &version_id(2), &[&version_id(1)], 2, Some(&mine)),
            Some(mine),
        )
        .await;
    let mut from_other_device = header("m", &version_id(3), &[&version_id(1)], 3, Some(&theirs));
    from_other_device.origin_device = "other-device".to_string();
    from_other_device.vector =
        VersionVector::from_entries([(DEVICE.to_string(), 1), ("other-device".to_string(), 1)])
            .unwrap();
    vault.store_version(from_other_device, Some(theirs)).await;

    let session = vault.open().await;

    let memory = session.projection.get("m").unwrap();
    assert_eq!(memory.aggregate.memory.title.as_deref(), Some("mine"));
    assert!(memory.conflicted);
    assert!(crate::vault_session::card_view(memory).has_conflict);
}

#[tokio::test]
async fn a_tombstone_head_hides_the_memory() {
    let vault = ManualVault::new().await;
    let alive = aggregate("m", "alive", 100);
    let other = aggregate("other", "stays", 100);
    vault
        .store_version(
            header("m", &version_id(1), &[], 1, Some(&alive)),
            Some(alive),
        )
        .await;
    vault
        .store_version(
            header("m", &version_id(2), &[&version_id(1)], 2, None),
            None,
        )
        .await;
    vault
        .store_version(
            header("other", &version_id(3), &[], 3, Some(&other)),
            Some(other),
        )
        .await;

    let session = vault.open().await;

    assert!(session.projection.get("m").is_none());
    assert!(session.projection.get("other").is_some());
    assert!(session.projection.search("alive").is_empty());
}

#[tokio::test]
async fn corrupt_blobs_are_skipped_and_the_causal_profile_successor_wins() {
    let vault = ManualVault::new().await;
    let good = aggregate("m", "good", 100);
    vault
        .store_version(header("m", &version_id(1), &[], 1, Some(&good)), Some(good))
        .await;
    vault.store_profile("renamed space", 5).await;
    let mut corrupt = seal_memory(
        &vault.unlocked,
        &SealedMemory {
            header: header("x", &version_id(9), &[], 9, Some(&aggregate("x", "x", 1))),
            aggregate: Some(aggregate("x", "x", 1)),
        },
    )
    .unwrap()
    .bytes;
    let last = corrupt.len() - 1;
    corrupt[last] ^= 1;
    vault.store_bytes(&corrupt).await;

    let session = vault.open().await;

    assert_eq!(session.projection.unreadable_blobs, 1);
    assert_eq!(session.projection.len(), 1);
    assert_eq!(
        session.projection.space.name.as_deref(),
        Some("renamed space")
    );
}

#[tokio::test]
async fn a_vault_without_a_profile_refuses_to_open() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::open(dir.path()).await;
    let space_id = SpaceId::random();
    let (descriptor, _) =
        SpaceKeyDescriptor::create_for(space_id, VAULT_PASSWORD, cheap_kdf()).unwrap();
    let mut conn = world.pool.acquire().await.unwrap();
    put_descriptor(&mut conn, &descriptor).await.unwrap();
    drop(conn);

    let result = unlock_space(
        &Sessions::default(),
        &world.pool,
        &space_id.to_hex(),
        VAULT_PASSWORD,
    )
    .await;

    assert!(matches!(result, Err(SessionError::NotFound(_))));
}
