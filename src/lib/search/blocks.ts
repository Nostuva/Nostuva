import type { Block, BlockKind, ParsedSearchText } from "$lib/types";

const KIND_PREFIX: Record<BlockKind, string> = {
  tag: "#",
  date: "@",
  type: "type:",
  has: "has:",
  text: "",
};

const CHUNK_SEPARATOR = ",";
const QUOTE = '"';

export function passwordDraftFrom(text: string): string {
  const index = passwordStart(text, false);
  return index < 0 ? "" : text.slice(index);
}

export function omitPendingPasswordPrefix(text: string): string {
  const index = passwordStart(text, true);
  return index >= 0 && index === text.length - 1
    ? text.slice(0, index).trimEnd()
    : text;
}

function passwordStart(text: string, allowPending: boolean): number {
  let quoted = false;
  let tokenStart = true;
  for (let index = 0; index < text.length; index++) {
    const character = text[index];
    if (
      !quoted &&
      tokenStart &&
      character === "*" &&
      (text[index + 1] === "*" || (allowPending && index === text.length - 1))
    )
      return index;
    if (character === QUOTE) quoted = !quoted;
    tokenStart = character === CHUNK_SEPARATOR || /\s/.test(character);
  }
  return -1;
}

function quotedWhenSpaced(name: string): string {
  return /[\s,]/.test(name) ? `"${name}"` : name;
}

function blockValue(block: Block): string {
  const value = block.values[0] ?? "";
  if (block.kind === "text") return block.exact ? `"${value}"` : value;
  return block.kind === "tag" ? quotedWhenSpaced(value) : value;
}

export function blockMark(block: Block): string {
  return `${block.negated ? "-" : ""}${KIND_PREFIX[block.kind]}`;
}

export function blockParts(block: Block): { mark: string; value: string } {
  return { mark: blockMark(block), value: blockValue(block) };
}

export function blockText(block: Block): string {
  const { mark, value } = blockParts(block);
  return `${mark}${value}`;
}

export function blocksText(blocks: Block[]): string {
  return blocks.map(blockText).join(", ");
}

export function blocksKey(blocks: Block[]): string {
  return blocks.map(blockText).join("\n");
}

export function dropBlock(blocks: Block[], index: number): Block[] {
  return blocks.filter((_, position) => position !== index);
}

export function tagBlock(name: string): Block {
  return { kind: "tag", values: [name], negated: false, exact: false };
}

export function chunksOf(text: string): string[] {
  const chunks: string[] = [];
  let current = "";
  let quoted = false;
  for (const character of text) {
    if (character === QUOTE) quoted = !quoted;
    if (character === CHUNK_SEPARATOR && !quoted) {
      chunks.push(current);
      current = "";
    } else {
      current += character;
    }
  }
  chunks.push(current);
  return chunks;
}

export function lastChunk(text: string): string {
  return (chunksOf(text).pop() ?? "").trim();
}

export type SettledChunk = {
  accepted: Block[];
  remainder: string;
};

export type TypedSplit = {
  completed: string;
  open: string;
};

export function composeText(committed: Block[], chunk: string): string {
  const text = blocksText(committed);
  if (committed.length === 0) return chunk;
  return chunk === "" ? text : `${text}, ${chunk}`;
}

export function adoptText(
  committed: Block[],
  text: string,
): { committed: Block[]; chunk: string } {
  if (committed.length === 0 || text === "")
    return { committed: [], chunk: text };
  const prefix = blocksText(committed);
  if (text === prefix) return { committed, chunk: "" };
  if (text.startsWith(`${prefix}, `)) {
    return { committed, chunk: text.slice(prefix.length + 2) };
  }
  return { committed: [], chunk: text };
}

export function hasSeparator(typed: string): boolean {
  return chunksOf(typed).length > 1;
}

export function splitTyped(typed: string): TypedSplit {
  const chunks = chunksOf(typed);
  const open = (chunks.pop() ?? "").trimStart();
  const completed = chunks
    .map(chunk => chunk.trim())
    .filter(chunk => chunk !== "")
    .join(", ");
  return { completed, open };
}

export function settleParsed(parsed: ParsedSearchText): SettledChunk {
  const accepted: Block[] = [];
  const leftovers: string[] = [];
  for (const item of parsed.blocks) {
    if (item.error) leftovers.push(blocksText([item.block]));
    else accepted.push(item.block);
  }
  if (parsed.rest.trim() !== "") leftovers.push(parsed.rest.trim());
  return { accepted, remainder: leftovers.join(" ") };
}
