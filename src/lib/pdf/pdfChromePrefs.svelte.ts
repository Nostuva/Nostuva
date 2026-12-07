import { load, type Store } from "@tauri-apps/plugin-store";
import { warn } from "@tauri-apps/plugin-log";

const STORE_FILE = "preferences.json";
const STORE_KEY = "pdfChrome";

import {
  sanitizePrefs,
  type ArmableTool,
  type Prefs,
} from "./chromePrefsModel";

let store: Store | null = null;
let loading: Promise<void> | null = null;
let prefs = $state<Prefs>({ dockHidden: false, lastTool: null });

async function openStore() {
  try {
    store = await load(STORE_FILE, { defaults: {}, autoSave: false });
    prefs = sanitizePrefs(await store.get<unknown>(STORE_KEY));
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    void warn(`Failed to read the PDF chrome preferences: ${message}`);
  }
}

async function persist() {
  try {
    await store?.set(STORE_KEY, $state.snapshot(prefs));
    await store?.save();
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    void warn(`Failed to save the PDF chrome preferences: ${message}`);
  }
}

export function loadPdfChromePrefs(): Promise<void> {
  loading ??= openStore();
  return loading;
}

export const pdfChromePrefs = {
  get dockHidden() {
    return prefs.dockHidden;
  },
  get lastTool() {
    return prefs.lastTool;
  },
  setDockHidden(hidden: boolean) {
    prefs.dockHidden = hidden;
    void persist();
  },
  setLastTool(tool: ArmableTool | null) {
    if (prefs.lastTool === tool) return;
    prefs.lastTool = tool;
    void persist();
  },
};
