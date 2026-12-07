import { addDaysIso, addMonthsIso, parseIso } from "../../utils/counterDays";

export const MONTH_ABBREVIATIONS = [
  "Jan",
  "Feb",
  "Mar",
  "Apr",
  "May",
  "Jun",
  "Jul",
  "Aug",
  "Sep",
  "Oct",
  "Nov",
  "Dec",
] as const;

export const WEEKDAY_NAMES = [
  "Sunday",
  "Monday",
  "Tuesday",
  "Wednesday",
  "Thursday",
  "Friday",
  "Saturday",
] as const;

export interface DateFormatOptions {
  year: "always" | "unlessCurrent";
}

export type DateFormatter = (
  value: Date | string | number,
  options: DateFormatOptions,
) => string;

export interface MenuChoice {
  text: string;
  label: string;
  hint?: string;
  open: boolean;
}

export interface MenuSection {
  id: "years" | "months" | "words";
  columns: number;
  choices: MenuChoice[];
}

export type DateMenu =
  | { level: "start"; years: MenuChoice[]; words: MenuChoice[] }
  | { level: "year"; years: MenuChoice[] }
  | { level: "month"; year: number; whole: MenuChoice; months: MenuChoice[] }
  | {
      level: "day";
      year: number;
      month: number;
      whole: MenuChoice;
      anchor: string;
      picked: string | null;
      dayTyped: boolean;
      accepts: (iso: string) => boolean;
    }
  | { level: "word"; words: MenuChoice[] }
  | { level: "hint"; message: string }
  | { level: "none" };

export interface MenuCursor {
  section: number;
  index: number;
}

const WORDS = [
  "today",
  "yesterday",
  "this-week",
  "this-month",
  "this-year",
  "last-week",
  "last-month",
  "last-year",
] as const;

const MIN_YEAR = 1000;
const MAX_YEAR = 9999;
const START_YEARS = 8;
const PREFIX_YEARS = 12;
const YEARS_BEFORE_TODAY = 125;
const YEARS_AFTER_TODAY = 25;
const DAY_FIRST_EXAMPLE = "15-03-2022";
const LEAP_YEAR = 2000;
const GRID_COLUMNS = 4;

function pad(value: number): string {
  return String(value).padStart(2, "0");
}

function daysIn(year: number, month: number): number {
  return new Date(year, month, 0).getDate();
}

function toDate(value: Date | string | number): Date {
  if (value instanceof Date) return value;
  if (typeof value === "string" && /^\d{4}-\d{2}-\d{2}$/.test(value)) {
    return parseIso(value);
  }
  return new Date(value);
}

export function plainDateFormatter(currentYear: number): DateFormatter {
  return (value, options) => {
    const date = toDate(value);
    const day = `${date.getDate()} ${MONTH_ABBREVIATIONS[date.getMonth()]}`;
    const year = date.getFullYear();
    if (options.year === "unlessCurrent" && year === currentYear) return day;
    return `${day} ${year}`;
  };
}

export function weekdayName(iso: string): string {
  return WEEKDAY_NAMES[parseIso(iso).getDay()];
}

export function monthYearLabel(year: number, month: number): string {
  return `${MONTH_ABBREVIATIONS[month - 1]} ${year}`;
}

function wordText(word: string): string {
  return word.replaceAll("-", " ");
}

function startOfWeek(iso: string): string {
  return addDaysIso(iso, -((parseIso(iso).getDay() + 6) % 7));
}

function monthStart(iso: string): string {
  return `${iso.slice(0, 7)}-01`;
}

function rangeHint(
  fromIso: string,
  lastIso: string,
  format: DateFormatter,
): string {
  const from = parseIso(fromIso);
  const last = parseIso(lastIso);
  const sameMonth =
    from.getFullYear() === last.getFullYear() &&
    from.getMonth() === last.getMonth();
  if (!sameMonth) {
    return `${format(from, { year: "unlessCurrent" })} – ${format(last, { year: "unlessCurrent" })}`;
  }
  const closing = format(last, { year: "unlessCurrent" });
  return `${from.getDate()}–${closing}`;
}

