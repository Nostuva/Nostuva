import { formatDateTime } from "../utils/formatDateTime";
import type {
  ConflictBranch,
  ConflictChoice,
  ConflictContentSummary,
  ConflictEntry,
} from "$lib/commands/conflicts";
import type { ProtectedSessionSummary } from "$lib/types";

export const THIS_DEVICE_LABEL = "This device";
export const ANOTHER_DEVICE_LABEL = "Another device";
export const LOCKED_SPACE_LABEL = "Protected space";

export const STALE_NOTICE =
  "This memory changed while you were choosing, so nothing was applied. Here is the latest. Both versions are still kept.";
export const RELOCKED_NOTICE =
  "A protected space locked again. Enter its password to keep going.";
export const RESOLVED_ELSEWHERE_NOTICE =
  "That conflict was already settled on another device, so nothing is left to choose.";

export type OpenEntry = ConflictEntry & {
  conflictId: string;
  mine: ConflictBranch;
  theirs: ConflictBranch;
};

export interface ChoiceOption {
  choice: ConflictChoice;
  label: string;
  consequence: string;
}

export interface LockedGroup {
  spaceId: string;
  count: number;
}

export interface ConflictLists {
  open: OpenEntry[];
  locked: LockedGroup[];
}

export function isOpenEntry(entry: ConflictEntry): entry is OpenEntry {
  return !entry.locked && entry.mine !== null && entry.theirs !== null;
}

export function splitConflicts(entries: ConflictEntry[]): ConflictLists {
  const open: OpenEntry[] = [];
  const lockedCounts = new Map<string, number>();
  for (const entry of entries) {
    if (isOpenEntry(entry)) {
      open.push(entry);
    } else if (entry.locked && entry.spaceId) {
      lockedCounts.set(
        entry.spaceId,
        (lockedCounts.get(entry.spaceId) ?? 0) + 1,
      );
    }
  }
  const locked = [...lockedCounts].map(([spaceId, count]) => ({
    spaceId,
    count,
  }));
  return { open, locked };
}

export function lockedGroupLabel(index: number, total: number): string {
  return total > 1 ? `${LOCKED_SPACE_LABEL} ${index + 1}` : LOCKED_SPACE_LABEL;
}

export function lockedCountLabel(count: number): string {
  return count === 1
    ? "1 conflict is waiting inside"
    : `${count} conflicts are waiting inside`;
}

export function deviceReference(label: string): string {
  if (label === THIS_DEVICE_LABEL) return "this device";
  if (label === ANOTHER_DEVICE_LABEL) return "another device";
  return label;
}

export function isMemoryConflict(entry: ConflictEntry): boolean {
  return entry.resourceKind === null || entry.resourceKind === "memory";
}

export function resourceLabel(entry: ConflictEntry): string {
  switch (entry.resourceKind) {
    case "space":
      return "Space details";
    case "tag":
      return "Tag details";
    default:
      return "Memory";
  }
}

export function conflictHeadline(entry: OpenEntry): string {
  const theirs = deviceReference(entry.theirs.device);
  switch (entry.kind) {
    case "local_deleted":
      return `Deleted here, edited on ${theirs}`;
    case "remote_deleted":
      return `Edited here, deleted on ${theirs}`;
    case "both_deleted":
      return "Deleted on both devices";
    default:
      return `Edited here and on ${theirs}`;
  }
}

export function choiceOptions(entry: OpenEntry): ChoiceOption[] {
  const theirs = deviceReference(entry.theirs.device);
  const noun = isMemoryConflict(entry)
    ? "memory"
    : resourceLabel(entry).toLowerCase();
  const options = memoryChoiceOptions(entry, theirs, noun);
  return isMemoryConflict(entry)
    ? options
    : options.filter(option => option.choice !== "keep_both");
}

