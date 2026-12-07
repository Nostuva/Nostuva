import { invoke } from "@tauri-apps/api/core";
import type {
  MemorySchedule,
  ResetSummary,
  ScheduleOccurrence,
  UpsertMemoryScheduleInput,
} from "$lib/types/schedules";

export async function upsertMemorySchedule(
  input: UpsertMemoryScheduleInput,
): Promise<MemorySchedule> {
  return invoke("upsert_memory_schedule", { input });
}

export async function deleteMemorySchedule(scheduleId: string): Promise<void> {
  return invoke("delete_memory_schedule", { scheduleId });
}

export async function setScheduleEnabled(
  scheduleId: string,
  enabled: boolean,
): Promise<void> {
  return invoke("set_schedule_enabled", { scheduleId, enabled });
}

export async function listMemorySchedules(
  memoryId: string,
): Promise<MemorySchedule[]> {
  return invoke("list_memory_schedules", { memoryId });
}

export async function listOccurrencesInRange(options: {
  memoryId?: string;
  from: number;
  to: number;
}): Promise<ScheduleOccurrence[]> {
  return invoke("list_occurrences_in_range", {
    memoryId: options.memoryId,
    from: options.from,
    to: options.to,
  });
}

export async function triggerTodoReset(
  memoryId: string,
  taskItemIds?: string[],
): Promise<ResetSummary> {
  return invoke("trigger_todo_reset", { memoryId, taskItemIds });
}

export async function syncMemoryTasks(memoryId: string): Promise<void> {
  return invoke("sync_memory_tasks", { memoryId });
}
