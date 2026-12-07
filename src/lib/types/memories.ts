import type { TagMeta, AutoTag } from "$lib/db/tags";
import type { TodoMeta } from "$lib/db/todos";
import type { CounterEntry, CounterMeta } from "./counters";
import type { Attachment } from "./attachments";
import type { VoiceMeta } from "./voice";
import type { MemoryPersistenceController } from "$lib/utils/memoryPersistence.svelte";

export interface MemoryColor {
  hex: string;
  weight: number;
}

export type MemoryType =
  "note" | "link" | "image" | "video" | "file" | "voice" | "counter";

export type MemoryAttachment = Omit<Attachment, "storage_relpath"> & {
  storage_relpath?: string;
  thumbnail_id?: string | null;
};

export interface MemoryCounter {
  meta: CounterMeta;
  entries: CounterEntry[];
}

export type MemoryDateSource = "saved" | "capture" | "hand";

export interface Memory {
  id: string;
  type: MemoryType | string;
  title?: string;
  body?: string;
  description?: string;
  source_url?: string;
  source_kind?: string;
  payload_json?: string;
  created_at: number;
  updated_at: number;
  deleted_at?: number;
  is_pinned?: number;
  date_at?: number;
  date_source?: MemoryDateSource;
  attachments?: MemoryAttachment[];
  colors?: MemoryColor[];
  counter?: MemoryCounter;
  voice?: VoiceMeta;
  /**
   * A plain card row's voice length and waveform, read with the row so a
   * screen of voice cards makes no query per card.
   */
  voice_card?: VoiceCardMeta | null;
}

export type VoiceCardMeta = Pick<VoiceMeta, "duration_ms" | "waveform">;

export interface CreateMemoryInput {
  type: MemoryType | string;
  title?: string;
  body?: string;
  description?: string;
  source_url?: string;
  source_kind?: string;
  payload_json?: string;
}

export interface UpdateMemoryInput {
  title?: string;
  body?: string;
  description?: string;
  source_url?: string;
  source_kind?: string;
  payload_json?: string;
}

export interface MemoryDetailProps {
  memory: Memory;
  tags: string[];
  tagMetas: Record<string, TagMeta | null>;
  autoTags: AutoTag[];
  todoMeta: TodoMeta | null;
  persistence?: MemoryPersistenceController;
}

export interface CounterDockActions {
  isPinned: boolean;
  isPinning: boolean;
  infoOpen: boolean;
  onTogglePin: () => void;
  onInfo: () => void;
}

export interface CounterDetailProps extends MemoryDetailProps {
  counterMeta: CounterMeta;
  counterEntries: CounterEntry[];
  dock?: CounterDockActions;
}
