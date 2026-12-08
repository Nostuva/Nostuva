import { openUrl } from "@tauri-apps/plugin-opener";
import { error as logError } from "@tauri-apps/plugin-log";

export const SOURCE_CODE_URL = "https://github.com/Nostuva/Nostuva";
export const SOURCE_LICENSE_NOTE =
  "Open source under the Mozilla Public License 2.0 (MPL-2.0).";

export async function openSourceCode(): Promise<void> {
  try {
    await openUrl(SOURCE_CODE_URL);
  } catch (value) {
    logError(`failed to open ${SOURCE_CODE_URL}: ${String(value)}`);
  }
}
