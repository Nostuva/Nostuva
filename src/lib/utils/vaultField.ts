import type { Memory, ProtectedMemoryCard } from "$lib/types";
import { memoryOfProtectedCard } from "./protectedMemory";

const MEDIA_TYPES: ReadonlySet<string> = new Set([
  "image",
  "video",
  "document",
  "voice",
  "audio",
  "file",
]);

interface NoteNode {
  type?: string;
  attrs?: Record<string, unknown>;
  content?: NoteNode[];
}

export function carriesMedia(card: ProtectedMemoryCard): boolean {
  return MEDIA_TYPES.has(card.type) || card.attachments.length > 0;
}

function loadsMedia(node: NoteNode): boolean {
  if (node.type === "image" || node.type === "fileAttachment") return true;
  return !!node.attrs && ("src" in node.attrs || "attachmentId" in node.attrs);
}

function withoutMedia(node: NoteNode): NoteNode | null {
  if (loadsMedia(node)) return null;
  if (!Array.isArray(node.content)) return node;
  const content = node.content
    .map(withoutMedia)
    .filter((child): child is NoteNode => child !== null);
  return { ...node, content };
}

export function textOnlyBody(body: string | undefined): string | undefined {
  if (!body) return undefined;
  try {
    const kept = withoutMedia(JSON.parse(body) as NoteNode);
    return kept ? JSON.stringify(kept) : undefined;
  } catch {
    return undefined;
  }
}

export function vaultFieldMemories(
  cards: readonly ProtectedMemoryCard[],
): Memory[] {
  return cards
    .filter(card => !carriesMedia(card))
    .map(card => {
      const memory = memoryOfProtectedCard(card);
      return {
        ...memory,
        body: textOnlyBody(memory.body),
        payload_json: undefined,
        attachments: [],
      };
    });
}
