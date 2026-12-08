use std::path::Path;

use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use tempfile::TempDir;

use crate::aggregate::{apply_memory_aggregate, apply_space_descriptor, apply_tag_descriptor};
use crate::aggregate::{MemoryAggregateV1, Package, SpaceDescriptorV1, TagDescriptorV1};
use crate::sync::capture::{dirty_resources, ReceiveTransaction, ResourceKind, ResourceRef};
use crate::sync::versions::{
    accept_remote, commit_dirty, load_bundle, local_head, versions_to_send, CommitReport, DeviceId,
    Received, VersionBundle, VersionError, VersionHeader,
};
use crate::testing::apply_migrations;

pub const TODO_GRAPH: &str = "
    INSERT INTO memories (id, type, title, body, created_at, updated_at, date_at)
      VALUES ('todo-1', 'note', 'Chores', 'weekly', 1700000000000, 1700000000000, 1700000000000);
    INSERT INTO todo_meta (memory_id, last_reset_at, created_at, updated_at)
      VALUES ('todo-1', 1700000010000, 1700000009000, 1700000009100);
    INSERT INTO memory_task_items (id, memory_id, position, text, state, comment, created_at,
                                   updated_at, completed_count) VALUES
      ('task-a', 'todo-1', 0, 'Buy milk', 'pending', NULL, 1700000009200, 1700000009210, 0),
      ('task-b', 'todo-1', 1, 'Call mum', 'completed', 'done early', 1700000009220, 1700000009310, 2);
    INSERT INTO memory_schedules (id, memory_id, kind, enabled, mode, freq, time_mode, hour, minute,
                                  timezone, content_mode, channel, created_at, updated_at,
                                  repeat_interval, end_mode)
      VALUES ('sched-reset', 'todo-1', 'todo_reset', 1, 'recurring', 'weekly', 'exact', 8, 30,
              'Europe/Paris', 'auto', 'local', 1700000011000, 1700000011100, 1, 'never');
    INSERT INTO schedule_days (id, schedule_id, weekday) VALUES ('day-1', 'sched-reset', 1);
    INSERT INTO schedule_targets (schedule_id, target_scope, task_item_id)
      VALUES ('sched-reset', 'tasks', 'task-a');
    INSERT INTO schedule_occurrences (id, schedule_id, memory_id, kind, fire_at, status, attempts,
                                      created_at) VALUES
      ('occ-fired', 'sched-reset', 'todo-1', 'todo_reset', 1700000012000, 'fired', 1, 1700000011500),
      ('occ-pending', 'sched-reset', 'todo-1', 'todo_reset', 4100000000000, 'pending', 0, 1700000011600);
    INSERT INTO todo_reset_events (id, memory_id, target_scope, source, schedule_id, occurrence_id,
                                   reset_at, comment, created_at, updated_at)
      VALUES ('reset-1', 'todo-1', 'tasks', 'scheduled', 'sched-reset', 'occ-fired',
              1700000012000, 'weekly reset', 1700000012100, 1700000012200);
    INSERT INTO todo_reset_event_tasks (event_id, task_item_id, memory_id, previous_state, task_comment)
      VALUES ('reset-1', 'task-b', 'todo-1', 'completed', 'done early');
";

pub struct Node {
    pub id: DeviceId,
    pub pool: SqlitePool,
    dir: TempDir,
}

async fn connect(path: &Path) -> SqlitePool {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true);
    SqlitePoolOptions::new()
        .max_connections(4)
        .connect_with(options)
        .await
        .expect("open test database")
}

pub fn device(name: &str) -> DeviceId {
    DeviceId::parse(name).unwrap()
}

pub fn memory(id: &str) -> ResourceRef {
    ResourceRef::new(ResourceKind::Memory, id)
}

pub fn space_ref(id: &str) -> ResourceRef {
    ResourceRef::new(ResourceKind::Space, id)
}

pub fn tag_ref(name: &str) -> ResourceRef {
    ResourceRef::new(ResourceKind::Tag, name)
}

impl Node {
    pub async fn new(name: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let pool = connect(&dir.path().join("library.db")).await;
        apply_migrations(&pool).await;
        let node = Self {
            id: device(name),
            pool,
            dir,
        };
        node.commit().await;
        node
    }

