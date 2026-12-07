export const windowChrome = $state({ fullscreen: false });

export function trackFullscreen(): () => void {
  let stopped = false;
  let remove: (() => void) | undefined;
  void (async () => {
    try {
      const { getCurrentWindow } = await import("@tauri-apps/api/window");
      const current = getCurrentWindow();
      const read = async () => {
        const next = await current.isFullscreen();
        if (!stopped) windowChrome.fullscreen = next;
      };
      await read();
      const off = await current.onResized(read);
      if (stopped) off();
      else remove = off;
    } catch {
      windowChrome.fullscreen = false;
    }
  })();
  return () => {
    stopped = true;
    remove?.();
  };
}
