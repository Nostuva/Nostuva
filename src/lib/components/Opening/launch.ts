import { warn } from "@tauri-apps/plugin-log";
import { claimOpening } from "../../commands/launch";
import { SEARCH_PARAM } from "../../utils/searchQuery";

interface LaunchUrl {
  pathname: string;
  searchParams: { has(name: string): boolean };
}

interface LaunchBridge {
  reason(): string;
}

function describe(error: unknown) {
  return error instanceof Error ? error.message : String(error);
}

function replayRequested(url: LaunchUrl) {
  return import.meta.env.DEV && url.searchParams.has("opening");
}

function nativeLaunchReason() {
  const bridge = (window as Window & { NostuvaLaunch?: LaunchBridge })
    .NostuvaLaunch;
  return bridge?.reason() ?? "";
}

export function aimsAtDestination(url: LaunchUrl, nativeReason = "") {
  return (
    nativeReason !== "" ||
    url.pathname !== "/" ||
    url.searchParams.has("space") ||
    url.searchParams.has(SEARCH_PARAM)
  );
}

export async function shouldPlayOpening(url: LaunchUrl): Promise<boolean> {
  if (replayRequested(url)) return true;
  try {
    const firstOfProcess = await claimOpening();
    return firstOfProcess && !aimsAtDestination(url, nativeLaunchReason());
  } catch (error) {
    void warn(`Failed to claim the opening: ${describe(error)}`);
    return false;
  }
}
