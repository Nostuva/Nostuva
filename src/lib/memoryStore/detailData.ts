import type { AutoTag, TagMeta } from "$lib/db/tags";
import type { TodoMeta } from "$lib/db/todos";
import type { CounterEntry, CounterMeta, Memory, MemorySchedule } from "$types";

export interface DetailData {
  memory: Memory;
  tags: string[];
  tagMetas: Record<string, TagMeta | null>;
  autoTags: AutoTag[];
  todoMeta: TodoMeta | null;
  schedules: MemorySchedule[];
  counterMeta: CounterMeta | null;
  counterEntries: CounterEntry[];
  memories?: Memory[] | null;
  /** Every result of the search the detail was opened from (layout data). */
  memoryIds?: readonly string[] | null;
}
