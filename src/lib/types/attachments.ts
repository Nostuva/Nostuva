export interface Attachment {
  id: string;
  content_hash: string;
  mime_type: string;
  byte_size: number;
  width: number | null;
  height: number | null;
  original_name: string | null;
  storage_relpath: string;
  created_at: number;
  held_by?: string[];
}

export interface AttachmentThumb {
  attachment_id: string;
  mime_type: string;
  byte_size: number;
  width: number | null;
  height: number | null;
  storage_relpath: string;
}

export interface CreateAttachmentInput {
  content_hash: string;
  mime_type: string;
  byte_size: number;
  original_name?: string;
  storage_relpath: string;
}

/**
 * Result from the attachments_ingest Tauri command
 */
export interface IngestResult {
  attachment_id: string;
  hash: string;
  mime_type: string;
  byte_size: number;
  width?: number;
  height?: number;
  /** Only present if createMemory was true */
  memory_id?: string;
}

/**
 * Input for the attachments_ingest Tauri command
 */
export interface IngestInput {
  bytes: number[];
  originalName?: string;
  mimeType: string;
  createMemory: boolean;
}
