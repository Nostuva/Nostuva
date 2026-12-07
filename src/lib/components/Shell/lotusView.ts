import type { ActivityWork } from "$lib/activity/model";
import type { StatusNeed } from "$lib/settings/needs";

export interface LotusInput {
  working: boolean;
  work: Pick<ActivityWork, "label" | "progress">[];
  chipNeeds: StatusNeed[];
  unseenErrors: number;
}

export interface LotusChip {
  need: StatusNeed;
  label: string;
  extra: number;
}

export interface LotusView {
  ember: boolean;
  working: boolean;
  progress: number | null;
  dot: boolean;
  chip: LotusChip | null;
  description: string;
}

function meanProgress(work: LotusInput["work"]): number | null {
  const known = work
    .map(job => job.progress)
    .filter((progress): progress is number => progress !== null);
  if (known.length === 0) return null;
  const mean =
    known.reduce((sum, progress) => sum + progress, 0) / known.length;
  return Math.min(1, Math.max(0, mean));
}

function describe(input: LotusInput, chip: LotusChip | null): string {
  const parts: string[] = [];
  if (chip) parts.push(chip.need.sentence);
  if (input.working) parts.push(input.work[0]?.label ?? "Working");
  if (input.unseenErrors > 0)
    parts.push(
      `${input.unseenErrors} ${input.unseenErrors === 1 ? "error" : "errors"} not seen yet`,
    );
  return parts.join(". ");
}

export function lotusView(input: LotusInput): LotusView {
  const lead = input.chipNeeds[0];
  const chip: LotusChip | null = lead
    ? { need: lead, label: lead.short, extra: input.chipNeeds.length - 1 }
    : null;
  return {
    ember: chip !== null,
    working: input.working,
    progress: input.working ? meanProgress(input.work) : null,
    dot: input.unseenErrors > 0,
    chip,
    description: describe(input, chip),
  };
}
