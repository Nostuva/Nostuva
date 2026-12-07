import { invoke } from "@tauri-apps/api/core";
import { activity } from "$lib/runes/activity.svelte";

export async function exportArchive(password?: string): Promise<boolean> {
  activity.startWork("backup:export", "backup", "Exporting a backup");
  try {
    return await invoke<boolean>("export_archive", {
      password: password || null,
    });
  } finally {
    activity.finishWork("backup:export");
  }
}

export function exportNeedsPassword(): Promise<boolean> {
  return invoke<boolean>("export_needs_password", {});
}

export function cancelExport(): Promise<void> {
  return invoke<void>("cancel_export", {});
}

export async function importArchive(password?: string): Promise<boolean> {
  activity.startWork("backup:import", "backup", "Checking a backup");
  try {
    return await invoke<boolean>("import_archive", {
      password: password || null,
    });
  } finally {
    activity.finishWork("backup:import");
  }
}

export function hasPendingRestore(): Promise<boolean> {
  return invoke<boolean>("has_pending_restore", {});
}
