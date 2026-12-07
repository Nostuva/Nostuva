import { warn } from "@tauri-apps/plugin-log";
import { listMemorySchedules } from "$lib/commands/schedules";
import type { MemorySchedule } from "$types";

function createTaskSchedulesStore() {
  let memoryId = $state<string | null>(null);
  let schedules = $state<MemorySchedule[]>([]);

  const taskScheduleMap = $derived.by(() => {
    const map = new Map<string, MemorySchedule>();
    for (const schedule of schedules) {
      if (!schedule.enabled || schedule.targetScope !== "tasks") continue;
      for (const taskId of schedule.taskItemIds) {
        map.set(taskId, schedule);
      }
    }
    return map;
  });

  const memoryScopeSchedule = $derived(
    schedules.find(s => s.enabled && s.targetScope === "memory") ?? null,
  );

  async function load(forMemoryId: string) {
    memoryId = forMemoryId;
    try {
      schedules = await listMemorySchedules(forMemoryId);
    } catch (error) {
      const details = error instanceof Error ? error.message : String(error);
      void warn(
        `Failed to load schedules for memory ${forMemoryId}: ${details}`,
      );
      schedules = [];
    }
  }

  function seed(forMemoryId: string, initial: MemorySchedule[]) {
    memoryId = forMemoryId;
    schedules = initial;
  }

  function reset() {
    memoryId = null;
    schedules = [];
  }

  function scheduleForTask(taskId: string): MemorySchedule | null {
    return taskScheduleMap.get(taskId) ?? memoryScopeSchedule;
  }

  function isTaskRepeatConfigured(taskId: string): boolean {
    return scheduleForTask(taskId)?.kind === "todo_reset";
  }

  return {
    get memoryId() {
      return memoryId;
    },
    get schedules() {
      return schedules;
    },
    get memoryScopeSchedule() {
      return memoryScopeSchedule;
    },
    get hasMemoryScopeSchedule() {
      return memoryScopeSchedule !== null;
    },
    load,
    seed,
    reset,
    scheduleForTask,
    isTaskRepeatConfigured,
  };
}

export const taskSchedulesStore = createTaskSchedulesStore();
