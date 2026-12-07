import { formatBytes } from "../../MemoryCard/documentProps";
import type { MemoryAttachment } from "$lib/types/memories";
import { formatDuration } from "../../../utils/voice";
import { formatDate } from "../../../utils/formatDate";
import type { Memory, MemoryDateSource } from "$lib/types/memories";

export function memoryDate(memory: Memory): number {
  return memory.date_at ?? memory.created_at;
}

export function memoryDateLabel(memory: Memory): string {
  return formatDate(memoryDate(memory), { year: "always" });
}

export function dateSourceNote(source: MemoryDateSource | undefined): string {
  if (source === "hand") return "Set by you";
  if (source === "capture") return "Detected from the file";
  return "Saved date";
}

function pad(value: number): string {
  return String(value).padStart(2, "0");
}

export function localIsoDate(ms: number): string {
  const date = new Date(ms);
  return `${String(date.getFullYear()).padStart(4, "0")}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}

export function moveToLocalDay(ms: number, iso: string): number {
  const [year, month, day] = iso.split("-").map(Number);
  const moved = new Date(ms);
  moved.setFullYear(year, month - 1, day);
  return moved.getTime();
}

const weekdays = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

export function detailDate(value: number | string, weekday = true): string {
  const date =
    typeof value === "string" ? new Date(value + "T12:00:00") : new Date(value);
  const formatted = formatDate(date, { year: "always" });
  return weekday && formatted
    ? `${weekdays[date.getDay()]} ${formatted}`
    : formatted;
}

export function detailDateTime(value: number): string {
  const time = new Date(value).toLocaleTimeString(undefined, {
    hour: "2-digit",
    minute: "2-digit",
  });
  return `${detailDate(value)}, ${time}`;
}

export function fileFormat(file?: MemoryAttachment): string {
  const extension = file?.original_name?.match(/\.([a-z0-9]{1,8})$/i)?.[1];
  const subtype = file?.mime_type.split("/")[1];
  if (subtype === "jpeg") return "JPEG";
  if (subtype === "quicktime") return "MOV";
  return (extension ?? subtype ?? "File").toUpperCase();
}

export function fileFacts(
  file?: MemoryAttachment,
  format = fileFormat(file),
): string {
  return file ? `${format} · ${formatBytes(file.byte_size)}` : "—";
}

export interface PlaybackFacts {
  memoryId: string;
  duration: number;
  width: number;
  height: number;
  voiceSource?: import("$lib/types/voice").VoiceSource;
  voiceCodec?: import("$lib/types/voice").VoiceCodec;
}

export function mediaLength(
  memory: Memory,
  playback?: PlaybackFacts,
): string | undefined {
  const duration =
    memory.voice?.duration_ms ??
    (playback?.memoryId === memory.id ? playback.duration : undefined);
  return duration != null && Number.isFinite(duration)
    ? formatDuration(duration)
    : undefined;
}

export function mediaSize(memory: Memory, playback?: PlaybackFacts) {
  const file = memory.attachments?.[0];
  const live = playback?.memoryId === memory.id ? playback : undefined;
  const width = file?.width || live?.width;
  const height = file?.height || live?.height;
  return width && height
    ? {
        dimensions: `${width} × ${height}`,
        megapixels: ((width * height) / 1e6).toFixed(1),
      }
    : null;
}

export function linkAddress(memory: Memory): string {
  return memory.source_url ?? "";
}

export function linkSite(memory: Memory): string {
  try {
    return new URL(linkAddress(memory)).hostname;
  } catch {
    return "";
  }
}