function memoryChoiceOptions(
  entry: OpenEntry,
  theirs: string,
  noun: string,
): ChoiceOption[] {
  switch (entry.kind) {
    case "local_deleted":
      return [
        {
          choice: "keep_mine",
          label: "Keep mine",
          consequence: `The ${noun} stays deleted. The edit from ${theirs} is not kept.`,
        },
        {
          choice: "keep_theirs",
          label: "Keep theirs",
          consequence: `The ${noun} comes back with the edit from ${theirs}.`,
        },
        {
          choice: "keep_both",
          label: "Keep both",
          consequence: `The original stays deleted. The edit from ${theirs} is saved as a new memory.`,
        },
      ];
    case "remote_deleted":
      return [
        {
          choice: "keep_mine",
          label: "Keep mine",
          consequence: `Your edit stays, and the ${noun} comes back on ${theirs}.`,
        },
        {
          choice: "keep_theirs",
          label: "Keep theirs",
          consequence: `The ${noun} is deleted here too.`,
        },
        {
          choice: "keep_both",
          label: "Keep both",
          consequence: `Same as keep mine. A deleted ${noun} has nothing to copy.`,
        },
      ];
    case "both_deleted":
      return [
        {
          choice: "keep_mine",
          label: "Keep it deleted",
          consequence: `Both devices deleted this ${noun}. Settling it records that.`,
        },
      ];
    default:
      return [
        {
          choice: "keep_mine",
          label: "Keep mine",
          consequence: `This device's version stays. The changes from ${theirs} are not kept.`,
        },
        {
          choice: "keep_theirs",
          label: "Keep theirs",
          consequence: `The version from ${theirs} replaces this device's version.`,
        },
        {
          choice: "keep_both",
          label: "Keep both",
          consequence: `This device's version stays. The version from ${theirs} is saved as a new memory.`,
        },
      ];
  }
}

export function branchDeviceLine(branch: ConflictBranch): string {
  return branch.deleted
    ? `Deleted on ${deviceReference(branch.device)}`
    : `Edited on ${deviceReference(branch.device)}`;
}

export function deletionNote(branch: ConflictBranch): string {
  const who = deviceReference(branch.device);
  return `${who.charAt(0).toUpperCase()}${who.slice(1)} deleted this memory. Choosing this side keeps it deleted.`;
}

function toMilliseconds(timestamp: number): number {
  return timestamp < 100_000_000_000 ? timestamp * 1000 : timestamp;
}

export function formatChangeTime(timestamp: number, now: number): string {
  const when = toMilliseconds(timestamp);
  const minutes = Math.floor((now - when) / 60_000);
  const clock = formatDateTime(when, {
    year: "unlessCurrent",
    now: new Date(now),
  });
  if (minutes < 1) return `Just now, ${clock}`;
  if (minutes < 60) return `${minutes} min ago, ${clock}`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${hours} h ago, ${clock}`;
  return clock;
}

export function exactChangeTime(timestamp: number): string {
  return new Date(toMilliseconds(timestamp)).toISOString();
}

export function localChangeTime(timestamp: number): string {
  return formatDateTime(toMilliseconds(timestamp), { year: "always" });
}

function plural(count: number, one: string, many: string): string {
  return `${count} ${count === 1 ? one : many}`;
}

export function summaryFacts(summary: ConflictContentSummary): string[] {
  const facts: string[] = [];
  if (summary.tasksTotal > 0) {
    facts.push(
      `${summary.tasksDone} of ${plural(summary.tasksTotal, "task", "tasks")} done`,
    );
  }
  if (summary.counterTotal !== null) {
    facts.push(`Counter at ${summary.counterTotal}`);
  }
  if (summary.attachments > 0) {
    facts.push(plural(summary.attachments, "attachment", "attachments"));
  }
  if (summary.tags > 0) {
    facts.push(plural(summary.tags, "tag", "tags"));
  }
  return facts;
}

export function missingFilesNote(missingFiles: number): string | null {
  if (missingFiles <= 0) return null;
  return `${plural(missingFiles, "file is", "files are")} not on this device yet. Wait for sync to finish before choosing this side.`;
}

export function summaryTitle(
  summary: ConflictContentSummary | null,
  fallback: string,
): string {
  return summary?.title?.trim() || fallback;
}

export function resolvedNotice(
  choice: ConflictChoice,
  deletedMemory: boolean,
  hasCopy: boolean,
): string {
  if (choice === "keep_both" && hasCopy) {
    return "Kept both. The other version is saved as a new memory.";
  }
  if (deletedMemory) return "Settled. The memory stays deleted.";
  if (choice === "keep_theirs") return "Kept theirs. Your devices now agree.";
  return "Kept mine. Your devices now agree.";
}

export function protectedSpaceName(
  session: Pick<ProtectedSessionSummary, "name" | "slug"> | undefined,
): string {
  return session?.name?.trim() || LOCKED_SPACE_LABEL;
}

export function conflictCountLabel(count: number): string {
  return count === 1
    ? "1 conflict needs your choice"
    : `${count} conflicts need your choice`;
}
