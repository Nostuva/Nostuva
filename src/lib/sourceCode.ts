import { openUrl } from "@tauri-apps/plugin-opener";
import { error as logError } from "@tauri-apps/plugin-log";

export const SOURCE_CODE_URL = "https://github.com/Nostuva/Nostuva";
export const SOURCE_LICENSE_NOTE =
  "Source-available under the Functional Source License (FSL-1.1-ALv2). Each release becomes Apache 2.0 two years after it is published.";

export async function openSourceCode(): Promise<void> {
  try {
    await openUrl(SOURCE_CODE_URL);
  } catch (value) {
    logError(`failed to open ${SOURCE_CODE_URL}: ${String(value)}`);
  }
}
