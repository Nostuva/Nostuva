import { listen } from "@tauri-apps/api/event";
import { activity, notice } from "./activity.svelte";
import { error as logError } from "@tauri-apps/plugin-log";
import {
  cancelModelDownload,
  ensureModels,
  forceRedownloadModels,
  getModelDownloadState,
  getModelStatus,
} from "$commands";
import type { ModelDownloadProgress, ModelGroupStatus } from "$commands";
export type { ModelDownloadProgress } from "$commands";

function toMessage(value: unknown): string {
  return value instanceof Error ? value.message : String(value);
}

function createModelDownloadStore() {
  let status = $state.raw<ModelGroupStatus[]>([]);
  let progress = $state<ModelDownloadProgress | null>(null);
  let isDownloading = $state(false);
  let isLoaded = $state(false);
  let error = $state<string | null>(null);
  let initPromise: Promise<void> | null = null;
  let downloadPromise: Promise<void> | null = null;
  let resumePromise: Promise<void> | null = null;

  async function refreshStatus() {
    try {
      status = await getModelStatus();
    } catch (e) {
      const message = toMessage(e);
      error = message;
      logError(`Failed to load model status: ${message}`);
    } finally {
      isLoaded = true;
    }
  }

  async function refreshDownloadState() {
    const state = await getModelDownloadState();
    isDownloading = state.active || downloadPromise !== null;
    progress = state.progress;
    error = state.error;
    if (isDownloading)
      activity.startWork("models", "models", "Downloading on-device models");
    else activity.finishWork("models");
    return state;
  }

  async function runDownload(download: () => Promise<void>) {
    if (downloadPromise || isDownloading) return;
    isDownloading = true;
    activity.startWork("models", "models", "Downloading on-device models");
    error = null;
    downloadPromise = (async () => {
      try {
        await download();
        await refreshStatus();
      } catch (e) {
        error = toMessage(e);
        logError(`Model download paused: ${error}`);
      } finally {
        downloadPromise = null;
        isDownloading = false;
        activity.finishWork("models");
        await refreshDownloadState();
      }
    })();
    await downloadPromise;
  }

  function downloadModels() {
    return runDownload(ensureModels);
  }

  function redownloadModels() {
    progress = null;
    return runDownload(forceRedownloadModels);
  }

  async function cancel() {
    try {
      await cancelModelDownload();
    } catch (e) {
      logError(`Failed to cancel the model download: ${toMessage(e)}`);
    }
  }

  async function resumeIfRequested() {
    if (document.visibilityState === "hidden" || resumePromise) return;
    resumePromise = (async () => {
      try {
        const state = await refreshDownloadState();
        if (state.requested && !state.active && !downloadPromise) {
          void downloadModels();
        }
      } catch (e) {
        logError(`Failed to resume model downloads: ${toMessage(e)}`);
      } finally {
        resumePromise = null;
      }
    })();
    await resumePromise;
  }

  return {
    get status() {
      return status;
    },

    get progress() {
      return progress;
    },

    get isDownloading() {
      return isDownloading;
    },

    get isLoaded() {
      return isLoaded;
    },

    get error() {
      return error;
    },

    get allPresent() {
      return status.length > 0 && status.every(group => group.all_present);
    },

    get missingBytes() {
      return status.reduce(
        (total, group) =>
          total +
          group.files
            .filter(file => !file.present)
            .reduce((sum, file) => sum + (file.download_bytes ?? 0), 0),
        0,
      );
    },

    get missingFiles() {
      return status.reduce(
        (total, group) =>
          total + group.files.filter(file => !file.present).length,
        0,
      );
    },

    async init() {
      if (initPromise) return initPromise;

      initPromise = (async () => {
        try {
          await Promise.all([
            listen<ModelDownloadProgress>("model:download:progress", event => {
              const startedNewFile = progress?.file !== event.payload.file;
              progress = event.payload;
              isDownloading = true;
              const total = progress.total_bytes;
              activity.startWork(
                "models",
                "models",
                `Downloading on-device models · ${progress.file}`,
                total ? Math.min(1, progress.bytes_written / total) : null,
              );
              if (startedNewFile) void refreshStatus();
            }),
            listen("model:download:complete", () => {
              progress = null;
              isDownloading = false;
              activity.finishWork("models");
              notice.silent("On-device models downloaded");
              for (const event of activity.pendingErrors.filter(
                event => event.title === "Model download paused",
              ))
                activity.resolve(event.id);
              void refreshStatus();
            }),
            listen<string>("model:download:failed", event => {
              error = event.payload;
              isDownloading = false;
              activity.finishWork("models");
              notice.error(
                "Model download paused",
                "Open Analysis to retry or check your connection.",
                { label: "Open Analysis", href: "/settings/analysis" },
              );
            }),
            listen("model:download:cancelled", () => {
              error = null;
              isDownloading = false;
              activity.finishWork("models");
              notice.silent("Model download cancelled");
              void refreshDownloadState();
            }),
            refreshStatus(),
          ]);
          document.addEventListener("visibilitychange", resumeIfRequested);
          window.addEventListener("focus", resumeIfRequested);
          window.addEventListener("app:resume", resumeIfRequested);
          await resumeIfRequested();
        } catch (e) {
          const message = toMessage(e);
          error = message;
          isLoaded = true;
          logError(`Failed to initialize model download state: ${message}`);
        }
      })();

      return initPromise;
    },

    async refreshStatus() {
      await refreshStatus();
    },

    downloadModels,
    redownloadModels,
    cancel,
  };
}

export const modelDownloads = createModelDownloadStore();
