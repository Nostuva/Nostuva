import { isNodeEmpty } from "@tiptap/core";
import type { Node as ProseMirrorNode } from "@tiptap/pm/model";

export const COMPOSER_MIN_LINES = 3;
export const COMPOSER_MAX_LINES = 7;
export const COMPOSER_COMPACT_LINES = 4;

const SAME_ROW_TOLERANCE_PX = 2;

let restingLines = COMPOSER_MIN_LINES;

export function restingComposerLines(): number {
  return restingLines;
}

export function rememberComposerLines(lines: number) {
  restingLines = lines;
}

export interface CardBox {
  top: number;
  height: number;
}

export interface ComposerRoomInput {
  fold: number;
  top: number;
  chrome: number;
  reserve: number;
  lineHeight: number;
  compact?: boolean;
}

export function composerHasContent(doc: ProseMirrorNode): boolean {
  return !isNodeEmpty(doc, { ignoreWhitespace: true });
}

export function composerLinesFor({
  fold,
  top,
  chrome,
  reserve,
  lineHeight,
  compact = false,
}: ComposerRoomInput): number {
  if (!(lineHeight > 0)) return COMPOSER_MIN_LINES;
  const ceiling = compact ? COMPOSER_COMPACT_LINES : COMPOSER_MAX_LINES;
  const lines = Math.floor((fold - top - chrome - reserve) / lineHeight);
  return Math.min(ceiling, Math.max(COMPOSER_MIN_LINES, lines));
}

export function firstRowOf(cards: readonly CardBox[]): CardBox[] {
  const visible = cards.filter(card => card.height > 0);
  if (visible.length === 0) return [];
  const rowTop = visible[0].top;
  return visible.filter(
    card => Math.abs(card.top - rowTop) <= SAME_ROW_TOLERANCE_PX,
  );
}

export function firstRowReserve(cards: readonly CardBox[]): number {
  return Math.max(0, ...firstRowOf(cards).map(card => card.height));
}
