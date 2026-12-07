import { SvelteSet } from "svelte/reactivity";
import type { ScheduleTargetScope } from "$types";

function createTaskSelection() {
  let active = $state(false);
  let memoryId = $state<string | null>(null);
  let configOpen = $state(false);
  let configScope = $state<ScheduleTargetScope>("tasks");
  const selectedIds = new SvelteSet<string>();

  function enter(forMemoryId: string, taskId: string) {
    memoryId = forMemoryId;
    active = true;
    selectedIds.add(taskId);
  }

  function toggle(taskId: string) {
    if (selectedIds.has(taskId)) {
      selectedIds.delete(taskId);
      if (selectedIds.size === 0 && !configOpen) clear();
    } else {
      selectedIds.add(taskId);
    }
  }

  function clear() {
    active = false;
    memoryId = null;
    configOpen = false;
    selectedIds.clear();
  }

  function openConfig(forMemoryId: string, scope: ScheduleTargetScope) {
    memoryId = forMemoryId;
    configScope = scope;
    configOpen = true;
  }

  function closeConfig() {
    configOpen = false;
  }

  return {
    get active() {
      return active;
    },
    get memoryId() {
      return memoryId;
    },
    get configOpen() {
      return configOpen;
    },
    get configScope() {
      return configScope;
    },
    selectedIds,
    enter,
    toggle,
    clear,
    openConfig,
    closeConfig,
  };
}

export const taskSelection = createTaskSelection();
