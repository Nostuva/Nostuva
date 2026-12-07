import { CONFLICTS_ROUTE } from "../sync/view";
import { placeById, placeHref, type PlaceId } from "./places";

export type NeedId = "conflicts" | "models" | "update";

export interface StatusNeed {
  id: NeedId;
  place: PlaceId;
  href: string;
  opens: string;
  short: string;
  sentence: string;
  action: string;
  chip: boolean;
}

export interface NeedsInput {
  syncConflicts: number;
  modelFilesNeeded: number;
  modelDownloadBytes?: number;
  update: string | null;
  updateIsDownload?: boolean;
}

function plural(count: number, one: string, many: string): string {
  return count === 1 ? one : many;
}

export function buildNeeds(input: NeedsInput): StatusNeed[] {
  const needs: StatusNeed[] = [];
  const { syncConflicts, modelFilesNeeded, update } = input;
  if (syncConflicts > 0) {
    needs.push({
      id: "conflicts",
      action: "Resolve",
      chip: true,
      place: "devices",
      href: CONFLICTS_ROUTE,
      opens: "Sync conflicts",
      short: `${syncConflicts} ${plural(syncConflicts, "conflict", "conflicts")}`,
      sentence: `${syncConflicts} sync ${plural(syncConflicts, "conflict needs", "conflicts need")} your choice`,
    });
  }
  if (modelFilesNeeded > 0) {
    needs.unshift({
      id: "models",
      action: "Download",
      chip: false,
      place: "analysis",
      href: placeHref("analysis"),
      opens: placeById("analysis").label,
      short: `${modelFilesNeeded} ${plural(modelFilesNeeded, "model", "models")}`,
      sentence: `Download the on-device models${input.modelDownloadBytes ? ` · ${Math.ceil(input.modelDownloadBytes / 1_000_000)} MB` : ""}`,
    });
  }
  if (update !== null) {
    needs.push({
      id: "update",
      action: input.updateIsDownload ? "Download" : "Install",
      chip: true,
      place: "about",
      href: placeHref("about"),
      opens: placeById("about").label,
      short: input.updateIsDownload ? "New version" : "Update",
      sentence: `Version ${update} is available`,
    });
  }
  return needs;
}
