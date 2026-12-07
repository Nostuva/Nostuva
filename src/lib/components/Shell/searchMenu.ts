import type { TagPoolEntry } from "../../commands/tagPool";
import type { Block } from "../../types";
import { blockText } from "../../search/blocks";
import {
  buildDropdown,
  dropdownContext,
  type BlockStatus,
  type DropdownMenu,
  type DropdownRow,
  type RowAction,
  type ValueKind,
} from "./dropdownModel";

export const TAG_POOL_LIMIT = 24;

export type TypedMenu =
  | { type: "list"; menu: DropdownMenu }
  | { type: "date"; typed: string; negated: boolean };

const NEGATION_PREFIXES = ["not:", "-"];

function splitNegation(chunk: string): { negated: boolean; rest: string } {
  const trimmed = chunk.trimStart();
  const prefix = NEGATION_PREFIXES.find(mark =>
    trimmed.toLowerCase().startsWith(mark),
  );
  return prefix
    ? { negated: true, rest: trimmed.slice(prefix.length) }
    : { negated: false, rest: trimmed };
}

export function dateChunk(negated: boolean, typed: string): string {
  return `${negated ? "-" : ""}@${typed}`;
}

function dateContext(
  chunk: string,
): { negated: boolean; typed: string } | null {
  const { negated, rest } = splitNegation(chunk);
  return rest.startsWith("@") ? { negated, typed: rest.slice(1) } : null;
}

export function typedMenu(
  chunk: string,
  pool: TagPoolEntry[],
  status?: BlockStatus | null,
): TypedMenu | null {
  if (!chunk.trim()) return null;
  const date = dateContext(chunk);
  if (date) return { type: "date", ...date };
  const menu = buildDropdown({ chunk, pool, status });
  return menu ? { type: "list", menu } : null;
}

export function openedMenu(
  block: Block,
  pool: TagPoolEntry[],
  dateTyped: string | null,
  status?: BlockStatus | null,
): TypedMenu | null {
  if (block.kind === "date") {
    return {
      type: "date",
      typed: dateTyped ?? block.values[0] ?? "",
      negated: block.negated,
    };
  }
  if (block.kind === "text") return null;
  const mark = block.negated ? "-" : "";
  const prefix = { tag: "#", type: "type:", has: "has:" }[block.kind];
  return typedMenu(`${mark}${prefix}`, pool, status);
}

export function poolPrefixFor(chunk: string): string | null {
  const context = dropdownContext(chunk);
  if (context?.variant !== "tag") return null;
  return context.typed.replace(/^["#]+/, "").trim();
}

export function choiceBlockText(
  action: Extract<RowAction, { type: "choose" }>,
): string {
  const block: Block = {
    kind: action.kind as ValueKind,
    values: [action.value],
    negated: action.negated,
    exact: false,
  };
  return blockText(block);
}

export function stepMenuCursor(
  cursor: number,
  step: 1 | -1,
  count: number,
): number {
  if (count === 0) return -1;
  if (cursor < 0) return step === 1 ? 0 : count - 1;
  return (cursor + step + count) % count;
}

export function menuRows(menu: TypedMenu | null): DropdownRow[] {
  return menu?.type === "list" ? menu.menu.rows : [];
}

export function blockStatusAt(
  index: number,
  matches: BlockStatus[],
): BlockStatus | null {
  return matches.find(status => status.index === index) ?? null;
}
