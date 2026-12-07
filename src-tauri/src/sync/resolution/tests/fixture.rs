use crate::sync::exchange::tests::fixture::{pull_between, settle, Peer};
use crate::sync::resolution::{resolve_plain, Choice, Outcome, Pick, Resolution};
use crate::sync::versions::{conflict, load_header, open_conflicts, Conflict, VersionHeader};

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

pub async fn shared_pair() -> (Peer, Peer) {
    let a = Peer::new("device-a").await;
    let b = Peer::new("device-b").await;
    a.add_note("shared", "Shared", "original").await;
    settle(&a, &b).await;
    assert_eq!(b.body("shared").await.as_deref(), Some("original"));
    (a, b)
}

pub async fn pair_with_both_edits() -> (Peer, Peer) {
    let (a, b) = shared_pair().await;
    a.set_body("shared", "edited on a").await;
    b.set_body("shared", "edited on b").await;
    exchange_both_ways(&a, &b).await;
    (a, b)
}

pub async fn exchange_both_ways(a: &Peer, b: &Peer) {
    pull_between(a, b).await.unwrap();
    pull_between(b, a).await.unwrap();
}

pub async fn only_conflict(peer: &Peer) -> Conflict {
    let mut conn = peer.pool().acquire().await.unwrap();
    let mut open = open_conflicts(&mut conn).await.unwrap();
    assert_eq!(open.len(), 1, "expected exactly one open conflict");
    open.remove(0)
}

pub async fn current(peer: &Peer, conflict_id: &str) -> Conflict {
    let mut conn = peer.pool().acquire().await.unwrap();
    conflict(&mut conn, conflict_id).await.unwrap().unwrap()
}

pub async fn header(peer: &Peer, version_id: &str) -> VersionHeader {
    let mut conn = peer.pool().acquire().await.unwrap();
    load_header(&mut conn, version_id).await.unwrap().unwrap()
}

pub async fn choose(peer: &Peer, found: &Conflict, choice: Choice) -> Outcome {
    resolve_plain(
        peer.pool(),
        &peer.id,
        Pick {
            conflict_id: &found.conflict_id,
            expected_local: &found.local_version_id,
            expected_remote: &found.remote_version_id,
            choice,
        },
    )
    .await
    .unwrap()
}

pub async fn resolved(peer: &Peer, found: &Conflict, choice: Choice) -> Resolution {
    match choose(peer, found, choice).await {
        Outcome::Resolved { resolution } => resolution,
        Outcome::Stale { .. } => panic!("the choice was stale"),
    }
}

pub async fn head_of(peer: &Peer, memory_id: &str) -> VersionHeader {
    let mut conn = peer.pool().acquire().await.unwrap();
    crate::sync::versions::local_head(
        &mut conn,
        &crate::sync::capture::ResourceRef::new(
            crate::sync::capture::ResourceKind::Memory,
            memory_id,
        ),
    )
    .await
    .unwrap()
    .expect("a local head")
}

pub async fn exists(peer: &Peer, memory_id: &str) -> bool {
    peer.count(&format!(
        "SELECT COUNT(*) FROM memories WHERE id = '{memory_id}'"
    ))
    .await
        == 1
}
