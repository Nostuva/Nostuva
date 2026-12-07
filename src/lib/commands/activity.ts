import { invoke } from "@tauri-apps/api/core";
import type { ActivityEvent } from "$lib/activity/model";

export function listRunningActivity(): Promise<
  { id: string; startedAt: number }[]
> {
  return invoke("list_running_activity");
}

export function loadActivityHistory(): Promise<{
  history: ActivityEvent[];
  pending: ActivityEvent[];
}> {
  return invoke("load_activity_history");
}

export function saveActivityHistory(
  events: ActivityEvent[],
  pending: ActivityEvent[],
): Promise<void> {
  return invoke("save_activity_history", { events, pending });
}
