import { getDb } from "./index";
import type {
  CounterEntry,
  CounterKind,
  CounterMeta,
  CreateCounterInput,
} from "$types";

export function localDateString(date: Date, timezone?: string | null): string {
  if (timezone) {
    return date.toLocaleDateString("en-CA", { timeZone: timezone });
  }
  const y = date.getFullYear();
  const m = String(date.getMonth() + 1).padStart(2, "0");
  const d = String(date.getDate()).padStart(2, "0");
  return `${y}-${m}-${d}`;
}

function daysBetween(start: string, end: string): number {
  const startMs = Date.parse(`${start}T00:00:00`);
  const endMs = Date.parse(`${end}T00:00:00`);
  return Math.round((endMs - startMs) / 86_400_000);
}

export function computeCounterValue(
  meta: Pick<
    CounterMeta,
    "kind" | "start_date" | "target_date" | "total_count"
  > & { origin_kind?: CounterKind | null },
  today = localDateString(new Date()),
): number {
  if (meta.kind === "increase_auto") {
    const firstDay = meta.origin_kind === "decrease" ? 0 : 1;
    return Math.max(0, daysBetween(meta.start_date, today) + firstDay);
  }
  if (meta.kind === "decrease") {
    if (!meta.target_date) return 0;
    return Math.max(0, daysBetween(today, meta.target_date));
  }
  return meta.total_count;
}

export function computeStreaks(
  entries: Pick<CounterEntry, "entry_date" | "increment_count">[],
  today = localDateString(new Date()),
): { current_streak: number; best_streak: number; days_count: number } {
  const activeDates = [
    ...new Set(
      entries
        .filter(entry => entry.increment_count > 0)
        .map(entry => entry.entry_date),
    ),
  ].sort();

  const days_count = activeDates.length;
  if (activeDates.length === 0) {
    return { current_streak: 0, best_streak: 0, days_count: 0 };
  }

  let best_streak = 1;
  let run = 1;
  for (let i = 1; i < activeDates.length; i++) {
    if (daysBetween(activeDates[i - 1], activeDates[i]) === 1) {
      run += 1;
      best_streak = Math.max(best_streak, run);
    } else {
      run = 1;
    }
  }

  const dateSet = new Set(activeDates);
  let current_streak = 0;
  let cursor = today;
  while (dateSet.has(cursor)) {
    current_streak += 1;
    const prev = new Date(`${cursor}T00:00:00`);
    prev.setDate(prev.getDate() - 1);
    cursor = localDateString(prev);
  }

  return { current_streak, best_streak, days_count };
}

export async function createCounter(
  input: CreateCounterInput,
): Promise<string> {
  const db = await getDb();
  const now = Date.now();
  const memoryId = crypto.randomUUID();

  await db.execute(
    `INSERT INTO memories (id, type, title, created_at, updated_at)
     VALUES ($1, 'counter', $2, $3, $3)`,
    [memoryId, input.title ?? null, now],
  );
  try {
    await db.execute(
      `INSERT INTO counter_meta (
         memory_id, kind, start_date, target_date, total_count, days_count,
         current_streak, best_streak, last_increment_date, timezone,
         scene, created_at, updated_at
       ) VALUES ($1, $2, $3, $4, 0, 0, 0, 0, NULL, $5, $6, $7, $7)`,
      [
        memoryId,
        input.kind,
        input.start_date,
        input.target_date ?? null,
        input.timezone ?? null,
        input.scene ?? null,
        now,
      ],
    );
  } catch (error) {
    await db.execute(`DELETE FROM memories WHERE id = $1`, [memoryId]);
    throw error;
  }

  return memoryId;
}

export async function getCounterMeta(
  memoryId: string,
): Promise<CounterMeta | null> {
  const db = await getDb();
  const rows = await db.select<CounterMeta[]>(
    `SELECT * FROM counter_meta WHERE memory_id = $1`,
    [memoryId],
  );
  return rows[0] ?? null;
}

export async function getCounterEntries(
  memoryId: string,
): Promise<CounterEntry[]> {
  const db = await getDb();
  return db.select<CounterEntry[]>(
    `SELECT * FROM counter_entries
     WHERE memory_id = $1
     ORDER BY entry_date ASC`,
    [memoryId],
  );
}

export async function getCounterEntryForDate(
  memoryId: string,
  entryDate: string,
): Promise<CounterEntry | null> {
  const db = await getDb();
  const rows = await db.select<CounterEntry[]>(
    `SELECT * FROM counter_entries
     WHERE memory_id = $1 AND entry_date = $2`,
    [memoryId, entryDate],
  );
  return rows[0] ?? null;
}

async function recomputeManualAggregates(
  memoryId: string,
  today: string,
): Promise<void> {
  const entries = await getCounterEntries(memoryId);
  const total_count = entries.reduce(
    (sum, entry) => sum + entry.increment_count,
    0,
  );
  const streaks = computeStreaks(entries, today);
  const lastIncrementDate =
    [...entries].reverse().find(entry => entry.increment_count > 0)
      ?.entry_date ?? null;

  const db = await getDb();
  await db.execute(
    `UPDATE counter_meta
     SET total_count = $1,
         days_count = $2,
         current_streak = $3,
         best_streak = $4,
         last_increment_date = $5,
         updated_at = $6
     WHERE memory_id = $7`,
    [
      total_count,
      streaks.days_count,
      streaks.current_streak,
      streaks.best_streak,
      lastIncrementDate,
      Date.now(),
      memoryId,
    ],
  );
}

