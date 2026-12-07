import { Extension } from "@tiptap/core";
import { shortcutsStore } from "$runes";

export interface KeyboardShortcutsOptions {
  onSave?: () => void | Promise<void>;
  onImmersive?: () => void;
  onHeader?: () => void;
  onToolbar?: () => void;
}

export const keyboardShortcutsExtension =
  Extension.create<KeyboardShortcutsOptions>({
    name: "keyboardShortcuts",

    addOptions() {
      return {
        onSave: undefined,
        onImmersive: undefined,
        onHeader: undefined,
        onToolbar: undefined,
      };
    },

    addKeyboardShortcuts() {
      const saveShortcut = shortcutsStore.getShortcut("save");
      const immersiveShortcut = shortcutsStore.getShortcut("immersive");
      const headerShortcut = shortcutsStore.getShortcut("header");
      const toolbarShortcut = shortcutsStore.getShortcut("toolbar");

      return {
        [saveShortcut]: () => {
          this.options.onSave?.();
          return true;
        },
        [immersiveShortcut]: () => {
          this.options.onImmersive?.();
          return true;
        },
        [headerShortcut]: () => {
          this.options.onHeader?.();
          return true;
        },
        [toolbarShortcut]: () => {
          this.options.onToolbar?.();
          return true;
        },
        "Mod-Shift-x": () => this.editor.commands.toggleVeil(),
      };
    },
  });
