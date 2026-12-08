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

/** `joining`: the phrase is an existing account's, so this device looks for its devices. */
export async function initializeDevice(
  seedPhrase: string,
  deviceName: string,
  joining = false,
): Promise<DeviceIdentity> {
  return invoke("initialize_device", { seedPhrase, deviceName, joining });
}

/** The device this one joined with a code, named from pairing, until it first connects. */
export interface InvitingDevice {
  deviceName: string;
  devicePlatform: string;
}

export async function getInvitingDevice(): Promise<InvitingDevice | null> {
  return invoke("get_inviting_device");
}

export async function phraseJoinPending(): Promise<boolean> {
  return invoke("phrase_join_pending");
}

export async function finishPhraseJoin(): Promise<void> {
  return invoke("finish_phrase_join");
}

export async function forgetUnpairedIdentity(): Promise<void> {
  return invoke("forget_unpaired_identity");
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
  rejectedPeer: RejectedPeer | null;
  safetyCopy: SafetyCopyQuestion | null;
}

/** A device that tried to sync but belongs to another account (another phrase). */
export interface RejectedPeer {
  endpoint: string;
  accountMismatch: boolean;
  at: number;
}

/** The first sync with a device waits: no safety copy could be taken. */
export interface SafetyCopyQuestion {
  devicePubHex: string;
  deviceName: string;
  reason: "no_room" | "failed";
  neededBytes: number | null;
  availableBytes: number | null;
  detail: string | null;
}

export interface SyncSnapshot {
  id: string;
  deviceName: string;
  devicePubHex: string;
  createdAt: number;
  expiresAt: number;
  databaseBytes: number;
}

export async function listSyncSnapshots(): Promise<SyncSnapshot[]> {
  return invoke("list_sync_snapshots");
}

/** Deletes every safety copy; resolves to how many there were. */
export async function deleteSyncSnapshots(): Promise<number> {
  return invoke("delete_sync_snapshots");
}

export async function restoreSyncSnapshot(
  id: string,
  removeDevice: boolean,
): Promise<void> {
  return invoke("restore_sync_snapshot", { id, removeDevice });
}

export async function syncWithoutSafetyCopy(
  devicePubHex: string,
): Promise<void> {
  return invoke("sync_without_safety_copy", { devicePubHex });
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

export interface DuplicateMemory {
  id: string;
  memoryType: string;
  label: string;
  createdAt: number;
  /** Hex key of the device that first saved it. */
  originDevice: string | null;
}

export interface DuplicateMemoryPair {
  kind: "file" | "note" | "link";
  keep: DuplicateMemory;
  other: DuplicateMemory;
}

export interface DuplicateSpace {
  id: string;
  name: string;
  slug: string;
  memoryCount: number;
  originDevice: string | null;
}

export interface DuplicateSpacePair {
  keep: DuplicateSpace;
  other: DuplicateSpace;
}

export interface DuplicateReview {
  pending: boolean;
  memories: DuplicateMemoryPair[];
  spaces: DuplicateSpacePair[];
}

export async function listDuplicates(): Promise<DuplicateReview> {
  return invoke("list_duplicates");
}

/** Returns the tags the kept memory gained. */
export async function mergeDuplicateMemories(
  keepId: string,
  otherId: string,
): Promise<string[]> {
  return invoke("merge_duplicate_memories", { keepId, otherId });
}

export async function mergeDuplicateSpaces(
  keepId: string,
  otherId: string,
): Promise<void> {
  return invoke("merge_duplicate_spaces", { keepId, otherId });
}

export async function finishDuplicateReview(): Promise<void> {
  return invoke("finish_duplicate_review");
}
