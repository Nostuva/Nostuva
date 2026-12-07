import Database from "@tauri-apps/plugin-sql";
import { error as logError } from "@tauri-apps/plugin-log";

let dbInstance: Database | null = null;
let dbLoadError: string | null = null;

function toErrorMessage(value: unknown): string {
  return value instanceof Error ? value.message : String(value);
}

export async function getDb(): Promise<Database> {
  if (!dbInstance) {
    try {
      dbInstance = await Database.load("sqlite:memories.db");
      dbLoadError = null;
    } catch (e) {
      dbLoadError = toErrorMessage(e);
      logError(`Failed to load SQLite database: ${dbLoadError}`);
      throw e;
    }
  }
  return dbInstance;
}

export function getDbLoadError(): string | null {
  return dbLoadError;
}

export { listTagsByPrefix } from "./tags";

export {
  getAttachment,
  getAttachmentByHash,
  deleteAttachment,
  listAttachments,
  getThumbsForAttachment,
  getAttachmentsForMemory,
  getMemoryTypeFromMime,
} from "./attachments/methods";

export {
  getMemoryWithAttachments,
  createMemory,
  updateMemory,
  listMemoriesWithAttachments,
  listMemoryCards,
  listMemoryIndex,
  listRecentMemoryCards,
  type MemoryIndexRow,
} from "./memories/methods";

export {
  listSpaces,
  createSpace,
  deleteSpace,
  updateSpaceMeta,
  updateSpaceVisuals,
  addMemoriesToSpace,
  listMemorySpaceIds,
  removeMemoryFromSpace,
  setLockedTags,
  getSpace,
  lockSpace,
  resolveLockedSpacesByPassword,
  addMemoriesToLockedSpace,
} from "./spaces/methods";

export {
  ensureTodoMeta,
  getTodoMeta,
  getTodoResetEvents,
  getTodoResetEventTasks,
  listTodoMemories,
  listTaskItems,
  listMemoryTaskItems,
} from "./todos";
export type {
  TodoMeta,
  TodoResetEvent,
  TodoResetEventTask,
  TodoMemoryRow,
  TaskItemRow,
  TaskState,
  ResetSummary,
  ResetTargetScope,
  ResetSource,
  TodoMemoryFilter,
  TaskItemFilter,
} from "./todos";

export {
  createCounter,
  getCounterMeta,
  getCounterEntries,
  getCounterEntryForDate,
  incrementCounter,
  setCounterDayNote,
  updateCounterMeta,
  computeCounterValue,
  computeStreaks,
  isManualCounterKind,
} from "./counters";

export {
  getVoiceMeta,
  updateVoiceMeta,
  setVoiceTranscript,
} from "./voiceNotes";

export type {
  Space,
  SpaceDetail,
  SpaceMemory,
  CreateSpaceInput,
  LockedSpaceCandidate,
} from "$lib/types";
