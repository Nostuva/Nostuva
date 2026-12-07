import { invalidateAll } from "$app/navigation";
import { error as logError } from "@tauri-apps/plugin-log";
import { createLinkMemory } from "$lib/commands/links";
import { notice } from "$lib/runes/activity.svelte";

export async function saveLink(options: {
  url: string;
  spaceId?: string;
}): Promise<void> {
  const input = { ...options, requestId: crypto.randomUUID() };
  async function save() {
    await createLinkMemory(input);
    await invalidateAll();
    notice.silent("Link saved");
  }
  try {
    await save();
  } catch (error) {
    void logError(`Saving a link failed: ${String(error)}`);
    notice.error("Couldn't save the link", String(error), {
      label: "Retry",
      run: save,
    });
  }
}
