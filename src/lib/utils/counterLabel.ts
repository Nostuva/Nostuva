export type DaysDirection = "since" | "until";

export function daysLabel(direction: DaysDirection, count: number): string {
  return `${count === 1 ? "Day" : "Days"} ${direction}`;
}
