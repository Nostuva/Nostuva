import type { Memory } from "$types";

const TYPE_LABELS: Record<string, string> = {
  note: "Note",
  link: "Link",
  image: "Image",
  video: "Video",
  file: "File",
  document: "Document",
  counter: "Counter",
  voice: "Voice note",
  audio: "Audio",
};

export function memoryTypeLabel(type: string): string {
  return TYPE_LABELS[type] ?? "Memory";
}

export function memoryDisplayTitle(
  memory: Pick<Memory, "title" | "type">,
): string {
  return memory.title?.trim() || memoryTypeLabel(memory.type);
}
