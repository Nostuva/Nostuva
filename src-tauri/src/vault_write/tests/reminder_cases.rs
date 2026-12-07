use std::sync::Arc;

use sqlx::SqlitePool;

use super::lab::{Lab, KINDS};
use crate::commands::spaces::protect::protect_space;
use crate::commands::spaces::protect::tests::fixture::{
    only_vault_space, World, HEX_SPACE_ID, SENTINEL, VAULT_PASSWORD,
};
use crate::scheduler::os_alarms::testing::{add_reminder, os_alarms, FakeAlarms};
use crate::scheduler::OsAlarms;
use crate::sync::capture::{ResourceKind, ResourceRef};
use crate::sync::exchange::delete_resource;
use crate::testing::insert_memory;
use crate::vault_session::unlock_key_only;
use crate::vault_write::{move_in_with_key, move_out_to_library};

const NOW: i64 = 1_800_000_000_000;
const MINUTE: i64 = 60_000;

struct Reminders {
    fake: Arc<FakeAlarms>,
    alarms: OsAlarms,
}

impl Reminders {
    fn new() -> Self {
        let fake = Arc::new(FakeAlarms::default());
        let alarms = os_alarms(&fake);
        Self { fake, alarms }
    }

    async fn settle(&self, pool: &SqlitePool) {
        self.alarms.reconcile(pool, None, NOW).await.unwrap();
    }

    fn titles(&self) -> Vec<String> {
        self.fake.alarms().into_iter().map(|a| a.title).collect()
    }
}

async fn remind_each(pool: &SqlitePool, memory_ids: &[String]) {
    for (index, memory_id) in memory_ids.iter().enumerate() {
        add_reminder(
            pool,
            memory_id,
            &format!("occurrence-{index}"),
            NOW + (index as i64 + 5) * MINUTE,
        )
        .await;
    }
}

async fn plain_neighbour(pool: &SqlitePool) {
    insert_memory(pool, "neighbour", Some("Pay rent"), None).await;
    add_reminder(pool, "neighbour", "occurrence-neighbour", NOW + 3 * MINUTE).await;
}

fn assert_only_the_neighbour_remains(reminders: &Reminders) {
    assert_eq!(reminders.titles(), vec!["Pay rent".to_string()]);
}

#[tokio::test]
async fn locking_a_space_leaves_no_alarm_for_its_memories_and_unlocking_brings_none_back() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::open(dir.path()).await;
    let seeded = world.seed_space_with_every_kind(HEX_SPACE_ID, 100).await;
    let memory_ids: Vec<String> = seeded.kinds.iter().map(|(_, id)| id.clone()).collect();
    remind_each(&world.pool, &memory_ids).await;
    plain_neighbour(&world.pool).await;
    let reminders = Reminders::new();
    reminders.settle(&world.pool).await;
    assert_eq!(reminders.fake.alarms().len(), memory_ids.len() + 1);
    assert!(reminders.titles().iter().any(|t| t.contains(SENTINEL)));

    protect_space(&world.pool, &world.dirs, world.protect_request(HEX_SPACE_ID))
        .await
        .unwrap();
    reminders.settle(&world.pool).await;

    assert_only_the_neighbour_remains(&reminders);
    let vault_id = only_vault_space(&world).await;
    let sessions = crate::vault_session::Sessions::default();
    crate::vault_session::unlock_space(&sessions, &world.pool, &vault_id, VAULT_PASSWORD)
        .await
        .unwrap();
    reminders.settle(&world.pool).await;
    assert_only_the_neighbour_remains(&reminders);
}

