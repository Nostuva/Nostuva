import { invoke } from "@tauri-apps/api/core";

export type NetworkKind =
  "unknown" | "offline" | "wifi" | "ethernet" | "cellular" | "other";

export type TransferKind = "modelDownload" | "updateDownload";

export interface NetworkState {
  onlyOnWifi: boolean;
  supported: boolean;
  network: NetworkKind;
  waiting: TransferKind[];
}

export async function getNetworkState(): Promise<NetworkState> {
  return invoke("get_network_state");
}

export async function setOnlyOnWifi(
  onlyOnWifi: boolean,
): Promise<NetworkState> {
  return invoke("set_only_on_wifi", { onlyOnWifi });
}

export async function useMobileDataOnce(kind: TransferKind): Promise<boolean> {
  return invoke("use_mobile_data_once", { kind });
}

export async function acquireTransfer(kind: TransferKind): Promise<void> {
  return invoke("acquire_transfer", { kind });
}

export async function releaseTransfer(kind: TransferKind): Promise<void> {
  return invoke("release_transfer", { kind });
}
