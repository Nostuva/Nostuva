import type { Memory } from "./memories";

export interface SpaceMemory {
  id: string;
  type: string;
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
}

export interface Space {
  id: string;
  name: string | null;
  slug: string;
  query_string: string;
  is_automatic?: number;
  backdrop?: string;
  icon: string | null;
  image_attachment_id: string | null;
  hide_from_dashboard?: number;
  memory_count: number;
  locked_tag_count?: number;
  created_at: number;
  updated_at: number;
}

export interface SpaceSummary extends Space {}

export interface SpaceDetail extends Space {
  locked_tags: string[];
  memories: Memory[];
}

export interface CreateSpaceInput {
  name?: string;
  backdrop?: string;
  memory_ids?: string[];
}

/** Minimal metadata for a locked space revealed after a correct password entry.
 *  Contains no decrypted content — only enough for the UI to display add-target choices. */
export interface LockedSpaceCandidate {
  id: string;
  slug: string;
  name: string | null;
  icon: string | null;
  image_attachment_id: string | null;
  memory_count: number;
}
