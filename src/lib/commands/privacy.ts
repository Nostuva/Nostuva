import { invoke } from "@tauri-apps/api/core";
import { readImportBytes } from "$lib/utils/importBytes";

export type LocationChoice = "keep" | "remove";

export type PhotoLocationPolicy = "ask" | LocationChoice;

export interface PrivacySettings {
  photo_location: PhotoLocationPolicy;
  strip_all_metadata: boolean;
}

export const DEFAULT_PRIVACY_SETTINGS: PrivacySettings = {
  photo_location: "ask",
  strip_all_metadata: false,
};

export const LOCATION_DECISION_REQUIRED = "location_decision_required";

export function getPrivacySettings(): Promise<PrivacySettings> {
  return invoke("get_privacy_settings");
}

export function savePrivacySettings(settings: PrivacySettings): Promise<void> {
  return invoke("save_privacy_settings", { settings });
}

async function base64Of(file: Blob): Promise<string> {
  const bytes = await readImportBytes(file);
  let binary = "";
  const chunk = 0x8000;
  for (let offset = 0; offset < bytes.length; offset += chunk) {
    binary += String.fromCharCode(...bytes.subarray(offset, offset + chunk));
  }
  return btoa(binary);
}

export async function photoCarriesLocation(file: File): Promise<boolean> {
  return invoke("photo_carries_location", {
    bytesBase64: await base64Of(file),
  });
}

export async function photoCaptureDate(
  file: Blob,
  mimeType: string,
): Promise<number | null> {
  return invoke("photo_capture_date", {
    bytesBase64: await base64Of(file),
    mimeType,
  });
}

export function pathsCarryingLocation(paths: string[]): Promise<boolean[]> {
  return invoke("paths_carrying_location", { paths });
}

export async function treatPhotoForImport(
  file: File,
  choice: LocationChoice | undefined,
): Promise<File> {
  const treated = await invoke<string>("treat_photo_for_import", {
    bytesBase64: await base64Of(file),
    mimeType: file.type,
    locationChoice: choice ?? null,
  });
  const bytes = Uint8Array.from(atob(treated), char => char.charCodeAt(0));
  return new File([bytes], file.name, {
    type: file.type,
    lastModified: file.lastModified,
  });
}
