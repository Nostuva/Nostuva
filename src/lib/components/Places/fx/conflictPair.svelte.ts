import {
  listSyncConflicts,
  previewSyncConflict,
  type ConflictBranchPreview,
} from "$commands";
import { conflictHeadline, splitConflicts } from "$lib/sync/conflictView";
import type { Memory } from "$types";
import { MINE_ID, THEIRS_ID } from "./conflictIds";

export { MINE_ID, THEIRS_ID };

export interface ConflictSide {
  id: string;
  device: string;
  memory: Memory;
}

export interface ConflictView {
  headline: string;
  mine: ConflictSide | null;
  theirs: ConflictSide | null;
}

function sideOf(
  id: string,
  device: string,
  preview: ConflictBranchPreview,
): ConflictSide | null {
  const summary = preview.summary;
  if (!summary || preview.meta.deleted) return null;
  const title = summary.title?.trim() ?? "";
  const body = summary.excerpt?.trim() ?? "";
  if (!title && !body) return null;
  return {
    id,
    device,
    memory: {
      id,
      type: "note",
      title: title || undefined,
      body: body || undefined,
      created_at: preview.meta.changedAt,
      updated_at: preview.meta.changedAt,
    },
  };
}

function createConflictPair() {
  let view = $state<ConflictView | null>(null);
  let token = 0;

  async function load() {
    const mine = ++token;
    try {
      const entry = splitConflicts(await listSyncConflicts()).open.find(
        candidate =>
          !candidate.protected &&
          candidate.kind === "both_changed" &&
          (candidate.resourceKind === null ||
            candidate.resourceKind === "memory"),
      );
      if (!entry) {
        if (mine === token) view = null;
        return;
      }
      const preview = await previewSyncConflict({
        conflictId: entry.conflictId,
        spaceId: entry.spaceId,
      });
      if (mine !== token) return;
      view = {
        headline: conflictHeadline(entry),
        mine: sideOf(MINE_ID, preview.mine.meta.device, preview.mine),
        theirs: sideOf(THEIRS_ID, preview.theirs.meta.device, preview.theirs),
      };
    } catch {
      if (mine === token) view = null;
    }
  }

  return {
    get view() {
      return view;
    },
    load,
  };
}

export const conflictPair = createConflictPair();
