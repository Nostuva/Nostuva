import type {
  ConnectionPath,
  LinkedDevice,
  PeerConnection,
  SyncRelay,
  SyncStatus,
} from "$lib/commands/sync";
import type { FirstSyncBackupBlocker } from "$lib/commands/firstSyncBackup";

export const PROTECTED_SPACES_NOTE =
  "Protected spaces need their own password on this device.";

export const RUN_YOUR_OWN_RELAY_URL = "https://nostuva.com/relay";

export const CONFLICTS_ROUTE = "/sync/conflicts";

export const BOTH_APPS_OPEN_NOTE =
  "Nostuva has to be open on both devices for them to sync.";

export const OFFLINE_PAIRED_NOTE =
  "No other device is reachable. Open Nostuva on another device on the same network.";

export const OFFLINE_PAIRED_RELAY_NOTE =
  "No other device is reachable. Open Nostuva on another device, on the same network or through your relay.";

export const OFFLINE_FIRST_PAIRING_NOTE =
  "No other device has connected yet. Open Nostuva on the other device while both are on the same network.";

export const OFFLINE_FIRST_PAIRING_RELAY_NOTE =
  "No other device has connected yet. The first time, open Nostuva on the other device while both are on the same network. After that they can also connect through your relay.";

function offlineNote(hasKnownPeers: boolean, hasRelay: boolean): string {
  if (hasKnownPeers) {
    return hasRelay ? OFFLINE_PAIRED_RELAY_NOTE : OFFLINE_PAIRED_NOTE;
  }
  return hasRelay
    ? OFFLINE_FIRST_PAIRING_RELAY_NOTE
    : OFFLINE_FIRST_PAIRING_NOTE;
}

export type SyncTone = "off" | "busy" | "good" | "warn" | "bad";

export interface SyncView {
  tone: SyncTone;
  headline: string;
  detail: string | null;
  canSyncNow: boolean;
  canRetry: boolean;
}

export interface SyncProgressView {
  done: number;
  total: number;
  percent: number;
}

export function syncProgressView(status: SyncStatus): SyncProgressView | null {
  const progress = status.progress;
  if (status.state !== "syncing" || !progress || progress.total <= 0) {
    return null;
  }
  const done = Math.min(progress.done, progress.total);
  return {
    done,
    total: progress.total,
    percent: Math.round((done / progress.total) * 100),
  };
}

export function syncView(status: SyncStatus, hasRelay = false): SyncView {
  switch (status.state) {
    case "connecting":
      return {
        tone: "busy",
        headline: "Connecting",
        detail: "Looking for your other devices.",
        canSyncNow: false,
        canRetry: false,
      };
    case "paused":
      return {
        tone: "warn",
        headline: "Waiting for Wi-Fi",
        detail:
          "Sync is paused and uses no mobile data. It resumes when Wi-Fi is back.",
        canSyncNow: false,
        canRetry: false,
      };
    case "syncing": {
      const progress = syncProgressView(status);
      return {
        tone: "busy",
        headline: "Syncing",
        detail: progress
          ? `${progress.done} of ${progress.total} changes saved on this device`
          : "Checking what changed.",
        canSyncNow: false,
        canRetry: false,
      };
    }
    case "idle":
      if (status.lastSyncedAt === null) {
        return {
          tone: "busy",
          headline: "Connecting",
          detail: "Waiting for the first sync to finish.",
          canSyncNow: true,
          canRetry: false,
        };
      }
      if (status.conflictCount > 0) {
        return {
          tone: "warn",
          headline: "Needs your choice",
          detail: "Everything else is up to date.",
          canSyncNow: true,
          canRetry: false,
        };
      }
      return {
        tone: "good",
        headline: "Up to date",
        detail: null,
        canSyncNow: true,
        canRetry: false,
      };
    case "offline":
      return {
        tone: "warn",
        headline: "Offline",
        detail: offlineNote(status.hasKnownPeers, hasRelay),
        canSyncNow: true,
        canRetry: false,
      };
    case "error":
      return {
        tone: "bad",
        headline: "Sync ran into a problem",
        detail: status.error,
        canSyncNow: false,
        canRetry: true,
      };
    case "stopped":
      return {
        tone: "off",
        headline: "Sync is off",
        detail: null,
        canSyncNow: false,
        canRetry: false,
      };
  }
}

