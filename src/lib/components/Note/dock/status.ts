export type SaveState = "saved" | "saving" | "failed";

export interface PersistenceSnapshot {
  isDirty: boolean;
  isSaving: boolean;
  lastError: string | null;
}

export function saveStateOf(
  snapshot: PersistenceSnapshot,
  awaitingHandover: boolean,
): SaveState {
  if (snapshot.lastError !== null) return "failed";
  if (awaitingHandover || snapshot.isSaving || snapshot.isDirty) {
    return "saving";
  }
  return "saved";
}

const SAVE_LABELS: Record<SaveState, string> = {
  saved: "Saved",
  saving: "Saving…",
  failed: "Couldn't save",
};

export function saveLabel(state: SaveState): string {
  return SAVE_LABELS[state];
}

export interface NoteCounts {
  words: number;
  characters: number;
}
