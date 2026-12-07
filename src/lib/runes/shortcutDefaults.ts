export interface ShortcutConfig {
  save: string;
  immersive: string;
  header: string;
  toolbar: string;
  [key: string]: string;
}

export const SHORTCUT_DEFAULTS: ShortcutConfig = {
  save: "Mod-Enter",
  immersive: "Mod-ArrowUp",
  header: "Mod-Shift-m",
  toolbar: "Mod-Shift-t",
};
