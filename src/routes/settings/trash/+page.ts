import { error as logError } from "@tauri-apps/plugin-log";
import { listTrash, type TrashedMemory } from "$lib/commands/trash";
import type { PageLoad } from "./$types";

export const load: PageLoad = async ({ depends }) => {
  depends("trash:list");

  try {
    return { trashed: await listTrash(), loadFailed: false };
  } catch (e) {
    void logError(`Failed to load the trash: ${String(e)}`);
    return { trashed: [] as TrashedMemory[], loadFailed: true };
  }
};