export async function incrementCounter(
  memoryId: string,
  amount = 1,
  entryDate?: string,
): Promise<CounterMeta> {
  const meta = await getCounterMeta(memoryId);
  if (!meta) {
    throw new Error(`Counter meta not found for memory ${memoryId}`);
  }
  if (meta.kind !== "increase_manual") {
    throw new Error(
      "incrementCounter is only valid for increase_manual counters",
    );
  }

  const today = entryDate ?? localDateString(new Date(), meta.timezone);
  const now = Date.now();
  const db = await getDb();

  const existing = await getCounterEntryForDate(memoryId, today);
  if (existing) {
    await db.execute(
      `UPDATE counter_entries
       SET increment_count = increment_count + $1, updated_at = $2
       WHERE id = $3`,
      [amount, now, existing.id],
    );
  } else {
    await db.execute(
      `INSERT INTO counter_entries (
         id, memory_id, entry_date, increment_count, note, created_at, updated_at
       ) VALUES ($1, $2, $3, $4, NULL, $5, $5)`,
      [crypto.randomUUID(), memoryId, today, amount, now],
    );
  }

  await recomputeManualAggregates(memoryId, today);

  const updated = await getCounterMeta(memoryId);
  if (!updated) {
    throw new Error(`Counter meta missing after increment for ${memoryId}`);
  }
  return updated;
}

export async function adjustCounterDayCount(
  memoryId: string,
  entryDate: string,
  delta: number,
): Promise<CounterMeta> {
  const meta = await getCounterMeta(memoryId);
  if (!meta) {
    throw new Error(`Counter meta not found for memory ${memoryId}`);
  }
  if (meta.kind !== "increase_manual") {
    throw new Error(
      "adjustCounterDayCount is only valid for increase_manual counters",
    );
  }

  const now = Date.now();
  const db = await getDb();
  const existing = await getCounterEntryForDate(memoryId, entryDate);
  if (existing) {
    await db.execute(
      `UPDATE counter_entries
       SET increment_count = MAX(0, increment_count + $1), updated_at = $2
       WHERE id = $3`,
      [delta, now, existing.id],
    );
  } else if (delta > 0) {
    await db.execute(
      `INSERT INTO counter_entries (
         id, memory_id, entry_date, increment_count, note, created_at, updated_at
       ) VALUES ($1, $2, $3, $4, NULL, $5, $5)`,
      [crypto.randomUUID(), memoryId, entryDate, delta, now],
    );
  }

  await recomputeManualAggregates(
    memoryId,
    localDateString(new Date(), meta.timezone),
  );

  const updated = await getCounterMeta(memoryId);
  if (!updated) {
    throw new Error(`Counter meta missing after adjustment for ${memoryId}`);
  }
  return updated;
}

export async function setCounterDayNote(
  memoryId: string,
  entryDate: string,
  note: string | null,
): Promise<void> {
  const db = await getDb();
  const now = Date.now();
  const existing = await getCounterEntryForDate(memoryId, entryDate);

  if (existing) {
    await db.execute(
      `UPDATE counter_entries SET note = $1, updated_at = $2 WHERE id = $3`,
      [note, now, existing.id],
    );
    return;
  }

  await db.execute(
    `INSERT INTO counter_entries (
       id, memory_id, entry_date, increment_count, note, created_at, updated_at
     ) VALUES ($1, $2, $3, 0, $4, $5, $5)`,
    [crypto.randomUUID(), memoryId, entryDate, note, now],
  );
}

export async function updateCounterMeta(
  memoryId: string,
  data: Partial<
    Pick<
      CounterMeta,
      | "start_date"
      | "target_date"
      | "timezone"
      | "text_color"
      | "glow_color"
      | "scene"
    >
  >,
): Promise<void> {
  const db = await getDb();
  const fields: string[] = [];
  const values: (string | number | null)[] = [];
  let idx = 1;

  if (data.start_date !== undefined) {
    fields.push(`start_date = $${idx++}`);
    values.push(data.start_date);
  }
  if (data.target_date !== undefined) {
    fields.push(`target_date = $${idx++}`);
    values.push(data.target_date);
  }
  if (data.timezone !== undefined) {
    fields.push(`timezone = $${idx++}`);
    values.push(data.timezone);
  }
  if (data.text_color !== undefined) {
    fields.push(`text_color = $${idx++}`);
    values.push(data.text_color);
  }
  if (data.glow_color !== undefined) {
    fields.push(`glow_color = $${idx++}`);
    values.push(data.glow_color);
  }
  if (data.scene !== undefined) {
    fields.push(`scene = $${idx++}`);
    values.push(data.scene);
  }

  if (fields.length === 0) return;

  fields.push(`updated_at = $${idx++}`);
  values.push(Date.now());
  values.push(memoryId);

  await db.execute(
    `UPDATE counter_meta SET ${fields.join(", ")} WHERE memory_id = $${idx}`,
    values,
  );
}

export function isManualCounterKind(kind: CounterKind): boolean {
  return kind === "increase_manual";
}
