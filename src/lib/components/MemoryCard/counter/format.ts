const DAY_MS = 86_400_000;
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
];

function parse(iso: string): number {
  return Date.parse(`${iso}T00:00:00Z`);
}

export function addDays(iso: string, days: number): string {
  return new Date(parse(iso) + days * DAY_MS).toISOString().slice(0, 10);
}

export function formatDay(iso: string): string {
  const date = new Date(parse(iso));
  return `${MONTHS[date.getUTCMonth()]} ${date.getUTCDate()}, ${date.getUTCFullYear()}`;
}

export function activityDays(
  activeDates: Set<string>,
  today: string,
  length: number,
): boolean[] {
  return Array.from({ length }, (_, index) =>
    activeDates.has(addDays(today, index - (length - 1))),
  );
}
