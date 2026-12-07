import { load, type Store } from "@tauri-apps/plugin-store";
import { warn } from "@tauri-apps/plugin-log";
import {
  mergeDefaultStyle,
  sanitizeDefaultStyle,
  type DefaultStyle,
  type DefaultStylePatch,
} from "$lib/components/Note/extensions/textStyle/defaultStyle";
import { installBundledFonts } from "$lib/components/Note/extensions/textStyle/fonts";

const STORE_FILE = "preferences.json";
const STORE_KEY = "writingDefaults";

let store: Store | null = null;
let loading: Promise<void> | null = null;
let current = $state<DefaultStyle>({});

async function openStore() {
  installBundledFonts();
  try {
    store = await load(STORE_FILE, { defaults: {}, autoSave: false });
    current = sanitizeDefaultStyle(await store.get<unknown>(STORE_KEY));
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    void warn(`Failed to read the writing defaults: ${message}`);
  }
}

export function loadWritingDefaults(): Promise<void> {
  loading ??= openStore();
  return loading;
}

export const writingDefaults = {
  get current(): DefaultStyle {
    return current;
  },

  async update(patch: DefaultStylePatch) {
    current = mergeDefaultStyle(current, patch);
    try {
      await store?.set(STORE_KEY, current);
      await store?.save();
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      void warn(`Failed to save the writing defaults: ${message}`);
    }
  },
};
