import {
  VEIL_DECOY_NODE,
  VEIL_MARK,
} from "../../Note/extensions/veil/constants";

export interface VisibleNote {
  paragraphs: string[];
  length: number;
}

type JsonNode = {
  type?: unknown;
  text?: unknown;
  marks?: unknown;
  content?: unknown;
};

const CONTAINERS = new Set([
  "doc",
  "paragraph",
  "heading",
  "blockquote",
  "bulletList",
  "orderedList",
  "listItem",
  "taskList",
  "taskItem",
  "table",
  "tableRow",
  "tableCell",
  "tableHeader",
  "codeBlock",
]);

function characterCount(text: string): number {
  return Array.from(text).length;
}

function hasVeilMark(marks: unknown): boolean {
  return (
    Array.isArray(marks) &&
    marks.some(
      mark =>
        mark !== null &&
        typeof mark === "object" &&
        (mark as { type?: unknown }).type === VEIL_MARK,
    )
  );
}

function validMarks(marks: unknown): boolean {
  return (
    marks === undefined ||
    (Array.isArray(marks) &&
      marks.every(
        mark =>
          mark !== null &&
          typeof mark === "object" &&
          typeof (mark as { type?: unknown }).type === "string",
      ))
  );
}

function readInline(node: JsonNode, output: string[]): boolean {
  if (!validMarks(node.marks) || hasVeilMark(node.marks)) return true;
  if (node.type === VEIL_DECOY_NODE) return true;
  if (node.type === "text") {
    if (typeof node.text !== "string" || node.content !== undefined)
      return false;
    output.push(node.text);
    return true;
  }
  if (node.type === "hardBreak") {
    if (node.content !== undefined) return false;
    output.push("\n");
    return true;
  }
  if (node.type === "paragraph" || node.type === "heading") {
    return readBlock(node, output);
  }
  return true;
}

function readBlock(node: JsonNode, output: string[]): boolean {
  if (!validMarks(node.marks) || hasVeilMark(node.marks)) return true;
  if (node.type === VEIL_DECOY_NODE) return true;
  if (node.type === "text" || node.type === "hardBreak") {
    return readInline(node, output);
  }
  if (typeof node.type !== "string" || !CONTAINERS.has(node.type)) return true;
  if (node.content === undefined) return node.type !== "doc";
  if (!Array.isArray(node.content)) return false;
  for (const child of node.content) {
    if (child === null || typeof child !== "object" || Array.isArray(child)) {
      return false;
    }
    if (!readBlock(child as JsonNode, output)) return false;
  }
  return true;
}

function paragraphFrom(node: JsonNode): { valid: boolean; text: string } {
  const output: string[] = [];
  const valid = readBlock(node, output);
  return { valid, text: output.join("").trim() };
}

function blockParagraphs(node: JsonNode): {
  valid: boolean;
  paragraphs: string[];
} {
  if (
    node.type === "paragraph" ||
    node.type === "heading" ||
    node.type === "codeBlock"
  ) {
    const result = paragraphFrom(node);
    return {
      valid: result.valid,
      paragraphs: result.text ? [result.text] : [],
    };
  }
  if (
    !validMarks(node.marks) ||
    hasVeilMark(node.marks) ||
    node.type === VEIL_DECOY_NODE
  ) {
    return { valid: true, paragraphs: [] };
  }
  if (typeof node.type !== "string" || !CONTAINERS.has(node.type)) {
    return { valid: true, paragraphs: [] };
  }
  if (!Array.isArray(node.content))
    return { valid: node.content === undefined, paragraphs: [] };
  const paragraphs: string[] = [];
  for (const child of node.content) {
    if (child === null || typeof child !== "object" || Array.isArray(child)) {
      return { valid: false, paragraphs: [] };
    }
    const result = blockParagraphs(child as JsonNode);
    if (!result.valid) return result;
    paragraphs.push(...result.paragraphs);
  }
  return { valid: true, paragraphs };
}

export function visibleNoteLength(paragraphs: readonly string[]): number {
  return paragraphs.reduce(
    (total, paragraph, index) =>
      total + characterCount(paragraph) + (index > 0 ? 2 : 0),
    0,
  );
}

export function extractVisibleNote(
  raw: string | null | undefined,
): VisibleNote | null {
  if (!raw) return null;
  let parsed: unknown;
  try {
    parsed = JSON.parse(raw);
  } catch {
    return null;
  }
  if (parsed === null || typeof parsed !== "object" || Array.isArray(parsed)) {
    return null;
  }
  const root = parsed as JsonNode;
  if (root.type !== "doc" || !Array.isArray(root.content)) return null;
  const result = blockParagraphs(root);
  if (!result.valid || result.paragraphs.length === 0) return null;
  return {
    paragraphs: result.paragraphs,
    length: visibleNoteLength(result.paragraphs),
  };
}
