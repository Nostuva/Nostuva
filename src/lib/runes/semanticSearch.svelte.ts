import { listen } from "@tauri-apps/api/event";
import { error as logError } from "@tauri-apps/plugin-log";

let revision = $state(0);
let listening: Promise<unknown> | undefined;
let retry: ReturnType<typeof setTimeout> | undefined;
let retryDelay = 500;

export const semanticSearch = {
  get revision() {
    return revision;
  },
  async listen() {
    listening ??= listen("search:semantic-settled", () => {
      revision += 1;
    })
      .then(unlisten => {
        clearTimeout(retry);
        retry = undefined;
        retryDelay = 500;
        return unlisten;
      })
      .catch(error => {
        listening = undefined;
        throw error;
      });
    try {
      await listening;
      return true;
    } catch (error) {
      void logError(
        `Couldn't listen for meaning search readiness: ${String(error)}`,
      );
      return false;
    }
  },
  retryPending() {
    if (retry) return;
    retry = setTimeout(() => {
      retry = undefined;
      revision += 1;
    }, retryDelay);
    retryDelay = Math.min(retryDelay * 2, 5000);
  },
};
