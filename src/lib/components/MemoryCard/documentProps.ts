import type { Memory } from "$types";

export interface DocumentInfo {
  name: string;
  size?: number;
  mimeType?: string;
}

const KINDS: [string, (mime: string) => boolean][] = [
  ["PDF", mime => mime === "application/pdf"],
  [
    "Word",
    mime => mime.includes("wordprocessingml") || mime.includes("msword"),
  ],
  [
    "Excel",
    mime => mime.includes("spreadsheetml") || mime.includes("ms-excel"),
  ],
  [
    "PowerPoint",
    mime => mime.includes("presentationml") || mime.includes("ms-powerpoint"),
  ],
];

export function formatBytes(bytes: number): string {
  if (bytes === 0) return "0 B";
  const k = 1024;
  const sizes = ["B", "KB", "MB", "GB"];
  const i = Math.floor(Math.log(bytes) / Math.log(k));
  return parseFloat((bytes / Math.pow(k, i)).toFixed(1)) + " " + sizes[i];
}

function parsedPayload(payload: string | undefined) {
  if (!payload) return {};
  try {
    return JSON.parse(payload) ?? {};
  } catch {
    return {};
  }
}

export function documentInfo(
  memory: Pick<Memory, "title" | "payload_json" | "attachments">,
  fallbackName = "Document",
): DocumentInfo {
  const payload = parsedPayload(memory.payload_json);
  const file = memory.attachments?.[0];
  const size = payload.size ?? payload.byte_size;
  return {
    name:
      payload.name ||
      payload.original_name ||
      memory.title ||
      file?.original_name ||
      fallbackName,
    size: typeof size === "number" ? size : file?.byte_size,
    mimeType: payload.mime_type || payload.mimeType || file?.mime_type,
  };
}

export function documentMeta({ size, mimeType = "" }: DocumentInfo): string {
  const label = KINDS.find(([, matches]) => matches(mimeType))?.[0] ?? "File";
  return size === undefined ? label : `${label} · ${formatBytes(size)}`;
}

export function fileMeta({ size }: DocumentInfo): string {
  return size === undefined ? "File" : `File · ${formatBytes(size)}`;
}
