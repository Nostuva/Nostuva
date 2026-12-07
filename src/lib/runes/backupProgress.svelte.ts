import { listen } from "@tauri-apps/api/event";
import type { BackupProgress } from "$lib/utils/backupProgress";

let current = $state<BackupProgress | null>(null);

export const backupProgress = {
  get current() {
    return current;
  },
  clear() {
    current = null;
  },
  async watch() {
    return listen<BackupProgress>("backup:progress", event => {
      current = event.payload;
    });
  },
};
