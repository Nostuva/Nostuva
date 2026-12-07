import { readText } from "@tauri-apps/plugin-clipboard-manager";
import { warn } from "@tauri-apps/plugin-log";
import { savableUrl } from "./savableUrl";

export async function clipboardUrl(): Promise<string> {
  try {
    return savableUrl((await readText()) ?? "") ?? "";
  } catch (error) {
    void warn(`Clipboard could not be read for a link: ${String(error)}`);
    return "";
  }
}
