export type FileGlyph = "pdf" | "archive" | "document";

export function formatFileSize(bytes: number): string {
  if (!bytes) return "0 B";
  const units = ["B", "KB", "MB", "GB"];
  const index = Math.min(
    units.length - 1,
    Math.floor(Math.log(bytes) / Math.log(1024)),
  );
  return `${parseFloat((bytes / Math.pow(1024, index)).toFixed(1))} ${units[index]}`;
}

export function fileGlyph(mime: string): FileGlyph {
  if (mime.includes("pdf")) return "pdf";
  if (/zip|tar|rar|7z|gzip|archive/.test(mime)) return "archive";
  return "document";
}

export function fileTypeLabel(mime: string): string {
  const [, subtype] = mime.split("/");
  if (!subtype) return mime;
  const plain = subtype.replace(/^x-/, "").replace(/^vnd\./, "");
  if (plain.includes("pdf")) return "PDF";
  if (plain.includes("zip")) return "ZIP";
  if (plain.includes("word")) return "Word";
  if (plain.includes("excel") || plain.includes("sheet")) return "Excel";
  if (plain.includes("powerpoint") || plain.includes("presentation"))
    return "PowerPoint";
  return plain.toUpperCase().slice(0, 10);
}

export function playableKind(mime: string): "audio" | "video" | null {
  if (mime.startsWith("audio/")) return "audio";
  if (mime.startsWith("video/")) return "video";
  return null;
}
