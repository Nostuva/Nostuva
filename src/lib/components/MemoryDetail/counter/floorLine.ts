import { formatDate } from "../../../utils/formatDate";

export const NOTE_MAX_LENGTH = 140;

const MASTER = { w: 2972, h: 1672 };
const PHONE_SCALE = 0.52;
const MAX_GROW = 1.6;

export function floorGrow(width: number, height: number): number {
  const cover = Math.max(width / MASTER.w, height / MASTER.h);
  return Math.min(MAX_GROW, Math.max(1, cover / PHONE_SCALE));
}

export function noteText(text: string | null | undefined): string | null {
  const note = (text ?? "").replace(/\s+/g, " ").trim();
  return note ? note.slice(0, NOTE_MAX_LENGTH) : null;
}

export interface DockDateInput {
  since: boolean;
  startDate: string;
  targetDate: string | null;
  originLine?: string | null;
}

export function dockDateLine(input: DockDateInput): string {
  if (input.originLine) return input.originLine;
  if (input.since) {
    return `Since ${formatDate(input.startDate, { year: "always" })}`;
  }
  return input.targetDate
    ? `Until ${formatDate(input.targetDate, { year: "always" })}`
    : "No date yet";
}
