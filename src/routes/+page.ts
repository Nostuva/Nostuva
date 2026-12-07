import { listDashboardHiddenMemoryIds } from "$lib/commands/spaces";
import { listSpaces } from "$lib/db";
import { settleMemoryWrites } from "$lib/utils/memoryWrites";
import { error as logError } from "@tauri-apps/plugin-log";
import type { PageLoad } from "./$types";

export const load: PageLoad = async ({ depends }) => {
  depends("spaces:list");
  depends("memories:list");
  await settleMemoryWrites();

  try {
    const [spaces, dashboardHiddenMemoryIds] = await Promise.all([
      listSpaces(),
      listDashboardHiddenMemoryIds(),
    ]);

    return {
      spaces,
      dashboardHiddenMemoryIds,
      spacesDatabaseError: null,
    };
  } catch (e) {
    const message = e instanceof Error ? e.message : String(e);
    logError(`Failed to load spaces: ${message}`);

    return {
      spaces: [],
      dashboardHiddenMemoryIds: [],
      spacesDatabaseError: message,
    };
  }
};
