import { getVersion } from "@tauri-apps/api/app";
import { invoke } from "@tauri-apps/api/core";

export type UpdateBundleType = "appimage" | "macos" | "deb" | "apk" | "unknown";

export async function getUpdateBundleType(): Promise<UpdateBundleType> {
  return invoke("update_bundle_type");
}

export async function getAppVersion(): Promise<string> {
  return getVersion();
}

export interface ManualRelease {
  version: string;
  url: string;
}

/** A newer APK or .deb from the public downloads list, for builds without a self-updater. */
export async function newerManualRelease(): Promise<ManualRelease | null> {
  return invoke("newer_manual_release");
}
