import { invoke } from "@tauri-apps/api/core";
import { activity } from "$lib/runes/activity.svelte";
import { lastBackup, loadLastBackup } from "$lib/runes/lastBackup.svelte";

export type FirstSyncBackupBlocker =
  | "pendingRestore"
  | "backupMissing"
  | "backupFileMissing"
  | "backupFileChanged"
  | "backupSchemaUnsupported";

export interface FirstSyncBackup {
  archivePath: string;
  archiveSha256: string;
  archiveBytes: number;
  schemaVersion: number;
  validatedAt: number;
}

export interface FirstSyncBackupStatus {
  ready: boolean;
  blockers: FirstSyncBackupBlocker[];
  backup: FirstSyncBackup | null;
}

export interface CreateFirstSyncBackupResult {
  completed: boolean;
  backup: FirstSyncBackup | null;
}

export function getFirstSyncBackupStatus(): Promise<FirstSyncBackupStatus> {
  return invoke<FirstSyncBackupStatus>("get_first_sync_backup_status", {});
}

export async function createFirstSyncBackup(
  password: string,
): Promise<CreateFirstSyncBackupResult> {
  activity.startWork(
    "backup:first-sync",
    "backup",
    "Creating the first sync backup",
  );
  try {
    const result = await invoke<CreateFirstSyncBackupResult>(
      "create_first_sync_backup",
      { password },
    );
    if (result.completed && result.backup) {
      await loadLastBackup();
      await lastBackup.record(result.backup.validatedAt);
    }
    return result;
  } finally {
    activity.finishWork("backup:first-sync");
  }
}

export function verifyFirstSyncBackup(password: string): Promise<void> {
  return invoke<void>("verify_first_sync_backup", { password });
}