    pub async fn memory_versions(&self) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM sync_versions WHERE resource_kind = 'memory'")
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    pub async fn memory_payloads(&self) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM sync_version_payloads p
             JOIN sync_versions v ON v.version_id = p.version_id
             WHERE v.resource_kind = 'memory'",
        )
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    pub async fn owed_memories(&self, peer: &DeviceId) -> Vec<VersionBundle> {
        let mut conn = self.pool.acquire().await.unwrap();
        versions_to_send(&mut conn, peer)
            .await
            .unwrap()
            .into_iter()
            .filter(|bundle| bundle.header.resource.kind == ResourceKind::Memory)
            .collect()
    }

    pub async fn with_note(name: &str, body: &str) -> Self {
        let node = Self::new(name).await;
        node.add_note("m1", body).await;
        node.commit().await;
        node
    }

    pub async fn add_note(&self, id: &str, body: &str) {
        self.exec(&format!(
            "INSERT INTO memories (id, type, title, body, created_at, updated_at, date_at)
             VALUES ('{id}', 'note', 'Title', '{body}', 1700000000000, 1700000000000, 1700000000000)"
        ))
        .await;
    }

    pub async fn set_body(&self, id: &str, body: &str) {
        self.exec(&format!(
            "UPDATE memories SET body = '{body}' WHERE id = '{id}'"
        ))
        .await;
    }

    pub async fn body(&self, id: &str) -> Option<String> {
        sqlx::query_scalar("SELECT body FROM memories WHERE id = $1")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .unwrap()
            .flatten()
    }

    pub async fn exec(&self, sql: &str) {
        sqlx::raw_sql(sql)
            .execute(&self.pool)
            .await
            .unwrap_or_else(|e| panic!("{sql}: {e}"));
    }

    pub async fn count(&self, table: &str) -> i64 {
        sqlx::query_scalar(&format!("SELECT count(*) FROM {table}"))
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    pub async fn commit(&self) -> CommitReport {
        commit_dirty(&self.pool, &self.id).await.unwrap()
    }

    pub async fn dirty(&self) -> Vec<String> {
        dirty_resources(&self.pool)
            .await
            .unwrap()
            .into_iter()
            .map(|d| format!("{}:{}", d.resource.kind.as_str(), d.resource.id))
            .collect()
    }

    pub async fn head(&self, resource: &ResourceRef) -> Option<VersionHeader> {
        let mut conn = self.pool.acquire().await.unwrap();
        local_head(&mut conn, resource).await.unwrap()
    }

    pub async fn head_id(&self, resource: &ResourceRef) -> String {
        self.head(resource).await.expect("a local head").version_id
    }

    pub async fn bundle(&self, resource: &ResourceRef) -> VersionBundle {
        let head = self.head_id(resource).await;
        self.bundle_of(&head).await
    }

    pub async fn bundle_of(&self, version_id: &str) -> VersionBundle {
        let mut conn = self.pool.acquire().await.unwrap();
        load_bundle(&mut conn, version_id)
            .await
            .unwrap()
            .expect("a stored version")
    }

    pub async fn receive(
        &self,
        from: &DeviceId,
        bundle: &VersionBundle,
    ) -> Result<Received, VersionError> {
        let resource = bundle.header.resource.clone();
        let mut tx = ReceiveTransaction::begin(&self.pool, &[resource])
            .await
            .map_err(VersionError::Database)?;
        let received = accept_remote(tx.connection(), &self.id, from, bundle).await?;
        if received.needs_apply() {
            apply_bundle(tx.connection(), bundle).await;
        }
        tx.commit().await.map_err(VersionError::Database)?;
        Ok(received)
    }

    pub async fn pull_head(&self, from: &Node, resource: &ResourceRef) -> Received {
        let bundle = from.bundle(resource).await;
        self.receive(&from.id, &bundle).await.unwrap()
    }

    /// The library as a safety copy holds it: a `VACUUM INTO` of the live database.
    pub async fn safety_copy(&self) -> TempDir {
        let copy = tempfile::tempdir().unwrap();
        sqlx::query("VACUUM INTO ?")
            .bind(copy.path().join("library.db").to_string_lossy().as_ref())
            .execute(&self.pool)
            .await
            .unwrap();
        copy
    }

    pub async fn restore(&mut self, copy: TempDir) {
        self.pool.close().await;
        self.pool = connect(&copy.path().join("library.db")).await;
        self.dir = copy;
    }

    pub async fn restart(&mut self) {
        self.pool.close().await;
        self.pool = connect(&self.dir.path().join("library.db")).await;
    }
}

pub async fn apply_bundle(conn: &mut sqlx::SqliteConnection, bundle: &VersionBundle) {
    let resource = &bundle.header.resource;
    match &bundle.payload {
        Some(bytes) => match resource.kind {
            ResourceKind::Memory => {
                apply_memory_aggregate(conn, &MemoryAggregateV1::decode(bytes).unwrap())
                    .await
                    .unwrap();
            }
            ResourceKind::Space => {
                apply_space_descriptor(conn, &SpaceDescriptorV1::decode(bytes).unwrap())
                    .await
                    .unwrap();
            }
            ResourceKind::Tag => {
                apply_tag_descriptor(conn, &TagDescriptorV1::decode(bytes).unwrap())
                    .await
                    .unwrap();
            }
        },
        None => {
            let statement = match resource.kind {
                ResourceKind::Memory => "DELETE FROM memories WHERE id = $1",
                ResourceKind::Space => "DELETE FROM spaces WHERE id = $1",
                ResourceKind::Tag => "DELETE FROM tag_meta WHERE tag_name = $1",
            };
            sqlx::query(statement)
                .bind(&resource.id)
                .execute(conn)
                .await
                .unwrap();
        }
    }
}
