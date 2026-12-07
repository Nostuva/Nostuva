import type { DOMOutputSpec } from "@tiptap/pm/model";
import { DECOY_CLASS, HIDDEN_LABEL } from "./constants";

export type DecoyKind = "words" | "list" | "table";

export interface DecoyInput {
  id: string;
  seed: number;
  widths: number[];
}

export interface DecoyOptions {
  interactive: boolean;
  selected?: boolean;
}

const KINDS: DecoyKind[] = ["words", "list", "table"];
const MAX_TOKENS = 36;
const WORD_GAP_EM = 0.3;
const DEFAULT_ADVANCE_EM = 0.52;
const NARROW_ADVANCE_EM = 0.3;
const WIDE_ADVANCE_EM = 0.84;
const UPPER_ADVANCE_EM = 0.66;
const NARROW_CHARS = new Set("iljtfIr.,;:'!|()[]\u2019");
const WIDE_CHARS = new Set("mwMW@%");

export function hashString(value: string): number {
  let hash = 0x811c9dc5;
  for (let index = 0; index < value.length; index += 1) {
    hash ^= value.charCodeAt(index);
    hash = Math.imul(hash, 0x01000193);
  }
  return hash >>> 0;
}

export function randomFrom(seed: number): () => number {
  let state = seed >>> 0;
  return () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let mixed = Math.imul(state ^ (state >>> 15), state | 1);
    mixed ^= mixed + Math.imul(mixed ^ (mixed >>> 7), mixed | 61);
    return ((mixed ^ (mixed >>> 14)) >>> 0) / 4294967296;
  };
}

function advanceOf(char: string): number {
  if (NARROW_CHARS.has(char)) return NARROW_ADVANCE_EM;
  if (WIDE_CHARS.has(char)) return WIDE_ADVANCE_EM;
  if (char !== char.toLowerCase()) return UPPER_ADVANCE_EM;
  return DEFAULT_ADVANCE_EM;
}

export function wordWidthEm(word: string): number {
  let width = 0;
  for (const char of word) width += advanceOf(char);
  return width;
}

export function wordWidths(text: string): number[] {
  return text.split(/\s+/).filter(Boolean).map(wordWidthEm);
}

export function textSeed(id: string, text: string): number {
  return hashString(`${id}\u0000${text}`);
}

export function decoyKindOf(id: string): DecoyKind {
  return KINDS[hashString(id) % KINDS.length];
}

export function revealStyle(id: string): string {
  const next = randomFrom(hashString(`reveal:${id}`));
  const period = 3 + next() * 5;
  const offset = -next() * period;
  return `--vp:${period.toFixed(2)}s;--vd:${offset.toFixed(2)}s`;
}

function condense(widths: number[]): number[] {
  if (widths.length === 0) return [2];
  if (widths.length <= MAX_TOKENS) return widths;
  const size = Math.ceil(widths.length / MAX_TOKENS);
  const condensed: number[] = [];
  for (let start = 0; start < widths.length; start += size) {
    const group = widths.slice(start, start + size);
    condensed.push(
      group.reduce((sum, width) => sum + width, 0) +
        WORD_GAP_EM * (group.length - 1),
    );
  }
  return condensed;
}

export function decoySpec(
  { id, seed, widths }: DecoyInput,
  { interactive, selected = false }: DecoyOptions,
): DOMOutputSpec {
  const kind = decoyKindOf(id);
  const next = randomFrom(seed);
  const tokens = condense(widths).map(width => {
    const jittered = width * (0.88 + next() * 0.24);
    const padded =
      kind === "table"
        ? jittered + 0.6
        : jittered + (kind === "list" ? 0.9 : 0);
    return [
      "span",
      {
        class: `nk-vt nk-vt--${kind}`,
        style: `--vw:${Math.max(1, padded).toFixed(2)}em`,
        "aria-hidden": "true",
      },
    ] as DOMOutputSpec;
  });
  const className = selected
    ? `${DECOY_CLASS} ${DECOY_CLASS}--selected`
    : DECOY_CLASS;
  const attrs = interactive
    ? {
        class: className,
        contenteditable: "false",
        tabindex: "0",
        role: "button",
        "aria-label": HIDDEN_LABEL,
        "data-veil": id,
        "data-veil-kind": kind,
      }
    : {
        class: className,
        role: "img",
        "aria-label": HIDDEN_LABEL,
        "data-veil": id,
        "data-veil-kind": kind,
      };
  return ["span", attrs, ...tokens];
}
