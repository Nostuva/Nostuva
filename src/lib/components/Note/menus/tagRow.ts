import type { Mark, Node as ProseMirrorNode } from "@tiptap/pm/model";
import type { EditorState, Transaction } from "@tiptap/pm/state";
import type { Mapping } from "@tiptap/pm/transform";
import { normalizeTagName, tagKey } from "../../../utils/tagName";
import { TAG_CHIP_NAME } from "./chipNames";

export const ROW_NAME_LIMIT = 22;
export const SUGGESTION_LIMIT = 6;

export interface PlainChip {
  from: number;
  to: number;
  text: string;
  attrs: ProseMirrorNode["attrs"];
  marks: readonly Mark[];
}

export interface TagSuggestion {
  name: string;
  create: boolean;
}

export function cutTagName(name: string, limit = ROW_NAME_LIMIT): string {
  const characters = [...name];
  return characters.length > limit
    ? `${characters.slice(0, limit).join("")}…`
    : name;
}

export function rowSuggestions(
  rawQuery: string,
  pool: readonly string[],
  onNote: readonly string[],
): TagSuggestion[] {
  const query = normalizeTagName(rawQuery);
  const queryKey = tagKey(query);
  const taken = new Set(onNote.map(tagKey));
  const seen = new Set<string>();
  const existing: TagSuggestion[] = [];
  for (const name of pool) {
    const key = tagKey(name);
    if (taken.has(key) || seen.has(key) || !key.startsWith(queryKey)) continue;
    seen.add(key);
    existing.push({ name, create: false });
  }
  const shown = existing.slice(0, SUGGESTION_LIMIT);
  const exact = seen.has(queryKey) || taken.has(queryKey);
  return query && !exact ? [{ name: query, create: true }, ...shown] : shown;
}

export function plainTagChips(
  state: EditorState,
  tag: string,
): { transaction: Transaction; chips: PlainChip[] } {
  const key = tagKey(tag);
  const found: { position: number; node: ProseMirrorNode }[] = [];
  state.doc.descendants((node, position) => {
    if (
      node.type.name === TAG_CHIP_NAME &&
      tagKey(String(node.attrs.name)) === key
    )
      found.push({ position, node });
  });
  const transaction = state.tr;
  const chips: PlainChip[] = [];
  for (const { position, node } of found) {
    const from = transaction.mapping.map(position);
    const text = `#${node.attrs.name}`;
    transaction.replaceWith(
      from,
      from + node.nodeSize,
      state.schema.text(text, node.marks),
    );
    chips.push({
      from,
      to: from + text.length,
      text,
      attrs: node.attrs,
      marks: node.marks,
    });
  }
  return { transaction, chips };
}

export function mapPlainChips(
  chips: readonly PlainChip[],
  mapping: Mapping,
): PlainChip[] {
  return chips.map(chip => ({
    ...chip,
    from: mapping.map(chip.from, 1),
    to: mapping.map(chip.to, -1),
  }));
}

export function restoreTagChips(
  state: EditorState,
  chips: readonly PlainChip[],
): Transaction | null {
  const chipType = state.schema.nodes[TAG_CHIP_NAME];
  const transaction = state.tr;
  const intact = chips
    .filter(
      chip =>
        chip.to - chip.from === chip.text.length &&
        chip.to <= state.doc.content.size &&
        state.doc.textBetween(chip.from, chip.to) === chip.text,
    )
    .sort((a, b) => b.from - a.from);
  for (const chip of intact) {
    transaction.replaceWith(
      chip.from,
      chip.to,
      chipType.create(chip.attrs, null, chip.marks),
    );
  }
  return transaction.docChanged ? transaction : null;
}

export function removalMessage(tag: string, chipCount: number): string {
  const name = `#${cutTagName(tag)}`;
  if (chipCount === 0) return `Removed ${name}`;
  if (chipCount === 1) return `Removed ${name}. Its chip is plain text now`;
  return `Removed ${name}. Its ${chipCount} chips are plain text now`;
}

export function lineCount(children: Iterable<Element>): number {
  const tops: number[] = [];
  for (const child of children) {
    if (child.hasAttribute("popover")) continue;
    const top = (child as HTMLElement).offsetTop;
    if (!tops.some(seen => Math.abs(seen - top) < 6)) tops.push(top);
  }
  return tops.length;
}
