import { invoke } from "@tauri-apps/api/core";

export function localMediaBaseUrl(): Promise<string> {
  return invoke("local_media_base_url");
}
