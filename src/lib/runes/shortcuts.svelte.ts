import { load, type Store } from "@tauri-apps/plugin-store";

import { SHORTCUT_DEFAULTS, type ShortcutConfig } from "./shortcutDefaults";

export type { ShortcutConfig };

const defaults: ShortcutConfig = SHORTCUT_DEFAULTS;

let tauriStore: Store | null = null;
let shortcuts = $state<ShortcutConfig>({ ...defaults });

async function initStore() {
  if (tauriStore) return;

  tauriStore = await load("shortcuts.json", { defaults, autoSave: true });

  const saved = await tauriStore.get<ShortcutConfig>("shortcuts");
  if (saved) {
    shortcuts = { ...defaults, ...saved };
  }
}

initStore();

export const shortcutsStore = {
  get current() {
    return shortcuts;
  },

  getShortcut(action: keyof ShortcutConfig): string {
    return shortcuts[action] ?? defaults[action];
  },

  async setShortcut(action: keyof ShortcutConfig, keys: string) {
    shortcuts[action] = keys;
    await tauriStore?.set("shortcuts", shortcuts);
  },

  getAll(): ShortcutConfig {
    return { ...shortcuts };
  },
};
