import { warn } from "@tauri-apps/plugin-log";
import { createCloseDispatcher, type CloseGuard } from "./closeDispatcher";

async function currentWindow() {
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  return getCurrentWindow();
}

const dispatcher = createCloseDispatcher(
  {
    onCloseRequested: async handler =>
      (await currentWindow()).onCloseRequested(handler),
    destroy: async () => (await currentWindow()).destroy(),
  },
  failure => warn(`Couldn't watch for the window closing: ${String(failure)}`),
);

export function registerCloseGuard(guard: CloseGuard) {
  return dispatcher.register(guard);
}
