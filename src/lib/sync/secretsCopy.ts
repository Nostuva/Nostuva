import type { SyncSecretsStatus } from "$lib/commands/sync";

export interface SyncSecretsNotice {
  title: string;
  body: string;
}

const NOTICES: Partial<Record<SyncSecretsStatus, SyncSecretsNotice>> = {
  needs_seed: {
    title: "Enter your recovery phrase to turn sync back on",
    body: "This device's sync keys left your system keyring, so sync is paused. Your memories and the link are unchanged. Your recovery phrase restores the keys.",
  },
  store_unavailable: {
    title: "Sync needs a system keyring",
    body: "Sync keys live in your system's secure storage, and none is available. On Linux, install and unlock GNOME Keyring or KWallet, then restart Nostuva. Everything else keeps working.",
  },
};

export function syncSecretsNotice(
  status: SyncSecretsStatus,
): SyncSecretsNotice | null {
  return NOTICES[status] ?? null;
}

export function canStartSync(status: SyncSecretsStatus): boolean {
  return status === "ok";
}
