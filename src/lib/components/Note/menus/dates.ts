import { buildDateMenu, monthYearLabel } from "../../Shell/dateMenuModel";
import { warn } from "@tauri-apps/plugin-log";
import { parseSearchText } from "../../../commands/search";
import { formatDate } from "../../../utils/formatDate";
import { editorMenuCopy } from "./copy";

export type DateChoice = "today" | "tomorrow" | "yesterday" | "pick";

export interface DateMenuItem {
  id: string;
  title: string;
  date?: string;
}

const ISO_DATE = /^(\d{4})-(\d{2})-(\d{2})$/;
const PARTIAL_DATE = /^(\d{4})(?:-(\d{2}))?$/;

function partialDateLabel(iso: string): string | null {
  const match = PARTIAL_DATE.exec(iso);
  if (!match) return null;
  if (match[2] === undefined) return match[1];
  const month = Number(match[2]);
  return month >= 1 && month <= 12
    ? monthYearLabel(Number(match[1]), month)
    : null;
}

export const DATE_MENU_ITEMS: readonly DateMenuItem[] = [
  { id: "today", title: editorMenuCopy.date.today },
  { id: "tomorrow", title: editorMenuCopy.date.tomorrow },
  { id: "yesterday", title: editorMenuCopy.date.yesterday },
  { id: "pick", title: editorMenuCopy.date.pick },
];

export function filterDateItems(
  query: string,
  now = new Date(),
): DateMenuItem[] {
  const needle = query.trim().toLowerCase();
  if (!needle) return [...DATE_MENU_ITEMS];
  const relative = DATE_MENU_ITEMS.filter(item =>
    item.title.toLowerCase().startsWith(needle),
  );
  if (relative.length) return relative;
  const menu = buildDateMenu(needle, toIsoDate(now));
  function partial(text: string, title: string): DateMenuItem {
    return { id: text, title, date: text };
  }
  if (menu.level === "year")
    return menu.years.map(item => partial(item.text, item.text));
  if (menu.level === "month") {
    const months = menu.months
      .filter(item => item.open)
      .map(item => partial(item.text, `${item.label} ${menu.year}`));
    return needle.includes("-")
      ? months
      : [partial(menu.whole.text, menu.whole.label), ...months];
  }
  if (menu.level === "day") {
    const days = Array.from(
      { length: 31 },
      (_, i) =>
        `${menu.year}-${String(menu.month).padStart(2, "0")}-${String(i + 1).padStart(2, "0")}`,
    )
      .filter(iso => menu.accepts(iso))
      .map(iso => ({ id: iso, title: formatChipDate(iso), date: iso }));
    return menu.dayTyped
      ? days
      : [partial(menu.whole.text, menu.whole.label), ...days];
  }
  return [];
}

export function dateMenuHint(query: string, now = new Date()): string {
  const menu = buildDateMenu(query, toIsoDate(now));
  return menu.level === "hint" ? menu.message : "No matching date";
}

export async function readDateItems(
  query: string,
  now = new Date(),
): Promise<DateMenuItem[]> {
  const items = filterDateItems(query, now);
  const wordOnly = /^[a-z]/i.test(query) && !/\s/.test(query);
  if (!query.trim() || items.some(item => item.date) || wordOnly) return items;
  const parsed = await parseSearchText(`@${query}`).catch(error => {
    void warn(`Cannot parse the note date: ${String(error)}`);
    return null;
  });
  if (!parsed) return items;
  const block = parsed.blocks.length === 1 ? parsed.blocks[0] : null;
  const reading = block?.reading;
  if (block?.error || !reading || typeof reading !== "object") return items;
  const from = new Date(reading.from_ms);
  if (reading.granularity === "month") {
    const month = toIsoDate(from).slice(0, 7);
    const title = monthYearLabel(from.getFullYear(), from.getMonth() + 1);
    return [{ id: month, title, date: month }, ...items];
  }
  if (reading.granularity !== "day") return items;
  const date = toIsoDate(from);
  return [
    { id: date, title: formatChipDate(date), date },
    ...items.filter(item => item.id !== date),
  ];
}

export function toIsoDate(date: Date): string {
  const month = String(date.getMonth() + 1).padStart(2, "0");
  const day = String(date.getDate()).padStart(2, "0");
  return `${date.getFullYear()}-${month}-${day}`;
}

export function parseIsoDate(iso: string): Date | null {
  const match = ISO_DATE.exec(iso);
  if (!match) return null;
  const [year, month, day] = [match[1], match[2], match[3]].map(Number);
  const date = new Date(year, month - 1, day);
  const roundTrips =
    date.getFullYear() === year &&
    date.getMonth() === month - 1 &&
    date.getDate() === day;
  return roundTrips ? date : null;
}

export function resolveRelativeDate(
  choice: Exclude<DateChoice, "pick">,
  now: Date,
): string {
  const offset = { today: 0, tomorrow: 1, yesterday: -1 }[choice];
  return toIsoDate(
    new Date(now.getFullYear(), now.getMonth(), now.getDate() + offset),
  );
}

export function formatChipDate(iso: string): string {
  const date = parseIsoDate(iso);
  if (!date) return partialDateLabel(iso) ?? iso;
  return formatDate(date, { year: "always" });
}

export function formatChipDisplayDate(iso: string): string {
  return (
    (partialDateLabel(iso) ?? formatDate(iso, { year: "unlessCurrent" })) || iso
  );
}

export function formatRelativeChipDate(iso: string, now = new Date()): string {
  const date = parseIsoDate(iso);
  if (!date) return partialDateLabel(iso) ?? iso;
  for (const [offset, label] of [
    [-1, "yesterday"],
    [0, "today"],
    [1, "tomorrow"],
  ] as const) {
    if (
      iso ===
      toIsoDate(
        new Date(now.getFullYear(), now.getMonth(), now.getDate() + offset),
      )
    )
      return label;
  }
  return formatDate(date, { year: "unlessCurrent", now });
}
