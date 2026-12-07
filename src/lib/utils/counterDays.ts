import { formatDate } from "./formatDate";

export const TAPS_PER_LOTUS = 5;
export const LOTUSES_PER_EMBER = 5;
export const EMBERS_PER_CRIMSON = 4;
export const TAPS_PER_EMBER = TAPS_PER_LOTUS * LOTUSES_PER_EMBER;
export const TAPS_PER_CRIMSON = TAPS_PER_EMBER * EMBERS_PER_CRIMSON;
export const HIGH_ACTIVITY_TAPS = TAPS_PER_LOTUS;
export const LOTUS_ROW_SLOTS = 7;
export const DENSE_ROW_SLOTS = 10;
export const LOTUS_ROWS = 2;

export type LotusTier = 1 | 2 | 3;
export type TallyIcon = "crimson" | "ember" | "lotus" | "dot";

export interface TapBreakdown {
  crimson: number;
  ember: number;
  lotus: number;
  taps: number;
}

export interface TallyLayout {
  icons: TallyIcon[];
  hiddenTaps: number;
}

export const TIER_ICON: Record<LotusTier, TallyIcon> = {
  1: "lotus",
  2: "ember",
  3: "crimson",
};

export function tapBreakdown(taps: number): TapBreakdown {
  const whole = Math.max(0, Math.floor(taps));
  const crimson = Math.floor(whole / TAPS_PER_CRIMSON);
  const afterCrimson = whole - crimson * TAPS_PER_CRIMSON;
  const ember = Math.floor(afterCrimson / TAPS_PER_EMBER);
  const afterEmber = afterCrimson - ember * TAPS_PER_EMBER;
  const lotus = Math.floor(afterEmber / TAPS_PER_LOTUS);
  return { crimson, ember, lotus, taps: afterEmber - lotus * TAPS_PER_LOTUS };
}

export function tallyLabel(total: number, when: string): string {
  const parts = tapBreakdown(total);
  const named: string[] = [];
  if (parts.crimson > 0) named.push(`${parts.crimson} crimson`);
  if (parts.ember > 0) named.push(`${parts.ember} ember`);
  if (parts.lotus > 0) {
    named.push(`${parts.lotus} ${parts.lotus === 1 ? "lotus" : "lotuses"}`);
  }
  if (parts.taps > 0) {
    named.push(`${parts.taps} ${parts.taps === 1 ? "tap" : "taps"}`);
  }
  return `${total} ${when}: ${named.join(", ")}`;
}

const ICON_TAPS: Record<TallyIcon, number> = {
  crimson: TAPS_PER_CRIMSON,
  ember: TAPS_PER_EMBER,
  lotus: TAPS_PER_LOTUS,
  dot: 1,
};

export function tallyLayout(
  taps: number,
  maxSlots = DENSE_ROW_SLOTS * LOTUS_ROWS,
): TallyLayout {
  const parts = tapBreakdown(taps);
  const all: TallyIcon[] = [
    ...Array.from({ length: parts.crimson }, () => "crimson" as const),
    ...Array.from({ length: parts.ember }, () => "ember" as const),
    ...Array.from({ length: parts.lotus }, () => "lotus" as const),
    ...Array.from({ length: parts.taps }, () => "dot" as const),
  ];
  if (all.length <= maxSlots) return { icons: all, hiddenTaps: 0 };

  const icons = all.slice(0, maxSlots - 1);
  const shownTaps = icons.reduce((sum, icon) => sum + ICON_TAPS[icon], 0);
  return { icons, hiddenTaps: Math.max(0, Math.floor(taps)) - shownTaps };
}

export function parseIso(iso: string): Date {
  return new Date(`${iso}T12:00:00`);
}

export function toIso(date: Date): string {
  const y = date.getFullYear();
  const m = String(date.getMonth() + 1).padStart(2, "0");
  const d = String(date.getDate()).padStart(2, "0");
  return `${y}-${m}-${d}`;
}

export function addDaysIso(iso: string, days: number): string {
  const date = parseIso(iso);
  date.setDate(date.getDate() + days);
  return toIso(date);
}

export function lastDaysEnding(todayIso: string, length: number): string[] {
  return Array.from({ length }, (_, i) =>
    addDaysIso(todayIso, i - (length - 1)),
  );
}

export interface MonthCell {
  iso: string;
  day: number;
}

export function monthCells(
  year: number,
  month: number,
): Array<MonthCell | null> {
  const leading = (new Date(year, month, 1).getDay() + 6) % 7;
  const length = new Date(year, month + 1, 0).getDate();
  const cells: Array<MonthCell | null> = Array.from(
    { length: leading },
    () => null,
  );
  for (let day = 1; day <= length; day++) {
    cells.push({ iso: toIso(new Date(year, month, day, 12)), day });
  }
  return cells;
}

export function shiftMonth(
  year: number,
  month: number,
  by: number,
): { year: number; month: number } {
  const shifted = new Date(year, month + by, 1);
  return { year: shifted.getFullYear(), month: shifted.getMonth() };
}

export function addMonthsIso(iso: string, months: number): string {
  const date = parseIso(iso);
  const day = date.getDate();
  date.setDate(1);
  date.setMonth(date.getMonth() + months);
  const lastDay = new Date(
    date.getFullYear(),
    date.getMonth() + 1,
    0,
  ).getDate();
  date.setDate(Math.min(day, lastDay));
  return toIso(date);
}

export function monthIndex(iso: string): number {
  const date = parseIso(iso);
  return date.getFullYear() * 12 + date.getMonth();
}

export function formatDay(iso: string, todayIso: string): string {
  if (iso === todayIso) return "Today";
  return formatDate(parseIso(iso), { year: "always" });
}
