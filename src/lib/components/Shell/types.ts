import type { SpaceDetail } from "$lib/db";

export type ShellContext =
  { kind: "library" } | { kind: "space"; space: SpaceDetail };

export type PanelName = "scope" | "capture" | "lotus";

export const CAPTURE_STARTS = [
  { id: "note", label: "New note", glyph: "pencil" },
  { id: "photo", label: "Take photo", glyph: "camera" },
  { id: "video", label: "Record video", glyph: "video" },
  { id: "file", label: "Add a file", glyph: "file" },
  { id: "link", label: "Save link", glyph: "link" },
  { id: "counter", label: "New counter", glyph: "counter" },
  { id: "voice", label: "Voice", glyph: "mic" },
] as const;

export type CaptureId = (typeof CAPTURE_STARTS)[number]["id"];

export interface CaptureStarter {
  start(id: CaptureId): void;
}
