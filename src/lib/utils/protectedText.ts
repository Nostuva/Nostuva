import { maskVeilsInJson } from "../components/Note/extensions/veil/preview";
import type { ProtectedMemoryCard } from "$lib/types";

type DocNode = {
  type?: string;
  text?: string;
  content?: DocNode[];
};

const BLOCK_TYPES = new Set([
  "paragraph",
  "heading",
  "listItem",
  "taskItem",
  "blockquote",
  "codeBlock",
  "tableRow",
]);

function collect(node: DocNode, out: string[]): void {
  if (typeof node.text === "string") out.push(node.text);
  for (const child of node.content ?? []) collect(child, out);
  if (node.type && BLOCK_TYPES.has(node.type)) out.push("\n");
}

export function plainTextOfBody(body: string | null | undefined): string {
  if (!body) return "";
  try {
    const parsed: unknown = JSON.parse(body);
    if (parsed && typeof parsed === "object") {
      const out: string[] = [];
      collect(maskVeilsInJson(parsed as DocNode), out);
      return out
        .join("")
        .replace(/\n{3,}/g, "\n\n")
        .trim();
    }
  } catch {
    return body;
  }
  return body;
}

export function protectedMemoryTitle(memory: ProtectedMemoryCard): string {
  const title = memory.title?.trim();
  if (title) return title;
  const firstLine = plainTextOfBody(memory.body).split("\n")[0]?.trim();
  return firstLine || memory.attachments[0]?.original_name || memory.type;
}
