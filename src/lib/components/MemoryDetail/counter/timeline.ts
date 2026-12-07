import { formatDate } from "../../../utils/formatDate";

export type CellState = "past" | "present" | "future";
export type DayZone = "before-start" | "in-range" | "after-target";
export type TimelineUnit = "days" | "months";

export interface DayCell {
  kind: "day";
  key: string;
  day: number;
  label: string;
  fullLabel: string;
  state: CellState;
  zone: DayZone;
  isStart: boolean;
  isTarget: boolean;
  isMonthStart: boolean;
}

export interface DayPad {
  kind: "pad";
  key: string;
}

export interface MonthCell {
  kind: "month";
  key: string;
  month: number;
  label: string;
  fullLabel: string;
  state: CellState;
  isStart: boolean;
  isTarget: boolean;
}

export interface YearPill {
  kind: "year";
  key: string;
  year: number;
  state: CellState;
}

export type TimelineEntry = DayCell | DayPad | MonthCell | YearPill;

export interface TimelineRange {
  today: string;
  start: string;
  target: string;
  halfCells: number;
  since?: boolean;
}

export const DAY_UNIT_MAX_DAYS_LEFT = 60;
export const SNAP_RADIUS_IN_CELLS = 1.5;
export const MAX_PAST_DAY_CELLS = 400;
export const MARGIN_DAYS = 30;

const MS_PER_DAY = 86_400_000;

export function timelineUnit(daysLeft: number): TimelineUnit {
  return daysLeft <= DAY_UNIT_MAX_DAYS_LEFT ? "days" : "months";
}

export function halfCellsFor(viewportWidth: number, cellWidth: number): number {
  return Math.max(1, Math.ceil((viewportWidth - cellWidth) / 2 / cellWidth));
}

function dayNumber(iso: string): number {
  const [year, month, day] = iso.split("-").map(Number);
  return Math.round(Date.UTC(year, month - 1, day) / MS_PER_DAY);
}

function dayDate(number: number): Date {
  const utc = new Date(number * MS_PER_DAY);
  return new Date(
    utc.getUTCFullYear(),
    utc.getUTCMonth(),
    utc.getUTCDate(),
    12,
  );
}

function shortMonth(date: Date): string {
  const [, month] = formatDate(date, {
    year: "unlessCurrent",
    now: date,
  }).split(" ");
  return month.toUpperCase();
}

function stateOf(value: number, current: number): CellState {
  if (value === current) return "present";
  return value < current ? "past" : "future";
}

function monthIndexOf(iso: string): number {
  const [year, month] = iso.split("-").map(Number);
  return year * 12 + (month - 1);
}

function monthDate(index: number): Date {
  return new Date(Math.floor(index / 12), ((index % 12) + 12) % 12, 1, 12);
}

export function dayZone(day: number, start: number, target: number): DayZone {
  if (day < start) return "before-start";
  if (day > target) return "after-target";
  return "in-range";
}

export function daySpan(range: TimelineRange): { first: number; last: number } {
  const today = dayNumber(range.today);
  const oldest = Math.max(dayNumber(range.start), today - MAX_PAST_DAY_CELLS);
  return {
    first: Math.min(oldest - MARGIN_DAYS, today),
    last: range.since
      ? today
      : Math.max(dayNumber(range.target) + MARGIN_DAYS, today),
  };
}

function padKeys(prefix: string, count: number): DayPad[] {
  return Array.from({ length: Math.max(0, count) }, (_, index) => ({
    kind: "pad",
    key: `${prefix}-${index}`,
  }));
}

export function buildDayEntries(range: TimelineRange): TimelineEntry[] {
  const today = dayNumber(range.today);
  const start = dayNumber(range.start);
  const target = dayNumber(range.target);
  const { first, last } = daySpan(range);

  const cells: DayCell[] = [];
  for (let number = first; number <= last; number++) {
    const date = dayDate(number);
    const isTarget = !range.since && number === target;
    const isMonthStart = date.getDate() === 1;
    const monthName = shortMonth(date);
    const weekdayName = date
      .toLocaleDateString(undefined, { weekday: "short" })
      .toUpperCase();
    cells.push({
      kind: "day",
      key: String(number),
      day: date.getDate(),
      label: isTarget || isMonthStart ? monthName : weekdayName,
      fullLabel: date.toLocaleDateString(undefined, {
        weekday: "long",
        year: "numeric",
        month: "long",
        day: "numeric",
      }),
      state: stateOf(number, today),
      zone: dayZone(number, start, target),
      isStart: number === start,
      isTarget,
      isMonthStart,
    });
  }
  return [
    ...padKeys("lead", range.halfCells - (today - first)),
    ...cells,
    ...padKeys("trail", range.since ? 1 : range.halfCells - (last - today)),
  ];
}

export function buildMonthEntries(range: TimelineRange): TimelineEntry[] {
  const today = monthIndexOf(range.today);
  const target = monthIndexOf(range.target);
  const first = Math.min(today - range.halfCells, monthIndexOf(range.start));
  const last = range.since ? today : Math.max(target, today) + range.halfCells;
  const currentYear = Math.floor(today / 12);

  const entries: TimelineEntry[] = [];
  for (let index = first; index <= last; index++) {
    const date = monthDate(index);
    const month = date.getMonth();
    if (month === 0 && index !== first) {
      const year = date.getFullYear();
      entries.push({
        kind: "year",
        key: `year-${year}`,
        year,
        state: year <= currentYear ? "past" : "future",
      });
    }
    entries.push({
      kind: "month",
      key: `month-${index}`,
      month,
      label: shortMonth(date),
      fullLabel: date.toLocaleDateString(undefined, {
        month: "long",
        year: "numeric",
      }),
      state: stateOf(index, today),
      isStart: index === monthIndexOf(range.start),
      isTarget: !range.since && index === target,
    });
  }
  return entries;
}

export function shouldSnapToToday(
  todayCenter: number,
  viewportCenter: number,
  cellWidth: number,
): boolean {
  const distance = Math.abs(todayCenter - viewportCenter);
  return distance >= 0.5 && distance <= SNAP_RADIUS_IN_CELLS * cellWidth;
}

export interface ScrollExtent {
  scrollWidth: number;
  clientWidth: number;
}

function maxScroll({ scrollWidth, clientWidth }: ScrollExtent): number {
  return Math.max(0, scrollWidth - clientWidth);
}

export function centeredScroll(
  cellCenter: number,
  extent: ScrollExtent,
): number {
  return Math.min(
    maxScroll(extent),
    Math.max(0, cellCenter - extent.clientWidth / 2),
  );
}
