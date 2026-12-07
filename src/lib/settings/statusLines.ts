import { previewBuildLabel } from "../buildLabel";
import type { PrivacySettings } from "../commands/privacy";
import { formatDate } from "../utils/formatDate";
import { MEMORY_LAYOUTS, type MemoryLayout } from "../utils/memoryLayout";
import type { PlaceId } from "./places";

export interface StatusLine {
  text: string;
  attention: boolean;
}

export interface StatusLineInput {
  analysisOff?: boolean;
  modelFilesNeeded: number;
  modelsLoaded: boolean;
  modelsDownloading: boolean;
  syncConflicts: number;
  syncHeadline: string;
  trashCount: number;
  lastBackupAt: number | null;
  update: string | null;
  currentVersion: string | null;
  privacy: PrivacySettings;
  layout?: MemoryLayout;
  noteScene?: boolean;
  counterScenes?: boolean;
  now: number;
}

function plural(count: number, one: string, many: string): string {
  return count === 1 ? one : many;
}

function analysisLine(input: StatusLineInput): StatusLine {
  if (input.analysisOff) {
    return { text: "Analysis is off in dev builds.", attention: false };
  }
  const { modelFilesNeeded: needed } = input;
  if (input.modelsDownloading) {
    return { text: "Downloading models", attention: false };
  }
  if (needed > 0) {
    return {
      text: `${needed} model ${plural(needed, "file", "files")} needed`,
      attention: false,
    };
  }
  return { text: input.modelsLoaded ? "Models ready" : "", attention: false };
}

function devicesLine(input: StatusLineInput): StatusLine {
  const count = input.syncConflicts;
  if (count > 0) {
    return {
      text: `${count} ${plural(count, "conflict needs", "conflicts need")} your choice`,
      attention: true,
    };
  }
  return { text: input.syncHeadline, attention: false };
}

function trashLine(input: StatusLineInput): StatusLine {
  const count = input.trashCount;
  return {
    text:
      count === 0 ? "Empty" : `${count} ${plural(count, "memory", "memories")}`,
    attention: false,
  };
}

function privacyLine(input: StatusLineInput): StatusLine {
  const { photo_location: location, strip_all_metadata: stripAll } =
    input.privacy;
  const text = stripAll
    ? "Removes all metadata"
    : location === "keep"
      ? "Keeps photo locations"
      : location === "remove"
        ? "Removes photo locations"
        : "Asks about photo locations";
  return { text, attention: false };
}

export function formatBackupDate(timestamp: number, now: number): string {
  return formatDate(timestamp, { year: "unlessCurrent", now: new Date(now) });
}

function backupLine(input: StatusLineInput): StatusLine {
  const { lastBackupAt } = input;
  return {
    text:
      lastBackupAt === null
        ? "No backup yet"
        : `Backed up ${formatBackupDate(lastBackupAt, input.now)}`,
    attention: false,
  };
}

function aboutLine(input: StatusLineInput): StatusLine {
  if (input.update !== null)
    return { text: "Update available", attention: true };
  return {
    text:
      previewBuildLabel() ||
      (input.currentVersion ? `Version ${input.currentVersion}` : ""),
    attention: false,
  };
}

function displayLine(input: StatusLineInput): StatusLine {
  const layout =
    MEMORY_LAYOUTS.find(option => option.id === input.layout)?.label ??
    "Normal";
  const notesOff = input.noteScene === false;
  const countersOff = input.counterScenes === false;
  const scenes =
    notesOff && countersOff
      ? " · Scenes off"
      : notesOff
        ? " · Note scene off"
        : countersOff
          ? " · Counter scenes still"
          : "";
  return { text: `${layout} layout${scenes}`, attention: false };
}

export function statusLines(
  input: StatusLineInput,
): Record<PlaceId, StatusLine> {
  return {
    writing: { text: "Type, spacing and width", attention: false },
    display: displayLine(input),
    analysis: analysisLine(input),
    privacy: privacyLine(input),
    devices: devicesLine(input),
    backup: backupLine(input),
    trash: trashLine(input),
    about: aboutLine(input),
  };
}
