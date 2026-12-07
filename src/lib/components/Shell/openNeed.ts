import { openPlace } from "../Places/openPlace";
import type { StatusNeed } from "$lib/settings/needs";
import { pointDashboardRestoreAtScroll } from "$lib/utils/dashboardRestore";
import { modelDownloads } from "$lib/runes/modelDownloads.svelte";
import { updateStore } from "$lib/runes/updates.svelte";

export function openNeed(need: StatusNeed): Promise<unknown> {
  pointDashboardRestoreAtScroll();
  return openPlace(need.href);
}

export function fixNeed(need: StatusNeed): Promise<unknown> {
  if (need.id === "models") return modelDownloads.downloadModels();
  if (need.id === "update")
    return updateStore.canSelfUpdate
      ? updateStore.installAndRestart()
      : updateStore.openDownload();
  return openNeed(need);
}
