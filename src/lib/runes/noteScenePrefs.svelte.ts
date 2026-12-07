import { isTauri } from "@tauri-apps/api/core";
import { load, type Store } from "@tauri-apps/plugin-store";
import { warn } from "@tauri-apps/plugin-log";

export type NoteScenePace = "slow" | "steady" | "lively";

const STORE_FILE = "preferences.json";
const ENABLED_KEY = "noteScene";
const PACE_KEY = "noteScenePace";
const PACES: readonly NoteScenePace[] = ["slow", "steady", "lively"];

let store: Promise<Store> | null = null;
let loading: Promise<void> | null = null;
let enabledEdited = false;
let paceEdited = false;
let enabled = $state(true);
let pace = $state<NoteScenePace>("steady");

export function parseNoteScenePace(value: unknown): NoteScenePace {
  return PACES.includes(value as NoteScenePace)
    ? (value as NoteScenePace)
    : "steady";
}

function openStore(): Promise<Store> {
  store ??= load(STORE_FILE, { defaults: {}, autoSave: false });
  return store;
}

function failed(action: string, error: unknown) {
  const message = error instanceof Error ? error.message : String(error);
  void warn(`Failed to ${action} the note scene preferences: ${message}`);
}

export function loadNoteScenePrefs(): Promise<void> {
  loading ??= openStore()
    .then(opened =>
      Promise.all([
        opened.get<unknown>(ENABLED_KEY),
        opened.get<unknown>(PACE_KEY),
      ]),
    )
    .then(
      ([storedEnabled, storedPace]) => {
        if (!enabledEdited) enabled = storedEnabled !== false;
        if (!paceEdited) pace = parseNoteScenePace(storedPace);
      },
      error => failed("read", error),
    );
  return loading;
}

async function save(key: string, value: unknown) {
  try {
    const opened = await openStore();
    await opened.set(key, value);
    await opened.save();
  } catch (error) {
    failed("save", error);
  }
}

export const noteScenePrefs: {
  readonly enabled: boolean;
  readonly pace: NoteScenePace;
  set(on: boolean): Promise<void>;
  setPace(next: NoteScenePace): Promise<void>;
} = {
  get enabled() {
    if (isTauri()) void loadNoteScenePrefs();
    return enabled;
  },
  get pace() {
    if (isTauri()) void loadNoteScenePrefs();
    return pace;
  },
  async set(on: boolean) {
    enabledEdited = true;
    enabled = on;
    await loadNoteScenePrefs();
    await save(ENABLED_KEY, on);
  },
  async setPace(next: NoteScenePace) {
    paceEdited = true;
    pace = next;
    await loadNoteScenePrefs();
    await save(PACE_KEY, next);
  },
};
