import type { CounterMeta } from "$lib/types/counters";
import { parseIso } from "./counterDays";
import { formatDate } from "./formatDate";

function originDay(iso: string, thisYear: number): string {
  return formatDate(parseIso(iso), {
    year: "unlessCurrent",
    now: new Date(thisYear, 0, 1),
  });
}

export function countdownOriginLine(
  meta: Pick<
    CounterMeta,
    "origin_kind" | "origin_start_date" | "origin_target_date"
  >,
  thisYear = new Date().getFullYear(),
): string | null {
  if (
    meta.origin_kind !== "decrease" ||
    !meta.origin_start_date ||
    !meta.origin_target_date
  ) {
    return null;
  }
  const from = originDay(meta.origin_start_date, thisYear);
  const to = originDay(meta.origin_target_date, thisYear);
  return `Counted down from ${from} to ${to}`;
}