function wordHint(
  word: string,
  todayIso: string,
  format: DateFormatter,
): string {
  const today = parseIso(todayIso);
  const year = today.getFullYear();
  const monthIso = monthStart(todayIso);
  switch (word) {
    case "today":
      return format(todayIso, { year: "unlessCurrent" });
    case "yesterday":
      return format(addDaysIso(todayIso, -1), { year: "unlessCurrent" });
    case "this-week":
      return rangeHint(
        startOfWeek(todayIso),
        addDaysIso(startOfWeek(todayIso), 6),
        format,
      );
    case "last-week": {
      const start = addDaysIso(startOfWeek(todayIso), -7);
      return rangeHint(start, addDaysIso(start, 6), format);
    }
    case "this-month":
      return monthYearLabel(year, today.getMonth() + 1);
    case "last-month": {
      const last = parseIso(addMonthsIso(monthIso, -1));
      return monthYearLabel(last.getFullYear(), last.getMonth() + 1);
    }
    case "this-year":
      return String(year);
    default:
      return String(year - 1);
  }
}

function wordChoices(
  prefix: string,
  todayIso: string,
  format: DateFormatter,
): MenuChoice[] {
  return WORDS.filter(word => word.startsWith(prefix)).map(word => ({
    text: word,
    label: wordText(word),
    hint: wordHint(word, todayIso, format),
    open: true,
  }));
}

type YearText = (year: number) => string;

function yearChoice(year: number, textFor: YearText = String): MenuChoice {
  return { text: textFor(year), label: String(year), open: true };
}

function startYears(
  currentYear: number,
  textFor: YearText = String,
  fits: (year: number) => boolean = () => true,
): MenuChoice[] {
  return Array.from({ length: START_YEARS }, (_, i) => currentYear - i)
    .filter(fits)
    .map(year => yearChoice(year, textFor));
}

function prefixYears(
  prefix: string,
  currentYear: number,
  textFor: YearText = String,
  fits: (year: number) => boolean = () => true,
): MenuChoice[] {
  const matching: number[] = [];
  const first = Math.max(MIN_YEAR, currentYear - YEARS_BEFORE_TODAY);
  const last = Math.min(MAX_YEAR, currentYear + YEARS_AFTER_TODAY);
  for (let year = first; year <= last; year++) {
    if (String(year).startsWith(prefix) && fits(year)) matching.push(year);
  }
  return matching
    .sort((a, b) => Math.abs(a - currentYear) - Math.abs(b - currentYear))
    .slice(0, PREFIX_YEARS)
    .sort((a, b) => b - a)
    .map(year => yearChoice(year, textFor));
}

export function adjacentMonthText(
  year: number,
  month: number,
  step: -1 | 1,
): string | null {
  const target = year * 12 + (month - 1) + step;
  const targetYear = Math.floor(target / 12);
  if (targetYear < MIN_YEAR || targetYear > MAX_YEAR) return null;
  return `${targetYear}-${pad((target % 12) + 1)}`;
}

type Unit = { done: number } | { open: number[] } | null;

function typedUnit(text: string, max: number): Unit {
  if (text.length === 0) {
    return { open: Array.from({ length: max }, (_, i) => i + 1) };
  }
  if (text.length > 2) return null;
  const value = Number(text);
  if (text.length === 2)
    return value >= 1 && value <= max ? { done: value } : null;
  if (value === 0) return { open: Array.from({ length: 9 }, (_, i) => i + 1) };
  const candidates = [value];
  for (let next = 0; next <= 9; next++) {
    if (value * 10 + next <= max) candidates.push(value * 10 + next);
  }
  return candidates.length === 1 ? { done: value } : { open: candidates };
}

function wholeUnit(text: string, max: number): number | null {
  if (text.length === 0 || text.length > 2) return null;
  const value = Number(text);
  return value >= 1 && value <= max ? value : null;
}

function monthChoices(year: number, open: number[]): MenuChoice[] {
  return MONTH_ABBREVIATIONS.map((name, i) => ({
    text: `${year}-${pad(i + 1)}`,
    label: name,
    open: open.includes(i + 1),
  }));
}

function dayMenu(
  year: number,
  month: number,
  dayText: string | null,
): DateMenu {
  const longest = daysIn(year, month);
  const unit = typedUnit(dayText ?? "", longest);
  if (unit === null) return { level: "none" };
  const days = "done" in unit ? [unit.done] : unit.open;
  const prefix = `${year}-${pad(month)}-`;
  const picked = "done" in unit ? `${prefix}${pad(unit.done)}` : null;
  const accepted = new Set(days.map(day => `${prefix}${pad(day)}`));
  return {
    level: "day",
    year,
    month,
    whole: {
      text: `${year}-${pad(month)}`,
      label: monthYearLabel(year, month),
      open: true,
    },
    anchor: picked ?? `${prefix}${pad(days[0])}`,
    picked,
    dayTyped: dayText !== null && dayText !== "",
    accepts: iso => accepted.has(iso),
  };
}

