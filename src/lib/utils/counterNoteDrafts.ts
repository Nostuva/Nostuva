const drafts = new Map<string, string>();

function draftKey(memoryId: string, date: string): string {
  return `${memoryId}:${date}`;
}

export function getNoteDraft(memoryId: string, date: string): string | null {
  return drafts.get(draftKey(memoryId, date)) ?? null;
}

export function keepNoteDraft(
  memoryId: string,
  date: string,
  text: string,
): void {
  const key = draftKey(memoryId, date);
  if (text.length === 0) drafts.delete(key);
  else drafts.set(key, text);
}

export function dropNoteDraft(memoryId: string, date: string): void {
  drafts.delete(draftKey(memoryId, date));
}
