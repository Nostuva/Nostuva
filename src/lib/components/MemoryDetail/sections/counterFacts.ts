import {
  addDays,
  addMonths,
  differenceInCalendarDays,
  differenceInCalendarMonths,
  isBefore,
} from "date-fns";
import { computeCounterValue, computeStreaks } from "../../../db/counters";
import type { CounterEntry, CounterMeta } from "$lib/types/counters";
import { parseIso, toIso } from "../../../utils/counterDays";

export function counterFacts(
  meta: CounterMeta,
  entries: CounterEntry[],
  today: string,
) {
  if (meta.kind === "increase_manual") {
    const logged = entries.filter(entry => entry.increment_count > 0);
    return {
      kind: meta.kind,
      today:
        logged.find(entry => entry.entry_date === today)?.increment_count ?? 0,
      first: logged.map(entry => entry.entry_date).sort()[0],
      ...computeStreaks(logged, today),
    };
  }

  const start = parseIso(meta.start_date);
  const now = parseIso(today);
  const count = computeCounterValue(meta, today);
  if (meta.kind === "decrease") {
    const length = meta.target_date
      ? differenceInCalendarDays(parseIso(meta.target_date), start)
      : null;
    const through =
      length === null
        ? null
        : length === 0
          ? count === 0
            ? 100
            : 0
          : Math.max(
              0,
              Math.min(100, Math.round((100 * (length - count)) / length)),
            );
    return { kind: meta.kind, count, length, through };
  }

  let months = Math.max(0, differenceInCalendarMonths(now, start));
  if (months && isBefore(now, addMonths(start, months))) months--;
  const days = Math.max(
    0,
    differenceInCalendarDays(now, addMonths(start, months)),
  );
  const hundred = (Math.floor(count / 100) + 1) * 100;
  const month = {
    date: toIso(addMonths(start, months + 1)),
    amount: months + 1,
    unit: "month",
  };
  const year = {
    date: toIso(addMonths(start, (Math.floor(months / 12) + 1) * 12)),
    amount: Math.floor(months / 12) + 1,
    unit: "year",
  };
  const hundredth = {
    date: toIso(
      addDays(start, hundred - (meta.origin_kind === "decrease" ? 0 : 1)),
    ),
    amount: hundred,
    unit: "day",
  };
  const next = [year, month, hundredth].reduce((first, mark) =>
    mark.date < first.date ? mark : first,
  );
  return { kind: meta.kind, count, months, days, next };
}

export function counted(amount: number, unit: string): string {
  return `${amount} ${unit}${amount === 1 ? "" : "s"}`;
}
