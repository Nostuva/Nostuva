import { type as getOsType } from "@tauri-apps/plugin-os";

export const overlayTitlebar = getOsType() === "macos";