function monthMenu(year: number, monthText: string | null): DateMenu {
  if (monthText === null) {
    return {
      level: "month",
      year,
      whole: yearChoice(year),
      months: monthChoices(year, allMonths()),
    };
  }
  const unit = typedUnit(monthText, 12);
  if (unit === null) return { level: "none" };
  if ("done" in unit) return dayMenu(year, unit.done, null);
  return {
    level: "month",
    year,
    whole: yearChoice(year),
    months: monthChoices(year, unit.open),
  };
}

function allMonths(): number[] {
  return Array.from({ length: 12 }, (_, i) => i + 1);
}

function dayFirstHint(): DateMenu {
  return {
    level: "hint",
    message: `Dates can start with the day, like ${DAY_FIRST_EXAMPLE}`,
  };
}

function yearGrid(years: MenuChoice[]): DateMenu {
  return years.length === 0 ? { level: "none" } : { level: "year", years };
}

function dayMonthFits(day: number, second: string): boolean {
  const months = monthCandidates(second);
  const dayAndMonth = months.some(month => day <= daysIn(LEAP_YEAR, month));
  const monthAndYear = day <= 12 && !second.startsWith("0");
  return dayAndMonth || monthAndYear;
}

function monthCandidates(typed: string): number[] {
  const value = Number(typed);
  if (typed.length === 1 && value === 0) {
    return Array.from({ length: 9 }, (_, i) => i + 1);
  }
  if (typed.length === 1) return [value, 10 + value].filter(m => m <= 12);
  return value >= 1 && value <= 12 ? [value] : [];
}

function dayFirstMenu(text: string, currentYear: number): DateMenu | null {
  const monthYear = /^(\d{1,2})-(\d{3})$/.exec(text);
  if (monthYear) {
    if (wholeUnit(monthYear[1], 12) === null) return { level: "none" };
    return yearGrid(
      prefixYears(monthYear[2], currentYear, year => `${monthYear[1]}-${year}`),
    );
  }
  const dayMonth = /^(\d{1,2})-(\d{0,2})$/.exec(text);
  if (dayMonth) {
    const day = wholeUnit(dayMonth[1], 31);
    if (day === null) return { level: "none" };
    if (dayMonth[2] === "") return dayFirstHint();
    return dayMonthFits(day, dayMonth[2]) ? dayFirstHint() : { level: "none" };
  }
  const full = /^(\d{1,2})-(\d{1,2})-(\d{0,3})$/.exec(text);
  if (!full) return null;
  const [, dayText, monthText, yearText] = full;
  const day = wholeUnit(dayText, 31);
  const month = wholeUnit(monthText, 12);
  if (day === null || month === null || day > daysIn(LEAP_YEAR, month)) {
    return { level: "none" };
  }
  const textFor: YearText = year => `${dayText}-${monthText}-${year}`;
  const fits = (year: number) => day <= daysIn(year, month);
  if (yearText === "") {
    return yearGrid(startYears(currentYear, textFor, fits));
  }
  return yearGrid(prefixYears(yearText, currentYear, textFor, fits));
}

function lonelyDayMenu(text: string): DateMenu {
  const looksLikeDay = text === "0" || wholeUnit(text, 31) !== null;
  return looksLikeDay ? dayFirstHint() : { level: "none" };
}

function dayFirstAsYearFirst(text: string): string | null {
  const full = /^(\d{1,2})-(\d{1,2})-(\d{4})$/.exec(text);
  if (full) {
    const [, day, month, year] = full;
    const monthNumber = wholeUnit(month, 12);
    const dayNumber = wholeUnit(day, 31);
    if (monthNumber === null || dayNumber === null) return null;
    if (dayNumber > daysIn(Number(year), monthNumber)) return null;
    return `${year}-${pad(monthNumber)}-${pad(dayNumber)}`;
  }
  const monthYear = /^(\d{1,2})-(\d{4})$/.exec(text);
  if (monthYear) {
    const monthNumber = wholeUnit(monthYear[1], 12);
    return monthNumber === null ? null : `${monthYear[2]}-${pad(monthNumber)}`;
  }
  return null;
}

export function normalizeTyped(typed: string): string {
  return typed.trim().replace(/^@/, "").toLowerCase().replaceAll(".", "-");
}

