export type ShortcutOwner = "shell" | "overlay";

interface ShortcutEvent {
  key: string;
  metaKey: boolean;
  ctrlKey: boolean;
  shiftKey: boolean;
  altKey?: boolean;
  isComposing?: boolean;
}

export function searchShortcutHint(platform: string): string {
  return platform === "macos" || platform === "ios" ? "⌘K" : "Ctrl K";
}

export function isSearchShortcut(
  event: ShortcutEvent,
  platform: string,
): boolean {
  const mac = platform === "macos" || platform === "ios";
  return (
    (mac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey) &&
    !event.shiftKey &&
    !event.altKey &&
    !event.isComposing &&
    event.key.toLowerCase() === "k"
  );
}

export function shortcutOwner(shellMounted: boolean): ShortcutOwner {
  return shellMounted ? "shell" : "overlay";
}
