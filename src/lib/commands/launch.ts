import { invoke } from "@tauri-apps/api/core";

export function claimOpening(): Promise<boolean> {
  return invoke<boolean>("claim_opening", {});
}
