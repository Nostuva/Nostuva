use super::{engine, query::SpaceQuery};
use crate::aggregate::*;
use crate::commands::spaces::automatic::{hand_edit, save, HandEdit};
use crate::commands::spaces::protect::{
    protect_space,
    tests::fixture::{World, HEX_SPACE_ID, VAULT_PASSWORD},
};
use crate::search::blocks::Block;
use crate::sync::versions::DeviceId;
use crate::vault_session::{unlock_space, Session, Sessions};
use std::sync::Arc;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(dead_code)]
struct PreAutomaticMemoryAggregateV1 {
    pub memory: MemoryRecord,
    pub tags: Vec<TagRecord>,
    pub removed_tags: Vec<RemovedTagRecord>,
    pub files: Vec<FileRecord>,
    pub attachments: Vec<AttachmentRecord>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pdf_annotations: Vec<PdfAnnotationRecord>,
    pub voice: Option<VoiceRecord>,
    pub signals: Vec<SignalRecord>,
    pub todo: Option<TodoRecord>,
    pub task_items: Vec<TaskItemRecord>,
    pub counter: Option<CounterRecord>,
    pub counter_entries: Vec<CounterEntryRecord>,
    pub schedules: Vec<ScheduleRecord>,
    pub reset_events: Vec<ResetEventRecord>,
    pub outgoing_links: Vec<LinkRecord>,
    pub space_memberships: Vec<SpaceMembershipRecord>,
    pub space_layouts: Vec<SpaceLayoutRecord>,
}

struct ProtectedRemovedMatch {
    _root: tempfile::TempDir,
    world: World,
    automatic_id: String,
    sessions: Sessions,
    session: Arc<Session>,
    vault_id: String,
}

async fn protected_removed_match() -> ProtectedRemovedMatch {
    let root = tempfile::tempdir().unwrap();
    let world = World::open(root.path()).await;
    crate::testing::insert_memory(&world.pool, "removed", Some("coast"), None).await;
    sqlx::query("INSERT INTO spaces(id, slug) VALUES (?, 'manual')")
        .bind(HEX_SPACE_ID)
        .execute(&world.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO space_memories(space_id, memory_id) VALUES (?, 'removed')")
        .bind(HEX_SPACE_ID)
        .execute(&world.pool)
        .await
        .unwrap();
    let (automatic_id, _) = save(
        &world.pool,
        Some("Coast".into()),
        SpaceQuery {
            blocks: vec![Block::word("coast")],
            ..Default::default()
        },
    )
    .await
    .unwrap();
    engine::recompute_space(&world.pool, &automatic_id, None)
        .await
        .unwrap();
    hand_edit(
        &world.pool,
        &automatic_id,
        &["removed".into()],
        HandEdit::Remove,
    )
    .await
    .unwrap();
    assert!(engine::members(&world.pool, &automatic_id)
        .await
        .unwrap()
        .is_empty());
    let report = protect_space(
        &world.pool,
        &world.dirs,
        world.protect_request(HEX_SPACE_ID),
    )
    .await
    .unwrap();
    let vault_id = report.vault_space_id;
    let sessions = Sessions::default();
    let session = unlock_space(&sessions, &world.pool, &vault_id, VAULT_PASSWORD)
        .await
        .unwrap();
    ProtectedRemovedMatch {
        _root: root,
        world,
        automatic_id,
        sessions,
        session,
        vault_id,
    }
}

#[tokio::test]
async fn ordinary_protection_and_move_in_omit_removals_from_the_pre_automatic_sealed_format() {
    let fixture = protected_removed_match().await;
    let projected = fixture.session.projection.get("removed").unwrap();
    assert!(projected.aggregate.space_removals.is_empty());
    let encoded: serde_json::Value =
        serde_json::from_slice(&projected.aggregate.encode().unwrap()).unwrap();
    let decoded: PreAutomaticMemoryAggregateV1 =
        serde_json::from_value(encoded["body"].clone()).unwrap();
    assert_eq!(decoded.memory.title.as_deref(), Some("coast"));
    let mut with_new_field = encoded["body"].clone();
    with_new_field["space_removals"] = serde_json::json!([]);
    assert!(serde_json::from_value::<PreAutomaticMemoryAggregateV1>(with_new_field).is_err());
    crate::testing::insert_memory(&fixture.world.pool, "moved-in", Some("coast"), None).await;
    hand_edit(
        &fixture.world.pool,
        &fixture.automatic_id,
        &["moved-in".into()],
        HandEdit::Remove,
    )
    .await
    .unwrap();
    let device = DeviceId::parse("test-device-a").unwrap();
    let ctx = crate::vault_write::WriteContext {
        pool: &fixture.world.pool,
        dirs: &fixture.world.dirs,
        device: &device,
    };
    crate::vault_write::move_in_with_session(
        &ctx,
        &fixture.sessions,
        &fixture.vault_id,
        None,
        &["moved-in".into()],
    )
    .await
    .unwrap();
    fixture.sessions.release_all();
    let reopened = unlock_space(
        &fixture.sessions,
        &fixture.world.pool,
        &fixture.vault_id,
        VAULT_PASSWORD,
    )
    .await
    .unwrap();
    let encoded: serde_json::Value = serde_json::from_slice(
        &reopened
            .projection
            .get("moved-in")
            .unwrap()
            .aggregate
            .encode()
            .unwrap(),
    )
    .unwrap();
    let decoded: PreAutomaticMemoryAggregateV1 =
        serde_json::from_value(encoded["body"].clone()).unwrap();
    assert_eq!(decoded.memory.title.as_deref(), Some("coast"));
}

#[tokio::test]
async fn a_copy_moved_out_of_manual_protection_retains_its_automatic_space_removal() {
    let fixture = protected_removed_match().await;
    let device = DeviceId::parse("test-device-a").unwrap();
    let ctx = crate::vault_write::WriteContext {
        pool: &fixture.world.pool,
        dirs: &fixture.world.dirs,
        device: &device,
    };
    let outcome = crate::vault_write::move_out_to_library(
        &ctx,
        &fixture.sessions,
        &fixture.vault_id,
        None,
        &["removed".into()],
    )
    .await
    .unwrap();
    let new_id = &outcome.moved[0].1;
    assert_ne!(new_id, "removed");
    let text = engine::load(&fixture.world.pool, &fixture.automatic_id)
        .await
        .unwrap()
        .encode()
        .unwrap();
    engine::recompute_memory(
        &fixture.world.pool,
        new_id,
        &[(fixture.automatic_id.clone(), text, None)],
        crate::media::embeddings::EMBEDDING_MODEL_KEY,
    )
    .await
    .unwrap();
    assert!(!engine::members(&fixture.world.pool, &fixture.automatic_id)
        .await
        .unwrap()
        .contains(new_id));
}