export function buildDateMenu(
  typed: string,
  todayIso: string,
  format: DateFormatter = plainDateFormatter(parseIso(todayIso).getFullYear()),
): DateMenu {
  const currentYear = parseIso(todayIso).getFullYear();
  const text = normalizeTyped(typed);
  if (text === "") {
    return {
      level: "start",
      years: startYears(currentYear),
      words: wordChoices("", todayIso, format),
    };
  }
  if (/^[a-z]/.test(text)) return wordMenu(text, todayIso, format);
  if (!/^\d/.test(text)) return { level: "none" };
  const yearFirst = dayFirstAsYearFirst(text);
  if (yearFirst !== null) return digitMenu(yearFirst, currentYear);
  return dayFirstMenu(text, currentYear) ?? digitMenu(text, currentYear);
}

function wordMenu(
  text: string,
  todayIso: string,
  format: DateFormatter,
): DateMenu {
  const prefix = text.replaceAll("_", "-").replace(/[\s-]+/g, "-");
  const words = wordChoices(prefix, todayIso, format);
  return words.length === 0 ? { level: "none" } : { level: "word", words };
}

function digitMenu(text: string, currentYear: number): DateMenu {
  const match = /^(\d{1,4})(?:-(\d{0,2})(?:-(\d{0,2}))?)?$/.exec(text);
  if (!match) return { level: "none" };
  const [, yearText, monthText, dayText] = match;
  if (yearText.length < 4) {
    if (monthText !== undefined) return { level: "none" };
    const years = prefixYears(yearText, currentYear);
    return years.length === 0
      ? lonelyDayMenu(yearText)
      : { level: "year", years };
  }
  const year = Number(yearText);
  if (year < MIN_YEAR || year > MAX_YEAR) return { level: "none" };
  if (dayText === undefined) return monthMenu(year, monthText ?? null);
  const month = wholeUnit(monthText, 12);
  if (month === null) return { level: "none" };
  return dayMenu(year, month, dayText);
}

export function menuSections(menu: DateMenu): MenuSection[] {
  switch (menu.level) {
    case "start":
      return [
        { id: "years", columns: GRID_COLUMNS, choices: menu.years },
        { id: "words", columns: 1, choices: menu.words },
      ];
    case "year":
      return [{ id: "years", columns: GRID_COLUMNS, choices: menu.years }];
    case "month":
      return [{ id: "months", columns: GRID_COLUMNS, choices: menu.months }];
    case "word":
      return [{ id: "words", columns: 1, choices: menu.words }];
    default:
      return [];
  }
}

const MENU_ARROWS = ["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight"];

function openChoice(
  section: MenuSection,
  from: number,
  step: number,
): number | null {
  for (let i = from; i >= 0 && i < section.choices.length; i += step) {
    if (section.choices[i].open) return i;
  }
  return null;
}

function stepInSection(
  section: MenuSection,
  index: number,
  key: string,
): number | null {
  const step =
    key === "ArrowLeft"
      ? -1
      : key === "ArrowRight"
        ? 1
        : key === "ArrowUp"
          ? -section.columns
          : section.columns;
  const target = index + step;
  if (target < 0 || target >= section.choices.length) return null;
  return openChoice(section, target, step);
}

function enterSection(
  sections: MenuSection[],
  section: number,
  fromBelow: boolean,
  column: number,
): MenuCursor | null {
  const entered = sections[section];
  if (!entered) return null;
  const rows = Math.ceil(entered.choices.length / entered.columns);
  const row = fromBelow ? rows - 1 : 0;
  const wanted = Math.min(
    row * entered.columns + Math.min(column, entered.columns - 1),
    entered.choices.length - 1,
  );
  const index = openChoice(entered, wanted, fromBelow ? -1 : 1);
  return index === null ? null : { section, index };
}

export function moveMenuCursor(
  sections: MenuSection[],
  cursor: MenuCursor | null,
  key: string,
): MenuCursor | null {
  if (!MENU_ARROWS.includes(key) || sections.length === 0) return null;
  if (cursor === null) {
    if (key === "ArrowDown") return enterSection(sections, 0, false, 0);
    if (key === "ArrowUp") {
      return enterSection(sections, sections.length - 1, true, 0);
    }
    return null;
  }
  const section = sections[cursor.section];
  const moved = stepInSection(section, cursor.index, key);
  if (moved !== null) return { section: cursor.section, index: moved };
  const vertical = key === "ArrowUp" || key === "ArrowDown";
  if (!vertical) return cursor;
  const next = key === "ArrowDown" ? cursor.section + 1 : cursor.section - 1;
  const column = cursor.index % section.columns;
  return enterSection(sections, next, key === "ArrowUp", column) ?? cursor;
}

export function choiceAt(
  sections: MenuSection[],
  cursor: MenuCursor | null,
): MenuChoice | null {
  if (cursor === null) return null;
  return sections[cursor.section]?.choices[cursor.index] ?? null;
}
