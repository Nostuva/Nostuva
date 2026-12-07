export type ScheduleKind = "reminder" | "todo_reset";
export type ScheduleMode = "once" | "recurring";
export type ScheduleFreq = "weekly" | "monthly" | "yearly";
export type ScheduleTimeMode = "exact" | "random";
export type DaySection = "morning" | "afternoon" | "night";
export type ContentMode =
  "auto" | "media_thumbnail" | "note_excerpt" | "custom";
export type OccurrenceStatus = "pending" | "fired" | "cancelled";
export type ScheduleTargetScope = "memory" | "tasks";
export type RepeatUnit = "day" | "week" | "month" | "year";
export type MonthlyMode = "monthdays" | "nth_weekday";
export type EndMode = "never" | "date" | "count";

export interface ScheduleDayInput {
  weekday: number | null;
  month: number | null;
  monthday: number | null;
}

/** Payload for `upsert_memory_schedule` — matches Rust `UpsertMemoryScheduleInput`. */
export interface UpsertMemoryScheduleInput {
  id?: string;
  memoryId: string;
  kind: ScheduleKind;
  enabled?: boolean;
  mode: ScheduleMode;
  onceAt?: number | null;
  freq?: ScheduleFreq | null;
  timeMode?: ScheduleTimeMode | null;
  hour?: number | null;
  minute?: number | null;
  daySection?: DaySection | null;
  timezone?: string | null;
  contentMode?: ContentMode;
  customTitle?: string | null;
  customBody?: string | null;
  channel: string;
  actionSet?: string | null;
  targetScope?: ScheduleTargetScope;
  taskItemIds?: string[];
  days: ScheduleDayInput[];
  repeatUnit?: RepeatUnit | null;
  repeatInterval?: number | null;
  anchorAt?: number | null;
  monthlyMode?: MonthlyMode | null;
  nthWeek?: number | null;
  nthWeekday?: number | null;
  endMode?: EndMode | null;
  endAt?: number | null;
  endCount?: number | null;
  remindBeforeMinutes?: number | null;
}

/** Row returned from schedule Tauri commands (camelCase serde). */
export interface MemorySchedule {
  id: string;
  memoryId: string;
  kind: ScheduleKind;
  enabled: boolean;
  mode: ScheduleMode;
  onceAt: number | null;
  freq: ScheduleFreq | null;
  timeMode: ScheduleTimeMode | null;
  hour: number | null;
  minute: number | null;
  daySection: DaySection | null;
  timezone: string | null;
  contentMode: ContentMode;
  customTitle: string | null;
  customBody: string | null;
  channel: string;
  actionSet: string | null;
  horizonUntil: number | null;
  createdAt: number;
  updatedAt: number;
  days?: ScheduleDayInput[];
  repeatUnit: RepeatUnit | null;
  repeatInterval: number;
  anchorAt: number | null;
  monthlyMode: MonthlyMode | null;
  nthWeek: number | null;
  nthWeekday: number | null;
  endMode: EndMode;
  endAt: number | null;
  endCount: number | null;
  remindBeforeMinutes: number | null;
  targetScope: ScheduleTargetScope;
  taskItemIds: string[];
}

export interface ScheduleOccurrence {
  id: string;
  scheduleId: string;
  memoryId: string;
  kind: ScheduleKind;
  fireAt: number;
  status: OccurrenceStatus;
  attempts: number;
  lastError: string | null;
  createdAt: number;
}

export interface ResetSummary {
  targetScope: ScheduleTargetScope;
  matchedTaskCount: number;
  resetTaskCount: number;
  skippedTaskCount: number;
}
