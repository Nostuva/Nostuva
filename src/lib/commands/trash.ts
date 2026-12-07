import { invoke } from "@tauri-apps/api/core";
import type { Memory } from "$lib/types/memories";

export interface TrashedMemory extends Memory {
  deleted_at: number;
}

export interface DeleteReport {
  memories: number;
  attachments: number;
  files: number;
}

export interface RestoreReport {
  restored: string[];
  missed_reminders: number;
}

export function trashMemories(ids: string[]): Promise<number> {
  return invoke("trash_memories", { ids });
}

export function restoreMemories(ids: string[]): Promise<RestoreReport> {
  return invoke("restore_memories", { ids });
}

export function deleteMemoriesPermanently(
  ids: string[],
): Promise<DeleteReport> {
  return invoke("delete_memories_permanently", { ids });
}

export function emptyTrash(): Promise<DeleteReport> {
  return invoke("empty_trash");
}

export function listTrash(): Promise<TrashedMemory[]> {
  return invoke("list_trash");
}

export function trashCount(): Promise<number> {
  return invoke("trash_count");
}
