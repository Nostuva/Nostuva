import { invoke } from "@tauri-apps/api/core";

export type ConflictChoice = "keep_mine" | "keep_theirs" | "keep_both";

export type ConflictKind =
  "both_changed" | "local_deleted" | "remote_deleted" | "both_deleted";

export interface ConflictBranch {
  versionId: string;
  device: string;
  deleted: boolean;
  changedAt: number;
}

export interface ConflictEntry {
  conflictId: string;
  protected: boolean;
  locked: boolean;
  label: string;
  spaceId: string | null;
  memoryId: string | null;
  resourceKind: string | null;
  kind: ConflictKind | null;
  mine: ConflictBranch | null;
  theirs: ConflictBranch | null;
  detectedAt: number | null;
}

export interface ConflictContentSummary {
  kind: string;
  title: string | null;
  excerpt: string | null;
  tasksTotal: number;
  tasksDone: number;
  counterTotal: number | null;
  attachments: number;
  tags: number;
}

export interface ConflictBranchPreview {
  meta: ConflictBranch;
  summary: ConflictContentSummary | null;
  missingFiles: number;
}

export interface ConflictPreview {
  entry: ConflictEntry;
  mine: ConflictBranchPreview;
  theirs: ConflictBranchPreview;
}

export interface ConflictResolution {
  conflictId: string;
  memoryId: string;
  resolutionVersionId: string;
  copyMemoryId: string | null;
  deletedMemory: boolean;
}

export type ConflictOutcome =
  | { outcome: "resolved"; resolution: ConflictResolution }
  | {
      outcome: "stale";
      refresh: { conflictId: string; current: ConflictEntry[] };
    };

export interface ConflictTarget {
  conflictId: string;
  spaceId?: string | null;
  epoch?: number | null;
}

export async function listSyncConflicts(): Promise<ConflictEntry[]> {
  return invoke("list_sync_conflicts");
}

export async function previewSyncConflict(
  target: ConflictTarget,
): Promise<ConflictPreview> {
  return invoke("preview_sync_conflict", {
    conflictId: target.conflictId,
    spaceId: target.spaceId ?? null,
    epoch: target.epoch ?? null,
  });
}

export async function resolveSyncConflict(
  target: ConflictTarget,
  seen: { localVersionId: string; remoteVersionId: string },
  choice: ConflictChoice,
): Promise<ConflictOutcome> {
  return invoke("resolve_sync_conflict", {
    conflictId: target.conflictId,
    expectedLocalVersionId: seen.localVersionId,
    expectedRemoteVersionId: seen.remoteVersionId,
    choice,
    spaceId: target.spaceId ?? null,
    epoch: target.epoch ?? null,
  });
}
