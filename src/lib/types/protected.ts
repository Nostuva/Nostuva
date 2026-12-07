import type { CounterKind } from "./counters";
import type { VoiceMeta } from "./voice";

export interface ProtectedSessionSummary {
  space_id: string;
  slug: string;
  name: string | null;
  icon: string | null;
  epoch: number;
  memory_count: number;
}

export interface ProtectedAttachment {
  id: string;
  thumbnail_id: string | null;
  content_hash: string;
  mime_type: string;
  byte_size: number;
  width: number | null;
  height: number | null;
  original_name: string | null;
  created_at: number;
}

export interface ProtectedCounter {
  kind: CounterKind;
  start_date: string;
  target_date: string | null;
  total_count: number;
  days_count: number;
  current_streak: number;
  best_streak: number;
  last_increment_date: string | null;
  timezone: string | null;
  text_color: string | null;
  glow_color: string | null;
  scene: string | null;
  continue_as_since: number;
  origin_kind: CounterKind | null;
  origin_start_date: string | null;
  origin_target_date: string | null;
  converted_at: number | null;
  created_at: number;
  updated_at: number;
}

export interface ProtectedVoice {
  duration_ms: number;
  sample_rate: number;
  channels: number;
  codec: VoiceMeta["codec"];
  source: VoiceMeta["source"];
  transcript: string | null;
  transcript_status: VoiceMeta["transcript_status"];
  waveform: string | null;
  created_at: number;
  updated_at: number;
}

export interface ProtectedMemoryCard {
  id: string;
  type: string;
  title: string | null;
  body: string | null;
  description: string | null;
  source_url: string | null;
  source_kind: string | null;
  payload_json: string | null;
  created_at: number;
  updated_at: number;
  is_pinned: number;
  attachments: ProtectedAttachment[];
  colors: { hex: string; weight: number }[];
  has_conflict: boolean;
  media_unreadable: boolean;
  counter: ProtectedCounter | null;
  counter_entries: ProtectedCounterEntry[];
  voice: ProtectedVoice | null;
  task_items: ProtectedTaskItem[];
}

export interface ProtectedSpaceView {
  id: string;
  slug: string;
  name: string | null;
  icon: string | null;
  image_media_id: string | null;
  backdrop?: string | null;
  locked_tags: string[];
  query_string?: string | null;
  epoch: number;
  created_at: number;
  updated_at: number;
  unreadable_blobs: number;
  tags: ProtectedTagDescriptor[];
  memories: ProtectedMemoryCard[];
  trashed_count: number;
}

export interface ProtectedTagDescriptor {
  tag_key: string;
  tag_name: string;
  color: string | null;
  icon: string | null;
}

export interface ProtectedTrashedMemory {
  card: ProtectedMemoryCard;
  deleted_at: number;
}

export interface ProtectedSearchHit {
  memory: ProtectedMemoryCard;
  score: number;
}

export interface ProtectedTaskItem {
  id: string;
  position: number;
  text: string | null;
  state: "pending" | "completed" | "canceled";
  comment: string | null;
  deleted_at: number | null;
}

export interface ProtectedCounterEntry {
  id: string;
  entry_date: string;
  increment_count: number;
  note: string | null;
  created_at: number;
  updated_at: number;
}

export interface ProtectedMemoryRecord {
  id: string;
  kind: string;
  title: string | null;
  body: string | null;
  description: string | null;
  source_url: string | null;
  source_kind: string | null;
  payload_json: string | null;
  is_pinned: boolean;
  created_at: number;
  updated_at: number;
  deleted_at: number | null;
  date_at: number;
  date_source: "saved" | "capture" | "hand";
}

export interface ProtectedFileRecord {
  content_hash: string;
  mime_type: string;
  byte_size: number;
  original_name: string | null;
}

export interface ProtectedAggregate {
  memory: ProtectedMemoryRecord;
  tags: {
    tag_key: string;
    tag_name: string | null;
    added_by: "user" | "auto";
    explicit: boolean;
    confidence: number | null;
    source: string | null;
  }[];
  files: ProtectedFileRecord[];
  attachments: { content_hash: string; position: number | null }[];
  task_items: ProtectedTaskItem[];
  counter: {
    kind: string;
    start_date: string;
    target_date: string | null;
    total_count: number;
    current_streak: number;
    best_streak: number;
  } | null;
  counter_entries: ProtectedCounterEntry[];
  voice: {
    duration_ms: number;
    transcript: string | null;
    transcript_status: string;
  } | null;
  schedules: {
    id: string;
    kind: string;
    enabled: boolean;
    once_at: number | null;
    custom_title: string | null;
  }[];
  todo?: {
    last_reset_at: number | null;
    created_at: number;
    updated_at: number;
  } | null;
  [field: string]: unknown;
}

export interface ProtectedMemoryDetail {
  head_ids?: string[];
  card: ProtectedMemoryCard;
  tag_names: Record<string, string>;
  space_epoch: number;
  aggregate: ProtectedAggregate;
}

export interface ProtectedUpload {
  uploadId: string;
  contentHash?: string;
  captureDate?: number;
}

export interface ProtectedNewCounter {
  kind: CounterKind;
  startDate: string;
  targetDate: string | null;
  timezone: string | null;
  scene: string | null;
}

export interface ProtectedNewMemory {
  kind: "note" | "todo" | "link" | "file" | "counter";
  counter?: ProtectedNewCounter;
  title?: string;
  body?: string;
  description?: string;
  sourceUrl?: string;
  tags?: string[];
  taskTexts?: string[];
  files?: ProtectedUpload[];
  captureDate?: number;
}

export interface ProtectedWriteResult {
  memoryIds: string[];
  memoryCount: number | null;
  headIds?: string[];
  removedExplicit?: string[];
}

export interface ProtectedMovedMemory {
  oldId: string;
  newId: string;
}
