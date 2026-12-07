import type { Memory, MemoryAttachment } from "$types";

const MIN_RATIO = 0.8;
const MAX_RATIO = 1.6;
const DEFAULT_RATIO = 4 / 3;

export function mediaRatio(memory: Pick<Memory, "attachments">): string {
  const { width, height } = memory.attachments?.[0] ?? {};
  if (!width || !height) return String(DEFAULT_RATIO);
  return String(Math.min(MAX_RATIO, Math.max(MIN_RATIO, width / height)));
}

export function externalMediaSource(
  memory: Pick<Memory, "source_url" | "payload_json">,
): string | null {
  if (memory.source_url) return memory.source_url;
  if (!memory.payload_json) return null;
  try {
    const payload = JSON.parse(memory.payload_json);
    return payload.url || payload.path || null;
  } catch {
    return null;
  }
}

export function hasStoredThumbnail(
  attachment: Pick<MemoryAttachment, "held_by"> | undefined,
  insideProtectedScope: boolean,
): boolean {
  return !!attachment && !insideProtectedScope && !attachment.held_by?.length;
}

export interface Size {
  w: number;
  h: number;
}

export function placeholderBox(
  stored: { width?: number | null; height?: number | null } | undefined,
  thumbnail: Size,
  room: Size,
): Size | null {
  if (!stored?.width || !stored.height || !thumbnail.w || !thumbnail.h)
    return null;
  const long = Math.max(stored.width, stored.height);
  const short = Math.min(stored.width, stored.height);
  const portrait = thumbnail.h > thumbnail.w;
  const natural = portrait ? { w: short, h: long } : { w: long, h: short };
  const scale = Math.min(1, room.w / natural.w, room.h / natural.h);
  return { w: natural.w * scale, h: natural.h * scale };
}

export function fitInto(shape: Size, room: Size): Size | null {
  if (!shape.w || !shape.h || !room.w || !room.h) return null;
  const scale = Math.min(room.w / shape.w, room.h / shape.h);
  return { w: shape.w * scale, h: shape.h * scale };
}
