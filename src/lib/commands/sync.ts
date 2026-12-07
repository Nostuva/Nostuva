import { invoke } from "@tauri-apps/api/core";

export interface DeviceIdentity {
  deviceIndex: number;
  deviceName: string;
  devicePlatform: string;
  masterPubHex: string;
  devicePubHex: string;
  createdAt: number;
}

export interface LinkedDevice {
  deviceIndex: number;
  deviceName: string;
  devicePlatform: string;
  devicePubHex: string;
  lastSeenAt: number | null;
  addedAt: number;
  isCurrent: boolean;
}

export async function generateSeedPhrase(): Promise<string> {
  return invoke("generate_seed_phrase");
}

export async function initializeDevice(
  seedPhrase: string,
  deviceName: string,
): Promise<DeviceIdentity> {
  return invoke("initialize_device", { seedPhrase, deviceName });
}

export async function hasDeviceIdentity(): Promise<boolean> {
  return invoke("has_device_identity");
}

export type SyncSecretsStatus =
  "ok" | "needs_seed" | "no_identity" | "store_unavailable";

export async function getSyncSecretsStatus(): Promise<SyncSecretsStatus> {
  return invoke("sync_secrets_status");
}

export async function recoverSyncSecrets(seedPhrase: string): Promise<void> {
  return invoke("recover_sync_secrets", { seedPhrase });
}

export async function getDeviceInfo(): Promise<DeviceIdentity | null> {
  return invoke("get_device_info");
}

export async function getLinkedDevices(): Promise<LinkedDevice[]> {
  return invoke("get_linked_devices");
}

export async function removeDevice(deviceIndex: number): Promise<void> {
  return invoke("remove_device", { deviceIndex });
}

export interface RemovedDevice {
  deviceIndex: number;
  deviceName: string;
  devicePlatform: string;
  devicePubHex: string;
  removedAt: number;
}

export async function getRemovedDevices(): Promise<RemovedDevice[]> {
  return invoke("get_removed_devices");
}

export async function allowRemovedDevice(devicePubHex: string): Promise<void> {
  return invoke("allow_removed_device", { devicePubHex });
}

// --- Sync transport commands ---

export type ConnectionPath = "direct" | "relayed";

export interface PeerConnection {
  deviceIndex: number;
  path: ConnectionPath | null;
}

export type SyncState =
  | "stopped"
  | "connecting"
  | "paused"
  | "offline"
  | "syncing"
  | "idle"
  | "error";

export interface SyncProgress {
  done: number;
  total: number;
}

export interface SyncStatus {
  state: SyncState;
  lastSyncedAt: number | null;
  pendingCount: number;
  conflictCount: number;
  progress: SyncProgress | null;
  connectedPeers: string[];
  peerConnections: PeerConnection[];
  rosterRevision: number;
  hasKnownPeers: boolean;
  error: string | null;
}

export async function startSync(): Promise<void> {
  return invoke("start_sync");
}

export async function stopSync(): Promise<void> {
  return invoke("stop_sync");
}

export async function getSyncStatus(): Promise<SyncStatus> {
  return invoke("get_sync_status");
}

export type SyncRelay =
  { mode: "disabled" } | { mode: "custom"; urls: string[] };

export async function getSyncRelay(): Promise<SyncRelay> {
  return invoke("get_sync_relay");
}

export async function setSyncRelay(relay: SyncRelay): Promise<void> {
  return invoke("set_sync_relay", { relay });
}

export async function triggerSync(): Promise<void> {
  return invoke("trigger_sync");
}
