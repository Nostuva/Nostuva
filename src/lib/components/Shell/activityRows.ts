import type { ActivityEvent, ActivityWork } from "$lib/activity/model";
import { LOTUS_METRICS } from "./lotusLayout";

export type ActivityFilter = "all" | "errors" | "undoable";

export const ACTIVITY_FILTERS: ReadonlyArray<{
  id: ActivityFilter;
  label: string;
}> = [
  { id: "all", label: "All" },
  { id: "errors", label: "Errors" },
  { id: "undoable", label: "Undoable" },
];

export const FALLBACK_DETAIL =
  "Try the action again. If it keeps failing, save diagnostics from Settings → About.";

export const QUIET_LINES: Record<ActivityFilter, string> = {
  all: "Nothing yet. Saves, undos and errors will appear here.",
  errors: "No errors.",
  undoable: "Nothing to undo.",
};

export type ActivityRow =
  | { type: "work"; id: string; job: ActivityWork }
  | {
      type: "event";
      id: string;
      event: ActivityEvent;
      group: "Today" | "Earlier" | null;
    };

export type RowAction =
  | { kind: "undo" }
  | { kind: "link"; label: string; href: string }
  | { kind: "run"; label: string }
  | { kind: "details" }
  | null;

export interface ActivityCounts {
  all: number;
  errors: number;
  undoable: number;
}

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;

export function mergeEvents(
  history: readonly ActivityEvent[],
  pendingErrors: readonly ActivityEvent[],
): ActivityEvent[] {
  const byId = new Map<string, ActivityEvent>();
  for (const event of [...pendingErrors, ...history]) byId.set(event.id, event);
  return [...byId.values()].sort((a, b) => b.time - a.time);
}

export function countEvents(events: readonly ActivityEvent[]): ActivityCounts {
  return {
    all: events.length,
    errors: events.filter(event => event.kind === "error").length,
    undoable: events.filter(event => event.kind === "undo").length,
  };
}

export function filterEvents(
  events: readonly ActivityEvent[],
  filter: ActivityFilter,
): ActivityEvent[] {
  if (filter === "errors") return events.filter(e => e.kind === "error");
  if (filter === "undoable") return events.filter(e => e.kind === "undo");
  return [...events];
}

export function startOfDay(now: number): number {
  const date = new Date(now);
  date.setHours(0, 0, 0, 0);
  return date.getTime();
}

export function buildRows(
  events: readonly ActivityEvent[],
  work: readonly ActivityWork[],
  filter: ActivityFilter,
  now: number,
): ActivityRow[] {
  const today = startOfDay(now);
  const spans =
    events.some(event => event.time >= today) &&
    events.some(event => event.time < today);
  const rows: ActivityRow[] = [];
  if (filter === "all")
    for (const job of work) rows.push({ type: "work", id: job.id, job });
  let previous: "Today" | "Earlier" | null = null;
  for (const event of events) {
    const day = event.time >= today ? "Today" : "Earlier";
    rows.push({
      type: "event",
      id: event.id,
      event,
      group: spans && day !== previous ? day : null,
    });
    previous = day;
  }
  return rows;
}

export function rowHeights(
  rows: readonly ActivityRow[],
  expandedId: string | null,
): number[] {
  return rows.map(row => {
    const label =
      row.type === "event" && row.group ? LOTUS_METRICS.groupLabel : 0;
    const detail = row.id === expandedId ? LOTUS_METRICS.detail : 0;
    return LOTUS_METRICS.activityRow + label + detail;
  });
}

export function timeLabel(time: number, now: number): string {
  const age = Math.max(0, now - time);
  if (age < MINUTE) return "Just now";
  if (age < HOUR) return `${Math.floor(age / MINUTE)} min ago`;
  const date = new Date(time);
  const clock = date.toLocaleTimeString(undefined, {
    hour: "numeric",
    minute: "2-digit",
  });
  if (time >= startOfDay(now)) return clock;
  const weekday = date.toLocaleDateString(undefined, { weekday: "short" });
  return `${weekday} ${clock}`;
}

export function stateWord(event: ActivityEvent): string | null {
  if (event.undo === "undone") return "Undone";
  if (event.kind === "error" && event.resolved) return "Resolved";
  return null;
}

export function metaLine(event: ActivityEvent, now: number): string {
  return [stateWord(event), timeLabel(event.time, now)]
    .filter(Boolean)
    .join(" · ");
}

export function workLine(job: ActivityWork): string {
  return job.progress === null
    ? "Working"
    : `${Math.round(job.progress * 100)}%`;
}

export function rowAction(
  event: ActivityEvent,
  flags: { canUndo: boolean; canFix: boolean; busy: boolean },
): RowAction {
  if (event.kind === "undo")
    return flags.canUndo || flags.busy ? { kind: "undo" } : null;
  if (event.kind === "silent") return event.detail ? { kind: "details" } : null;
  if (event.kind !== "error" || event.resolved) return null;
  const fix = event.fix;
  if (fix?.href) return { kind: "link", label: fix.label, href: fix.href };
  if (fix && fix.label !== "Details" && (flags.canFix || flags.busy))
    return { kind: "run", label: fix.label };
  return { kind: "details" };
}

export function unseenErrorIds(rows: readonly ActivityRow[]): string[] {
  return rows.flatMap(row =>
    row.type === "event" && row.event.kind === "error" && !row.event.seen
      ? [row.event.id]
      : [],
  );
}
