import { WAITING_FOR_WIFI } from "$lib/network/copy";
import type { UpdateStatus } from "$runes";

export interface UpdateTextInput {
  status: UpdateStatus;
  version: string | undefined;
  waiting: boolean;
  canCheck: boolean;
}

export function updateStatusText(input: UpdateTextInput): string {
  switch (input.status) {
    case "checking":
      return "Checking for updates…";
    case "available":
      return `Version ${input.version} available`;
    case "up-to-date":
      return "Up to date";
    case "downloading":
      return input.waiting ? WAITING_FOR_WIFI : "Downloading…";
    case "installing":
      return "Installing…";
    case "error":
      return "Couldn't check for updates";
    default:
      return input.canCheck ? "" : "Updates are installed manually";
  }
}
