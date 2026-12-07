import { formatDate } from "../../utils/formatDate";
import type { Block, BlockReading, DateReading } from "../../types";
import { MONTH_ABBREVIATIONS } from "./dateMenuModel";

const EN_DASH = "–";

function isDateReading(
  reading: BlockReading | undefined,
): reading is DateReading {
  return typeof reading === "object" && reading !== null;
}

function lastDay(reading: DateReading): Date {
  return new Date(reading.to_ms - 1);
}

function sameMonth(first: Date, second: Date): boolean {
  return (
    first.getFullYear() === second.getFullYear() &&
    first.getMonth() === second.getMonth()
  );
}

function spanText(reading: DateReading, now: Date): string {
  const first = new Date(reading.from_ms);
  const last = lastDay(reading);
  const unlessCurrent = { year: "unlessCurrent", now } as const;
  if (sameMonth(first, last) && first.getDate() === last.getDate()) {
    return formatDate(first, unlessCurrent);
  }
  if (sameMonth(first, last)) {
    return `${first.getDate()}${EN_DASH}${formatDate(last, unlessCurrent)}`;
  }
  const crossYear = first.getFullYear() !== last.getFullYear();
  const startOptions = crossYear
    ? ({ year: "always" } as const)
    : unlessCurrent;
  return `${formatDate(first, startOptions)} ${EN_DASH} ${formatDate(last, unlessCurrent)}`;
}

function wholeUnitText(reading: DateReading, now: Date): string | null {
  const first = new Date(reading.from_ms);
  if (reading.granularity === "year") return String(first.getFullYear());
  if (reading.granularity === "month") {
    return `${MONTH_ABBREVIATIONS[first.getMonth()]} ${first.getFullYear()}`;
  }
  if (reading.granularity === "day") {
    return formatDate(first, { year: "always", now });
  }
  return null;
}

function isWord(value: string): boolean {
  return /^(?:today|yesterday|(?:this|last)[\s_-]+(?:week|month|year))$/i.test(
    value,
  );
}

export function dateBlockLabel(
  block: Block,
  reading: BlockReading | undefined,
  now: Date = new Date(),
): string | null {
  if (block.kind !== "date" || !isDateReading(reading)) return null;
  const value = block.values[0] ?? "";
  if (isWord(value)) {
    return `${value.replaceAll("-", " ")} (${spanText(reading, now)})`;
  }
  return wholeUnitText(reading, now) ?? spanText(reading, now);
}