export function rosterSignature(status: SyncStatus): string {
  const connected = status.peerConnections
    .map(connection => connection.deviceIndex)
    .sort((a, b) => a - b)
    .join(",");
  return `${status.rosterRevision}:${connected}`;
}

export function isSyncRunning(status: SyncStatus): boolean {
  return status.state !== "stopped";
}

export function formatRelativeTime(
  timestamp: number | null,
  now: number = Date.now(),
): string {
  if (!timestamp) return "Never";
  const minutes = Math.floor((now - timestamp) / 60000);
  if (minutes < 1) return "Just now";
  if (minutes < 60) return `${minutes}m ago`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${hours}h ago`;
  return `${Math.floor(hours / 24)}d ago`;
}

export type DeviceConnection =
  | { kind: "self" }
  | { kind: "connected"; path: ConnectionPath | null }
  | { kind: "away" };

export function deviceConnection(
  device: LinkedDevice,
  connections: PeerConnection[],
): DeviceConnection {
  if (device.isCurrent) return { kind: "self" };
  const live = connections.find(
    connection => connection.deviceIndex === device.deviceIndex,
  );
  return live ? { kind: "connected", path: live.path } : { kind: "away" };
}

export function pathLabel(path: ConnectionPath | null): string {
  if (path === "direct") return "direct";
  if (path === "relayed") return "via relay";
  return "finding the best route";
}

export function describeDeviceConnection(
  connection: DeviceConnection,
  lastSeenAt: number | null,
  now: number = Date.now(),
): string {
  switch (connection.kind) {
    case "self":
      return "This device";
    case "connected":
      return `Connected, ${pathLabel(connection.path)}`;
    case "away":
      return lastSeenAt
        ? `Not connected, last seen ${formatRelativeTime(lastSeenAt, now)}`
        : "Not connected";
  }
}

export function devicePlatformLabel(platform: string): string {
  const labels: Record<string, string> = {
    macos: "macOS",
    linux: "Linux",
    windows: "Windows",
    android: "Android",
    ios: "iOS",
  };
  return labels[platform] ?? "Unknown platform";
}

export type DeviceKind = "laptop" | "phone" | "desktop" | "unknown";

export function deviceKind(platform: string): DeviceKind {
  const kinds: Record<string, DeviceKind> = {
    macos: "laptop",
    linux: "desktop",
    windows: "desktop",
    android: "phone",
    ios: "phone",
  };
  return kinds[platform] ?? "unknown";
}

export function currentDeviceFirst(devices: LinkedDevice[]): LinkedDevice[] {
  return [
    ...devices.filter(device => device.isCurrent),
    ...devices.filter(device => !device.isCurrent),
  ];
}

export type BackupStep =
  | { kind: "ready" }
  | { kind: "wait-for-restart" }
  | { kind: "create"; replacesExisting: boolean };

export function backupStep(
  blockers: FirstSyncBackupBlocker[],
  ready: boolean,
): BackupStep {
  if (ready) return { kind: "ready" };
  if (blockers.includes("pendingRestore")) return { kind: "wait-for-restart" };
  const staleBackup = blockers.some(
    blocker =>
      blocker === "backupFileMissing" ||
      blocker === "backupFileChanged" ||
      blocker === "backupSchemaUnsupported",
  );
  return { kind: "create", replacesExisting: staleBackup };
}

export function backupStepCopy(step: BackupStep): string | null {
  switch (step.kind) {
    case "wait-for-restart":
      return "A restored backup is waiting. Close Nostuva fully and reopen it to finish the restore, then turn sync on.";
    case "create":
      return step.replacesExisting
        ? "The backup made for sync is missing or has changed. Make a new one before turning sync on."
        : null;
    case "ready":
      return null;
  }
}

export function relayFromDraft(draft: string): SyncRelay {
  const url = draft.trim();
  return url === "" ? { mode: "disabled" } : { mode: "custom", urls: [url] };
}

export function relayUrlOf(relay: SyncRelay): string {
  return relay.mode === "custom" && relay.urls.length > 0 ? relay.urls[0] : "";
}
