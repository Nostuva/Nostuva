import { load, type Store } from "@tauri-apps/plugin-store";
import { warn } from "@tauri-apps/plugin-log";
import {
  defaultStyles,
  mergeStyle,
  sanitizeStyles,
  type PdfStyles,
  type StyleOf,
  type StyleTool,
} from "./styleModel";

const STORE_FILE = "preferences.json";
const STORE_KEY = "pdfStyles";

let store: Store | null = null;
let loading: Promise<void> | null = null;
let styles = $state<PdfStyles>(defaultStyles());
const touched = new Set<StyleTool>();

async function openStore() {
  try {
    store = await load(STORE_FILE, { defaults: {}, autoSave: false });
    const stored = sanitizeStyles(await store.get<unknown>(STORE_KEY));
    for (const tool of Object.keys(stored) as StyleTool[])
      if (!touched.has(tool))
        (styles as Record<StyleTool, unknown>)[tool] = stored[tool];
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    void warn(`Failed to read the PDF styles: ${message}`);
  }
}

async function persist() {
  await loadPdfStyles();
  try {
    await store?.set(STORE_KEY, $state.snapshot(styles));
    await store?.save();
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    void warn(`Failed to save the PDF styles: ${message}`);
  }
}

export function loadPdfStyles(): Promise<void> {
  loading ??= openStore();
  return loading;
}

export const pdfStyle = {
  get<K extends StyleTool>(tool: K): StyleOf[K] {
    return styles[tool];
  },

  set<K extends StyleTool>(tool: K, patch: Partial<StyleOf[K]>) {
    touched.add(tool);
    styles[tool] = mergeStyle(tool, styles[tool], patch);
    void persist();
  },
};
