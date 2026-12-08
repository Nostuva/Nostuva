import { invoke } from "@tauri-apps/api/core";
import type { DeviceIdentity } from "./sync";

export interface PairingInvite {
  code: string;
  qrSvg: string;
  expiresAt: number;
}

export interface PairingRequest {
  deviceName: string;
  platform: string;
  /** Four digits the new device shows too. */
  check: string;
}

export interface PairingFinished {
  deviceName: string;
  added: boolean;
  reason: string | null;
}

/** The error `createPairingInvite` returns when this device must first see the phrase. */
export const NEEDS_PHRASE = "needs_phrase";

export async function hasAccountKey(): Promise<boolean> {
  return invoke("has_account_key");
}

export async function unlockAccountKey(seedPhrase: string): Promise<void> {
  return invoke("unlock_account_key", { seedPhrase });
}

export async function createPairingInvite(): Promise<PairingInvite> {
  return invoke("create_pairing_invite");
}

export async function cancelPairingInvite(): Promise<void> {
  return invoke("cancel_pairing_invite");
}

export async function answerPairingRequest(approve: boolean): Promise<void> {
  return invoke("answer_pairing_request", { approve });
}

export async function joinWithPairingCode(
  code: string,
  deviceName: string,
): Promise<DeviceIdentity> {
  return invoke("join_with_pairing_code", { code, deviceName });
}

/** Copies a code or the recovery phrase, marked sensitive and cleared after 60 s. */
export async function copySensitive(text: string): Promise<void> {
  return invoke("copy_sensitive", { text });
}
