import { getDb } from "./index";
import type { Memory } from "$types";

export type TaskState = "pending" | "completed" | "canceled";
export type ResetTargetScope = "memory" | "tasks";
export type ResetSource = "manual" | "scheduled";

export interface TodoMeta {
  memory_id: string;
  last_reset_at: number | null;
  created_at: number;
  updated_at: number;
}

export interface TodoResetEvent {
  id: string;
  memory_id: string;
  target_scope: ResetTargetScope;
  source: ResetSource;
  schedule_id: string | null;
  occurrence_id: string | null;
  reset_at: number;
  comment: string | null;
  created_at: number;
  updated_at: number;
}

export interface TodoResetEventTask {
  event_id: string;
  task_item_id: string;
  memory_id: string;
  previous_state: "completed" | "canceled";
  next_state: "pending";
  task_comment: string | null;
}

export interface TodoMemoryRow extends Memory {
  last_reset_at: number | null;
  pending_count: number;
  completed_count: number;
  canceled_count: number;
}

export interface TaskItemRow {
  id: string;
  memory_id: string;
  position: number;
  text: string | null;
  state: TaskState;
  comment: string | null;
  deleted_at: number | null;
  last_transition_at: number | null;
  last_reset_at: number | null;
  created_at: number;
  updated_at: number;
  memory_title: string | null;
}

export interface ResetSummary {
  targetScope: ResetTargetScope;
  matchedTaskCount: number;
  resetTaskCount: number;
  skippedTaskCount: number;
}

export type TodoMemoryFilter = "all" | "has_open" | "all_done";
export type TaskItemFilter = "all" | "pending" | "completed" | "canceled";

export async function ensureTodoMeta(memoryId: string): Promise<void> {
  const db = await getDb();
  const now = Date.now();
  await db.execute(
    `INSERT OR IGNORE INTO todo_meta (memory_id, created_at, updated_at) VALUES ($1, $2, $2)`,
    [memoryId, now],
  );
}

export async function getTodoMeta(memoryId: string): Promise<TodoMeta | null> {
  const db = await getDb();
  const res = await db.select<TodoMeta[]>(
    `SELECT * FROM todo_meta WHERE memory_id = $1`,
    [memoryId],
  );
  return res[0] || null;
}

export async function getTodoResetEvents(
  memoryId: string,
): Promise<TodoResetEvent[]> {
  const db = await getDb();
  return db.select<TodoResetEvent[]>(
    `SELECT * FROM todo_reset_events
     WHERE memory_id = $1
     ORDER BY reset_at DESC`,
    [memoryId],
  );
}

export async function getTodoResetEventTasks(
  eventId: string,
): Promise<TodoResetEventTask[]> {
  const db = await getDb();
  return db.select<TodoResetEventTask[]>(
    `SELECT * FROM todo_reset_event_tasks WHERE event_id = $1`,
    [eventId],
  );
}

export async function listTodoMemories(
  filter: TodoMemoryFilter = "all",
): Promise<TodoMemoryRow[]> {
  const db = await getDb();
  let havingClause = "";
  if (filter === "has_open") {
    havingClause = `HAVING SUM(CASE WHEN ti.state = 'pending' AND ti.deleted_at IS NULL THEN 1 ELSE 0 END) > 0`;
  } else if (filter === "all_done") {
    havingClause = `HAVING SUM(CASE WHEN ti.deleted_at IS NULL THEN 1 ELSE 0 END) > 0
      AND SUM(CASE WHEN ti.state = 'pending' AND ti.deleted_at IS NULL THEN 1 ELSE 0 END) = 0`;
  }

  return db.select<TodoMemoryRow[]>(
    `SELECT
       m.id, m.type, m.title, m.body, m.description, m.source_url, m.source_kind,
       m.payload_json, m.created_at, m.updated_at, m.deleted_at,
       tm.last_reset_at,
       SUM(CASE WHEN ti.state = 'pending' AND ti.deleted_at IS NULL THEN 1 ELSE 0 END) AS pending_count,
       SUM(CASE WHEN ti.state = 'completed' AND ti.deleted_at IS NULL THEN 1 ELSE 0 END) AS completed_count,
       SUM(CASE WHEN ti.state = 'canceled' AND ti.deleted_at IS NULL THEN 1 ELSE 0 END) AS canceled_count
     FROM memories m
     INNER JOIN todo_meta tm ON tm.memory_id = m.id
     INNER JOIN memory_tags mt ON mt.memory_id = m.id AND mt.tag_key = 'todo'
     LEFT JOIN memory_task_items ti ON ti.memory_id = m.id
     WHERE m.deleted_at IS NULL
     GROUP BY m.id
     ${havingClause}
     ORDER BY m.updated_at DESC`,
  );
}

export async function listTaskItems(
  filter: TaskItemFilter = "all",
): Promise<TaskItemRow[]> {
  const db = await getDb();
  let stateClause = "";
  if (filter !== "all") {
    stateClause = `AND ti.state = '${filter}'`;
  }

  return db.select<TaskItemRow[]>(
    `SELECT
       ti.id, ti.memory_id, ti.position, ti.text, ti.state, ti.comment,
       ti.deleted_at, ti.last_transition_at, ti.last_reset_at,
       ti.created_at, ti.updated_at,
       m.title AS memory_title
     FROM memory_task_items ti
     INNER JOIN memories m ON m.id = ti.memory_id
     INNER JOIN memory_tags mt ON mt.memory_id = m.id AND mt.tag_key = 'todo'
     WHERE m.deleted_at IS NULL AND ti.deleted_at IS NULL
     ${stateClause}
     ORDER BY
       CASE ti.state WHEN 'pending' THEN 0 WHEN 'completed' THEN 1 ELSE 2 END,
       m.updated_at DESC,
       ti.position ASC`,
  );
}

export async function listMemoryTaskItems(
  memoryId: string,
  includeArchived = false,
): Promise<TaskItemRow[]> {
  const db = await getDb();
  const archivedClause = includeArchived ? "" : "AND ti.deleted_at IS NULL";

  return db.select<TaskItemRow[]>(
    `SELECT
       ti.id, ti.memory_id, ti.position, ti.text, ti.state, ti.comment,
       ti.deleted_at, ti.last_transition_at, ti.last_reset_at,
       ti.created_at, ti.updated_at,
       m.title AS memory_title
     FROM memory_task_items ti
     INNER JOIN memories m ON m.id = ti.memory_id
     WHERE ti.memory_id = $1 ${archivedClause}
     ORDER BY ti.position ASC`,
    [memoryId],
  );
}
