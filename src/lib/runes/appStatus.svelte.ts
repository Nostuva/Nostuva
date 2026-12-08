import { listen } from "@tauri-apps/api/event";
import { error as logError } from "@tauri-apps/plugin-log";
import {
  getSyncStatus,
  listDuplicates,
  listSyncConflicts,
  trashCount,
} from "$commands";
import type { SyncStatus } from "$commands";
import { buildNeeds, type StatusNeed } from "$lib/settings/needs";
import { privacySettings } from "$lib/settings/privacySettings.svelte";
import { noteScenePrefs } from "./noteScenePrefs.svelte";
import { memoryLayout } from "./memoryLayout.svelte";
import { sceneSettings } from "$lib/scene/sceneSettings.svelte";
import { statusLines, type StatusLine } from "$lib/settings/statusLines";
import type { PlaceId } from "$lib/settings/places";
import { splitConflicts } from "$lib/sync/conflictView";
import { safetyCopyQuestion, syncView } from "$lib/sync/view";
import { errorDetails } from "$lib/utils/errorDetails";
import { analysisAvailability } from "$lib/settings/analysisAvailability.svelte";
import { lastBackup, loadLastBackup } from "./lastBackup.svelte";
import { modelDownloads } from "./modelDownloads.svelte";
import { updateStore } from "./updates.svelte";
import { notice } from "./activity.svelte";

export type { StatusNeed } from "$lib/settings/needs";

function createAppStatus() {
  let syncConflicts = $state(0);
  let trashItems = $state(0);
  let syncStatus = $state<SyncStatus | null>(null);
  let initPromise: Promise<void> | null = null;

  const syncing = $derived(syncStatus?.state === "syncing");
  const modelFilesNeeded = $derived(
    analysisAvailability.off ? 0 : modelDownloads.missingFiles,
  );
  const update = $derived(updateStore.available?.version ?? null);
  const modelBannerVisible = $derived(
    !analysisAvailability.off &&
      modelDownloads.isLoaded &&
      (!modelDownloads.allPresent ||
        modelDownloads.isDownloading ||
        modelDownloads.error !== null),
  );
  const needs = $derived(
    buildNeeds({
      syncConflicts,
      modelFilesNeeded,
      modelDownloadBytes: modelDownloads.missingBytes,
      update,
      updateIsDownload: !updateStore.canSelfUpdate,
    }),
  );
  const placeLines = $derived(
    statusLines({
      analysisOff: analysisAvailability.off,
      modelFilesNeeded,
      modelsLoaded: modelDownloads.isLoaded,
      modelsDownloading: modelDownloads.isDownloading,
      syncConflicts,
      syncHeadline: syncStatus ? syncView(syncStatus).headline : "",
      trashCount: trashItems,
      lastBackupAt: lastBackup.current,
      update,
      currentVersion: updateStore.currentVersion,
      privacy: privacySettings.value,
      layout: memoryLayout.current,
      noteScene: noteScenePrefs.enabled,
      counterScenes: sceneSettings.enabled,
      now: Date.now(),
    }),
  );

  async function refreshConflicts() {
    try {
      const { open, locked } = splitConflicts(await listSyncConflicts());
      syncConflicts =
        open.length + locked.reduce((sum, group) => sum + group.count, 0);
    } catch (error) {
      logError(`Failed to count sync conflicts: ${errorDetails(error)}`);
    }
  }

  async function refreshTrash() {
    try {
      trashItems = await trashCount();
    } catch (error) {
      logError(`Failed to count the trash: ${errorDetails(error)}`);
    }
  }

  let askedSafetyCopy = "";

  function showSync(status: SyncStatus | null) {
    syncStatus = status;
    const waiting = status?.safetyCopy;
    const key = waiting ? `${waiting.devicePubHex}:${waiting.reason}` : "";
    if (waiting && key !== askedSafetyCopy) {
      notice.linked(safetyCopyQuestion(waiting).title, {
        label: "Answer",
        href: "/settings/devices#safety-copy",
      });
    }
    askedSafetyCopy = key;
  }

  async function refreshSync() {
    showSync(await getSyncStatus().catch(() => null));
  }

  async function offerDuplicateReview() {
    const review = await listDuplicates().catch(() => null);
    if (!review?.pending) return;
    notice.linked("Possible duplicates after syncing", {
      label: "Review",
      href: "/settings/devices#duplicates",
    });
  }

  async function listenForChanges() {
    await Promise.all([
      listen<SyncStatus>("sync:status", event => showSync(event.payload)),
      listen("sync:first-merge", () => void offerDuplicateReview()),
      listen("sync:conflicts", () => void refreshConflicts()),
      listen("sync:applied", () => {
        void refreshConflicts();
        void refreshTrash();
      }),
    ]);
  }

  async function start() {
    await Promise.allSettled([
      listenForChanges(),
      analysisAvailability.load(),
      modelDownloads.init(),
      updateStore.init(),
      refreshConflicts(),
      refreshTrash(),
      refreshSync(),
      loadLastBackup(),
      privacySettings.load(),
      offerDuplicateReview(),
    ]);
  }

  return {
    get modelFilesNeeded() {
      return modelFilesNeeded;
    },
    get update() {
      return update;
    },
    get syncConflicts() {
      return syncConflicts;
    },
    get trashCount() {
      return trashItems;
    },
    get syncing() {
      return syncing;
    },
    get syncStatus() {
      return syncStatus;
    },
    get chipNeeds(): StatusNeed[] {
      return needs.filter(need => need.chip);
    },
    get needs(): StatusNeed[] {
      return needs;
    },
    get placeLines(): Record<PlaceId, StatusLine> {
      return placeLines;
    },
    get modelBannerVisible() {
      return modelBannerVisible;
    },
    refreshConflicts,
    refreshTrash,
    init() {
      initPromise ??= start();
      return initPromise;
    },
  };
}

export const appStatus = createAppStatus();
