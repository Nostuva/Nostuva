import { invoke } from "@tauri-apps/api/core";

export function setSpaceDashboardVisibility(spaceId: string, hidden: boolean) {
  return invoke<void>("set_space_dashboard_visibility", { spaceId, hidden });
}

export function listDashboardHiddenMemoryIds() {
  return invoke<string[]>("list_dashboard_hidden_memory_ids");
}

/** The id behind a `?space=<slug>` scope; null when no ordinary space has it. */
export function spaceIdForSlug(slug: string) {
  return invoke<string | null>("space_id_for_slug", { slug });
}

export function setSpaceBackdrop(spaceId: string, backdrop: string) {
  return invoke<void>("set_space_backdrop", { spaceId, backdrop });
}
