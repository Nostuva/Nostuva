import { listen } from "@tauri-apps/api/event";
import {
  allowRemovedDevice,
  createFirstSyncBackup,
  getFirstSyncBackupStatus,
  getLinkedDevices,
  getRemovedDevices,
  getSyncRelay,
  getSyncStatus,
  removeDevice,
  setSyncRelay,
  startSync,
  stopSync,
  triggerSync,
  type FirstSyncBackupStatus,
  type LinkedDevice,
  type RemovedDevice,
  type SyncStatus,
} from "$commands";
import { errorDetails } from "$lib/utils/errorDetails";
import {
  backupStep,
  relayFromDraft,
  relayUrlOf,
  rosterSignature,
  type BackupStep,
} from "$lib/sync/view";
import { notice } from "./activity.svelte";

export type SyncPhase =
  "idle" | "starting" | "stopping" | "backing-up" | "saving-relay";

const STOPPED: SyncStatus = {
  state: "stopped",
  lastSyncedAt: null,
  pendingCount: 0,
  conflictCount: 0,
  progress: null,
  connectedPeers: [],
  peerConnections: [],
  rosterRevision: 0,
  hasKnownPeers: false,
  error: null,
};

function createSyncStore() {
  let status = $state<SyncStatus>({ ...STOPPED });
  let devices = $state<LinkedDevice[]>([]);
  let removedDevices = $state<RemovedDevice[]>([]);
  let backup = $state<FirstSyncBackupStatus | null>(null);
  let relayUrl = $state("");
  let phase = $state<SyncPhase>("idle");
  let enableOpen = $state(false);
  let flowError = $state<string | null>(null);
  let relayError = $state<string | null>(null);
  let loaded = $state(false);

  const step = $derived<BackupStep>(
    backup
      ? backupStep(backup.blockers, backup.ready)
      : { kind: "create", replacesExisting: false },
  );

  async function refreshStatus() {
    status = await getSyncStatus().catch(() => status);
  }

  async function refreshDevices() {
    try {
      devices = await getLinkedDevices();
      removedDevices = await getRemovedDevices();
    } catch {
      devices = [];
      removedDevices = [];
    }
  }

  async function refreshBackup() {
    try {
      backup = await getFirstSyncBackupStatus();
    } catch {
      backup = null;
    }
  }

  async function refreshRelay() {
    try {
      relayUrl = relayUrlOf(await getSyncRelay());
    } catch {
      relayUrl = "";
    }
  }

  async function refresh() {
    await Promise.all([
      refreshStatus(),
      refreshDevices(),
      refreshBackup(),
      refreshRelay(),
    ]);
    loaded = true;
  }

  async function attach(): Promise<() => void> {
    let lastSignature = "";
    const unlisteners = await Promise.all([
      listen<SyncStatus>("sync:status", event => {
        status = event.payload;
        const signature = rosterSignature(event.payload);
        if (signature !== lastSignature) {
          lastSignature = signature;
          void refreshDevices();
        }
      }),
      listen("sync:devices", () => void refreshDevices()),
      listen("sync:applied", () => void refreshStatusAndDevices()),
      listen("sync:conflicts", () => void refreshStatusAndDevices()),
    ]);
    await refresh();
    lastSignature = rosterSignature(status);
    return () => unlisteners.forEach(unlisten => unlisten());
  }

  async function refreshStatusAndDevices() {
    await Promise.all([refreshStatus(), refreshDevices()]);
  }

  async function start() {
    phase = "starting";
    flowError = null;
    try {
      await startSync();
      enableOpen = false;
      notice.silent("Sync is on");
    } catch (error) {
      flowError = errorDetails(error);
      notice.error("Couldn't turn sync on", errorDetails(error));
    } finally {
      phase = "idle";
      await refreshStatus();
    }
  }

  async function stop() {
    phase = "stopping";
    try {
      await stopSync();
      notice.silent("Sync is off");
    } catch (error) {
      notice.error("Couldn't turn sync off", errorDetails(error));
    } finally {
      phase = "idle";
      await refreshStatus();
    }
  }

  async function requestEnable() {
    flowError = null;
    await refreshBackup();
    if (!backup) {
      flowError = "Couldn't check whether a backup exists. Try again.";
      enableOpen = true;
      return;
    }
    if (step.kind === "ready") {
      await start();
      return;
    }
    enableOpen = true;
  }

  function cancelEnable() {
    enableOpen = false;
    flowError = null;
  }

  async function createBackupAndStart(password: string): Promise<boolean> {
    phase = "backing-up";
    flowError = null;
    try {
      const result = await createFirstSyncBackup(password);
      if (!result.completed) {
        flowError = "No backup was saved, so sync stays off.";
        return false;
      }
    } catch (error) {
      flowError = errorDetails(error);
      await refreshBackup();
      return false;
    } finally {
      phase = "idle";
    }
    await refreshBackup();
    await start();
    return true;
  }

  async function syncNow() {
    try {
      await triggerSync();
    } catch (error) {
      notice.error("Couldn't start a sync", errorDetails(error), {
        label: "Retry",
        run: syncNow,
      });
    }
  }

  async function saveRelay(draft: string): Promise<boolean> {
    const relay = relayFromDraft(draft);
    phase = "saving-relay";
    relayError = null;
    const wasRunning = status.state !== "stopped";
    try {
      await setSyncRelay(relay);
    } catch (error) {
      relayError = errorDetails(error);
      phase = "idle";
      return false;
    }
    relayUrl = relayUrlOf(relay);
    notice.silent(relayUrl === "" ? "Relay removed" : "Relay saved");
    try {
      if (wasRunning) {
        await stopSync();
        await startSync();
      }
    } catch (error) {
      notice.error("Couldn't restart sync", errorDetails(error));
    } finally {
      phase = "idle";
      await refreshStatus();
    }
    return true;
  }

  function clearRelayError() {
    relayError = null;
  }

  async function remove(deviceIndex: number) {
    try {
      await removeDevice(deviceIndex);
      notice.silent("Device removed");
    } catch (error) {
      notice.error("Couldn't remove the device", errorDetails(error));
    }
  }

  async function allow(devicePubHex: string) {
    try {
      await allowRemovedDevice(devicePubHex);
      notice.silent("Device allowed again");
    } catch (error) {
      notice.error("Couldn't allow the device", errorDetails(error));
    }
  }

  return {
    get status() {
      return status;
    },
    get devices() {
      return devices;
    },
    get removedDevices() {
      return removedDevices;
    },
    get backup() {
      return backup;
    },
    get relayUrl() {
      return relayUrl;
    },
    get phase() {
      return phase;
    },
    get enableOpen() {
      return enableOpen;
    },
    get flowError() {
      return flowError;
    },
    get relayError() {
      return relayError;
    },
    get loaded() {
      return loaded;
    },
    get step() {
      return step;
    },
    attach,
    refresh,
    refreshDevices,
    requestEnable,
    cancelEnable,
    createBackupAndStart,
    stop,
    syncNow,
    saveRelay,
    clearRelayError,
    remove,
    allow,
  };
}

export const syncStore = createSyncStore();
