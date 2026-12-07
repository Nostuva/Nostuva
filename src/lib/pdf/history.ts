import { sha256 } from "@noble/hashes/sha2.js";
import type { PdfAnnotationLayer } from "./annotations";

export const HISTORY_STEPS = 50;
const HISTORY_CHARS = 32 * 1024 * 1024;
const MODIFICATION_DATE = /\(D:\d{14}[^)]*\)/g;

interface Entry {
  id: number;
  layer: PdfAnnotationLayer;
  pdf: string;
  shapes: string;
}

export interface HistoryStep {
  layer: PdfAnnotationLayer;
  pdfChanged: boolean;
}

export const EMPTY_LAYER: PdfAnnotationLayer = {
  format: 1,
  pdfDeltaBase64: "",
  shapes: [],
};

let nextId = 0;

function skipString(text: string, from: number): number {
  if (text[from] === "<") {
    const end = text.indexOf(">", from);
    return end < 0 ? text.length : end + 1;
  }
  let depth = 0;
  for (let at = from; at < text.length; at++) {
    if (text[at] === "\\") at += 1;
    else if (text[at] === "(") depth += 1;
    else if (text[at] === ")" && --depth === 0) return at + 1;
  }
  return text.length;
}

function maskTrailerId(text: string): string {
  let out = "";
  let from = 0;
  for (let at = text.indexOf("/ID"); at >= 0; at = text.indexOf("/ID", from)) {
    let cursor = at + 3;
    while (/\s/.test(text[cursor] ?? "")) cursor += 1;
    if (text[cursor] !== "[") {
      out += text.slice(from, cursor);
      from = cursor;
      continue;
    }
    cursor += 1;
    for (;;) {
      while (/\s/.test(text[cursor] ?? "")) cursor += 1;
      if (text[cursor] === "(" || text[cursor] === "<")
        cursor = skipString(text, cursor);
      else break;
    }
    out += `${text.slice(from, at)}/ID []`;
    from = text[cursor] === "]" ? cursor + 1 : cursor;
  }
  return out + text.slice(from);
}

export function pdfFingerprint(layer: PdfAnnotationLayer): string {
  const text = maskTrailerId(
    atob(layer.pdfDeltaBase64).replace(MODIFICATION_DATE, "(D:)"),
  );
  const bytes = new Uint8Array(text.length);
  for (let index = 0; index < text.length; index++)
    bytes[index] = text.charCodeAt(index);
  const digest = sha256(bytes);
  return Array.from(digest, byte => byte.toString(16).padStart(2, "0")).join(
    "",
  );
}

function entryOf(layer: PdfAnnotationLayer): Entry {
  return {
    id: nextId++,
    layer,
    pdf: pdfFingerprint(layer),
    shapes: JSON.stringify(layer.shapes),
  };
}

function copyOf(layer: PdfAnnotationLayer): PdfAnnotationLayer {
  return { ...layer, shapes: layer.shapes.map(shape => ({ ...shape })) };
}

export function createPdfHistory(base: PdfAnnotationLayer = EMPTY_LAYER) {
  let entries = [entryOf(copyOf(base))];
  let index = 0;

  function weight() {
    return entries.reduce(
      (sum, entry) => sum + entry.layer.pdfDeltaBase64.length,
      0,
    );
  }

  function trim() {
    while (
      entries.length > 1 &&
      (entries.length > HISTORY_STEPS || weight() > HISTORY_CHARS)
    ) {
      entries.shift();
      index -= 1;
    }
  }

  function move(direction: 1 | -1): HistoryStep | null {
    const to = index + direction;
    if (to < 0 || to >= entries.length) return null;
    const from = entries[index];
    index = to;
    return {
      layer: copyOf(entries[to].layer),
      pdfChanged: from.pdf !== entries[to].pdf,
    };
  }

  return {
    get canUndo() {
      return index > 0;
    },
    get canRedo() {
      return index < entries.length - 1;
    },
    get currentId() {
      return entries[index].id;
    },
    record(layer: PdfAnnotationLayer): boolean {
      const next = entryOf(copyOf(layer));
      const current = entries[index];
      if (next.pdf === current.pdf && next.shapes === current.shapes)
        return false;
      entries = [...entries.slice(0, index + 1), next];
      index = entries.length - 1;
      trim();
      return true;
    },
    undo: () => move(-1),
    redo: () => move(1),
  };
}

export type PdfHistory = ReturnType<typeof createPdfHistory>;
