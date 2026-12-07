import { computeStreaks, localDateString } from "$lib/db/counters";
import type { CounterEntry, CounterKind, CounterMeta } from "$types";

export interface CounterState {
  meta: CounterMeta;
  entries: CounterEntry[];
}

export type CounterMetaPatch = Partial<
  Pick<
    CounterMeta,
    | "start_date"
    | "target_date"
    | "timezone"
    | "text_color"
    | "glow_color"
    | "scene"
  >
>;

function requireManual(meta: CounterMeta, action: string) {
  if (meta.kind !== "increase_manual") {
    throw new Error(`${action} is only valid for increase_manual counters`);
  }
}

function withManualTotals(
  state: CounterState,
  today: string,
  now: number,
): CounterState {
  const entries = [...state.entries].sort((a, b) =>
    a.entry_date.localeCompare(b.entry_date),
  );
  const streaks = computeStreaks(entries, today);
  const lastIncrement =
    [...entries].reverse().find(entry => entry.increment_count > 0)
      ?.entry_date ?? null;
  return {
    entries,
    meta: {
      ...state.meta,
      total_count: entries.reduce((sum, e) => sum + e.increment_count, 0),
      days_count: streaks.days_count,
      current_streak: streaks.current_streak,
      best_streak: streaks.best_streak,
      last_increment_date: lastIncrement,
      updated_at: now,
    },
  };
}

function entryOn(
  state: CounterState,
  date: string,
  change: (entry: CounterEntry | undefined) => CounterEntry | null,
): CounterEntry[] {
  const existing = state.entries.find(entry => entry.entry_date === date);
  const next = change(existing);
  const others = state.entries.filter(entry => entry.entry_date !== date);
  return next ? [...others, next] : others;
}

function newEntry(
  memoryId: string,
  date: string,
  count: number,
  note: string | null,
  now: number,
): CounterEntry {
  return {
    id: crypto.randomUUID(),
    memory_id: memoryId,
    entry_date: date,
    increment_count: count,
    note,
    created_at: now,
    updated_at: now,
  };
}

export function incremented(
  state: CounterState,
  amount = 1,
  now = Date.now(),
): CounterState {
  requireManual(state.meta, "incrementCounter");
  const today = localDateString(new Date(now), state.meta.timezone);
  const entries = entryOn(state, today, entry =>
    entry
      ? {
          ...entry,
          increment_count: entry.increment_count + amount,
          updated_at: now,
        }
      : newEntry(state.meta.memory_id, today, amount, null, now),
  );
  return withManualTotals({ ...state, entries }, today, now);
}

export function adjusted(
  state: CounterState,
  date: string,
  delta: number,
  now = Date.now(),
): CounterState {
  requireManual(state.meta, "adjustCounterDayCount");
  const entries = entryOn(state, date, entry => {
    if (entry) {
      return {
        ...entry,
        increment_count: Math.max(0, entry.increment_count + delta),
        updated_at: now,
      };
    }
    return delta > 0
      ? newEntry(state.meta.memory_id, date, delta, null, now)
      : null;
  });
  const today = localDateString(new Date(now), state.meta.timezone);
  return withManualTotals({ ...state, entries }, today, now);
}

export function withDayNote(
  state: CounterState,
  date: string,
  note: string | null,
  now = Date.now(),
): CounterState {
  const entries = entryOn(state, date, entry =>
    entry
      ? { ...entry, note, updated_at: now }
      : newEntry(state.meta.memory_id, date, 0, note, now),
  );
  return { ...state, entries };
}

export function withMeta(
  state: CounterState,
  patch: CounterMetaPatch,
  now = Date.now(),
): CounterState {
  const defined = Object.fromEntries(
    Object.entries(patch).filter(([, value]) => value !== undefined),
  );
  if (Object.keys(defined).length === 0) return state;
  return { ...state, meta: { ...state.meta, ...defined, updated_at: now } };
}

export function withKind(
  state: CounterState,
  kind: Exclude<CounterKind, "increase_manual">,
  now = Date.now(),
): CounterState {
  const meta = state.meta;
  if (meta.kind === "increase_manual") {
    throw new Error("A streak keeps its type");
  }
  if (meta.kind === kind) return state;
  return {
    ...state,
    meta: {
      ...meta,
      kind,
      target_date: kind === "decrease" ? meta.target_date : null,
      origin_kind: null,
      origin_start_date: null,
      origin_target_date: null,
      converted_at: null,
      updated_at: now,
    },
  };
}

export function withContinueAsSince(
  state: CounterState,
  enabled: boolean,
  now = Date.now(),
): CounterState {
  if (state.meta.kind !== "decrease") {
    throw new Error("Only a days until counter has this switch");
  }
  return {
    ...state,
    meta: {
      ...state.meta,
      continue_as_since: enabled ? 1 : 0,
      updated_at: now,
    },
  };
}

export function convertedWhenDue(
  state: CounterState,
  now = Date.now(),
): CounterState | null {
  const meta = state.meta;
  if (
    meta.kind !== "decrease" ||
    !meta.continue_as_since ||
    !meta.target_date
  ) {
    return null;
  }
  const today = localDateString(new Date(now), meta.timezone);
  if (today <= meta.target_date) return null;
  const dayAfter = new Date(`${meta.target_date}T00:00:00`);
  dayAfter.setDate(dayAfter.getDate() + 1);
  const convertedAt = Number.isNaN(dayAfter.getTime())
    ? now
    : dayAfter.getTime();
  return {
    ...state,
    meta: {
      ...meta,
      origin_kind: "decrease",
      origin_start_date: meta.start_date,
      origin_target_date: meta.target_date,
      converted_at: convertedAt,
      kind: "increase_auto",
      start_date: meta.target_date,
      target_date: null,
      updated_at: convertedAt,
    },
  };
}