#[tokio::test]
async fn moving_memories_into_a_locked_vault_leaves_no_alarm_for_them() {
    let lab = Lab::protected().await;
    lab.unlock().await;
    let ids: Vec<String> = KINDS.iter().map(|kind| lab.memory_id(kind)).collect();
    let moved = move_out_to_library(&lab.ctx(), &lab.sessions, &lab.vault_id, None, &ids)
        .await
        .unwrap()
        .moved;
    let library_ids: Vec<String> = moved.into_iter().map(|(_, new)| new).collect();
    let pool = &lab.world.pool;
    sqlx::query("DELETE FROM memory_schedules")
        .execute(pool)
        .await
        .unwrap();
    remind_each(pool, &library_ids).await;
    plain_neighbour(pool).await;
    let reminders = Reminders::new();
    reminders.settle(pool).await;
    assert_eq!(reminders.fake.alarms().len(), library_ids.len() + 1);
    lab.sessions.release_all();
    let key = unlock_key_only(pool, &lab.vault_id, VAULT_PASSWORD)
        .await
        .unwrap();

    move_in_with_key(&lab.ctx(), &lab.sessions, &key, &library_ids)
        .await
        .unwrap();
    reminders.settle(pool).await;

    assert_only_the_neighbour_remains(&reminders);
}

#[tokio::test]
async fn moving_memories_into_an_unlocked_vault_leaves_no_alarm_for_them() {
    let lab = Lab::protected().await;
    lab.unlock().await;
    let ids = vec![lab.memory_id("note"), lab.memory_id("image")];
    let moved = move_out_to_library(&lab.ctx(), &lab.sessions, &lab.vault_id, None, &ids)
        .await
        .unwrap()
        .moved;
    let library_ids: Vec<String> = moved.into_iter().map(|(_, new)| new).collect();
    let pool = &lab.world.pool;
    sqlx::query("DELETE FROM memory_schedules")
        .execute(pool)
        .await
        .unwrap();
    remind_each(pool, &library_ids).await;
    let reminders = Reminders::new();
    reminders.settle(pool).await;
    assert_eq!(reminders.fake.alarms().len(), 2);

    crate::vault_write::move_in_with_session(
        &lab.ctx(),
        &lab.sessions,
        &lab.vault_id,
        None,
        &library_ids,
    )
    .await
    .unwrap();
    reminders.settle(pool).await;

    assert!(reminders.fake.alarms().is_empty());
}

#[tokio::test]
async fn a_memory_deleted_by_sync_leaves_no_alarm() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::open(dir.path()).await;
    insert_memory(&world.pool, "removed-remotely", Some("Call mom"), None).await;
    add_reminder(&world.pool, "removed-remotely", "occurrence-removed", NOW + 5 * MINUTE).await;
    plain_neighbour(&world.pool).await;
    let reminders = Reminders::new();
    reminders.settle(&world.pool).await;
    assert_eq!(reminders.fake.alarms().len(), 2);

    let mut conn = world.pool.acquire().await.unwrap();
    let deleted = delete_resource(
        &mut conn,
        &ResourceRef::new(ResourceKind::Memory, "removed-remotely"),
    )
    .await
    .unwrap();
    drop(conn);
    reminders.settle(&world.pool).await;

    assert!(deleted);
    assert_only_the_neighbour_remains(&reminders);
}

#[tokio::test]
async fn a_schedule_dropped_by_a_synced_version_leaves_no_alarm() {
    let dir = tempfile::tempdir().unwrap();
    let world = World::open(dir.path()).await;
    insert_memory(&world.pool, "edited-remotely", Some("Call mom"), None).await;
    add_reminder(&world.pool, "edited-remotely", "occurrence-edited", NOW + 5 * MINUTE).await;
    plain_neighbour(&world.pool).await;
    let reminders = Reminders::new();
    reminders.settle(&world.pool).await;
    assert_eq!(reminders.fake.alarms().len(), 2);

    let mut conn = world.pool.acquire().await.unwrap();
    let mut aggregate = crate::aggregate::read_memory_aggregate(&mut conn, "edited-remotely")
        .await
        .unwrap()
        .unwrap();
    aggregate.schedules.clear();
    crate::aggregate::apply_memory_aggregate(&mut conn, &aggregate)
        .await
        .unwrap();
    drop(conn);
    reminders.settle(&world.pool).await;

    assert_only_the_neighbour_remains(&reminders);
}
