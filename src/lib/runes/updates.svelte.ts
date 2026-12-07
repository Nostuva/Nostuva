import { check, type Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  debug as logDebug,
  error as logError,
  info as logInfo,
} from "@tauri-apps/plugin-log";

import {
  acquireTransfer,
  getAppVersion,
  getUpdateBundleType,
  newerManualRelease,
  releaseTransfer,
  type UpdateBundleType,
} from "$commands";

export interface AvailableUpdate {
  version: string;
  date: string | null;
  notes: string | null;
  downloadUrl: string | null;
}

export type UpdateStatus =
  | "idle"
  | "checking"
  | "available"
  | "up-to-date"
  | "downloading"
  | "installing"
  | "error";

const SITE_URL = "https://nostuva.com/";

function toMessage(value: unknown): string {
  return value instanceof Error ? value.message : String(value);
}

function createUpdateStore() {
  let status = $state<UpdateStatus>("idle");
  let bundleType = $state<UpdateBundleType | null>(null);
  let currentVersion = $state<string | null>(null);
  let available = $state<AvailableUpdate | null>(null);
  let downloadedBytes = $state(0);
  let totalBytes = $state<number | null>(null);
  let error = $state<string | null>(null);
  let pendingUpdate: Update | null = null;
  let initPromise: Promise<void> | null = null;

  let canSelfUpdate = $derived(
    bundleType === "appimage" || bundleType === "macos",
  );

  // Android and .deb dev builds check too; Rust skips them unless built with a test downloads list.
  let canCheck = $derived(
    bundleType === "apk" ||
      bundleType === "deb" ||
      (!import.meta.env.DEV && bundleType !== null),
  );

  async function checkNow({ silent = false } = {}) {
    if (!canCheck) {
      return;
    }

    status = "checking";
    error = null;

    try {
      if (bundleType === "apk" || bundleType === "deb") {
        await checkManual();
        return;
      }

      const update = await check();

      if (update) {
        pendingUpdate = update;
        available = {
          version: update.version,
          date: update.date ?? null,
          notes: update.body ?? null,
          downloadUrl: null,
        };
        status = "available";
        logInfo(`update ${update.version} is available`);
      } else {
        pendingUpdate = null;
        available = null;
        status = "up-to-date";
        logDebug("no update available");
      }
    } catch (value) {
      const message = toMessage(value);
      logError(`update check failed: ${message}`);

      if (silent) {
        status = "idle";
        return;
      }

      status = "error";
      error = message;
    }
  }

  async function checkManual() {
    const release = await newerManualRelease();
    available = release && {
      version: release.version,
      date: null,
      notes: null,
      downloadUrl: release.url,
    };
    status = release ? "available" : "up-to-date";
  }

  async function installAndRestart() {
    if (!pendingUpdate || !canSelfUpdate) {
      return;
    }

    status = "downloading";
    downloadedBytes = 0;
    totalBytes = null;

    try {
      await acquireTransfer("updateDownload");
      await pendingUpdate.downloadAndInstall(event => {
        if (event.event === "Started") {
          totalBytes = event.data.contentLength ?? null;
        } else if (event.event === "Progress") {
          downloadedBytes += event.data.chunkLength;
        } else if (event.event === "Finished") {
          downloadedBytes = totalBytes ?? downloadedBytes;
        }
      });

      status = "installing";
      logInfo(`update ${available?.version} installed, relaunching`);
      await relaunch();
    } catch (value) {
      const message = toMessage(value);
      status = "available";
      error = message;
      logError(`update install failed: ${message}`);
    } finally {
      await releaseTransfer("updateDownload").catch(() => {});
    }
  }

  async function openDownload() {
    const url = available?.downloadUrl ?? SITE_URL;

    try {
      await openUrl(url);
    } catch (value) {
      logError(`failed to open ${url}: ${toMessage(value)}`);
    }
  }

  async function openSite() {
    try {
      await openUrl(SITE_URL);
    } catch (value) {
      logError(`failed to open ${SITE_URL}: ${toMessage(value)}`);
    }
  }

  return {
    get status() {
      return status;
    },
    get bundleType() {
      return bundleType;
    },
    get currentVersion() {
      return currentVersion;
    },
    get available() {
      return available;
    },
    get error() {
      return error;
    },
    get canSelfUpdate() {
      return canSelfUpdate;
    },
    get canCheck() {
      return canCheck;
    },
    get progressPercent() {
      if (totalBytes === null || totalBytes === 0) {
        return null;
      }

      return Math.min(100, Math.round((downloadedBytes / totalBytes) * 100));
    },
    checkNow,
    installAndRestart,
    openDownload,
    openSite,
    async init() {
      if (initPromise) return initPromise;

      initPromise = (async () => {
        try {
          bundleType = await getUpdateBundleType();
          currentVersion = await getAppVersion();
        } catch (value) {
          logError(`update store init failed: ${toMessage(value)}`);
          return;
        }

        await checkNow({ silent: true });
      })();

      return initPromise;
    },
  };
}

export const updateStore = createUpdateStore();
