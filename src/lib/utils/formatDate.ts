const MONTHS = [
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

const DATE_ONLY = /^(\d{4})-(\d{2})-(\d{2})$/;

export interface FormatDateOptions {
  year: "always" | "unlessCurrent";
  now?: Date;
}

function dateOnly(year: number, month: number, day: number): Date {
  const date = new Date(year, month - 1, day);
  date.setFullYear(year);
  const roundTrips =
    date.getFullYear() === year &&
    date.getMonth() === month - 1 &&
    date.getDate() === day;
  return roundTrips ? date : new Date(NaN);
}

function toDate(value: Date | string | number): Date {
  if (typeof value === "string") {
    const match = DATE_ONLY.exec(value);
    if (match) return dateOnly(+match[1], +match[2], +match[3]);
  }
  return new Date(value);
}

export function formatDate(
  value: Date | string | number,
  options: FormatDateOptions,
): string {
  const date = toDate(value);
  if (Number.isNaN(date.getTime())) return "";
  const dayAndMonth = `${date.getDate()} ${MONTHS[date.getMonth()]}`;
  const currentYear = (options.now ?? new Date()).getFullYear();
  const showYear =
    options.year === "always" || date.getFullYear() !== currentYear;
  return showYear ? `${dayAndMonth} ${date.getFullYear()}` : dayAndMonth;
}
