import { invoke } from "@tauri-apps/api/core";

export interface PendingRemoval {
  vaultSpaceId: string;
  spaceId: string | null;
  slug: string | null;
  name: string | null;
  remaining: number;
}

export interface ResumedRemoval {
  placed: number;
  remaining: number;
  finished: boolean;
  survivors: number;
}

export interface SurvivorItem {
  versionId: string;
  title: string | null;
  kind: string;
}

export function deletedSpaceSurvivors(
  vaultSpaceId: string,
  password: string,
): Promise<SurvivorItem[]> {
  return invoke("deleted_space_survivors", { vaultSpaceId, password });
}

export function recoverDeletedSpace(
  vaultSpaceId: string,
  password: string,
  keep: boolean,
  versionIds: string[],
): Promise<ResumedRemoval> {
  return invoke("recover_deleted_space", {
    vaultSpaceId,
    password,
    keep,
    versionIds,
  });
}

export function pendingRemovals(): Promise<PendingRemoval[]> {
  return invoke("pending_removals");
}

export function resumeRemoval(
  vaultSpaceId: string,
  password: string,
): Promise<ResumedRemoval> {
  return invoke("resume_removal", { vaultSpaceId, password });
}

export interface RestoringAttachment {
  attachmentId: string;
  vaultSpaceId: string;
}

export function restoringAttachments(): Promise<RestoringAttachment[]> {
  return invoke("restoring_attachments");
}
