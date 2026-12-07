import { invoke } from "@tauri-apps/api/core";

export async function createNoteFromDraft(body: string): Promise<string> {
  return invoke("create_note_from_draft", { body });
}

export async function setMemoryPinned(
  id: string,
  pinned: boolean,
): Promise<void> {
  await invoke("set_memory_pinned", { id, pinned });
}

export async function setMemoryDate(
  memoryId: string,
  ms: number | null,
): Promise<void> {
  await invoke("set_memory_date", { memoryId, ms });
}
