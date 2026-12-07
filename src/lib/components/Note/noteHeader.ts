export const HEADER_EDGE_SLACK = 2;
export const BAR_FADE_PX = 24;

export interface BarState {
  hidden: number;
  top: number;
}

export interface BarInput {
  top: number;
  barHeight: number;
  userScroll: boolean;
}

export function initialBar(top: number, barHeight: number): BarState {
  return { hidden: barHeight, top: Math.max(0, top) };
}

export function nextBar(state: BarState, input: BarInput): BarState {
  const { barHeight, userScroll } = input;
  const top = Math.max(0, input.top);
  if (top === 0) return { hidden: barHeight, top };
  const delta = top - state.top;
  if (!userScroll || delta === 0) return { hidden: state.hidden, top };
  const rowInView = state.top <= barHeight && state.hidden >= barHeight;
  if (delta < 0 && rowInView) return { hidden: state.hidden, top };
  const hidden = Math.min(barHeight, Math.max(0, state.hidden + delta));
  return { hidden, top };
}

export function barSettleTarget(hidden: number, barHeight: number): number {
  return hidden * 2 > barHeight ? barHeight : 0;
}

export function barSettled(hidden: number, barHeight: number): boolean {
  return hidden <= 0 || hidden >= barHeight;
}

export function barSurfaceOpacity(top: number): number {
  return Math.min(1, Math.max(0, top / BAR_FADE_PX));
}

export function barTitleOpacity(top: number): number {
  return Math.min(1, Math.max(0, (top - BAR_FADE_PX) / BAR_FADE_PX));
}

export function barCover(
  fullCover: number,
  hidden: number,
  barHeight: number,
): number {
  if (barHeight <= 0) return 0;
  return fullCover * (1 - Math.min(1, Math.max(0, hidden / barHeight)));
}

export interface CaretBand {
  caretTop: number;
  caretBottom: number;
  topEdge: number;
  bottomEdge: number;
}

export function caretShift({
  caretTop,
  caretBottom,
  topEdge,
  bottomEdge,
}: CaretBand): number {
  if (caretBottom > bottomEdge) return caretBottom - bottomEdge;
  if (caretTop < topEdge) return caretTop - topEdge;
  return 0;
}

export interface ShrinkCoverInput {
  caretTop: number;
  caretBottom: number;
  topEdge: number;
  bottomEdge: number;
  shrunkBy: number;
}

export function shrinkCoveredCaret({
  caretTop,
  caretBottom,
  topEdge,
  bottomEdge,
  shrunkBy,
}: ShrinkCoverInput): boolean {
  return caretBottom > topEdge && caretTop < bottomEdge + shrunkBy;
}

export function createShrinkWatch(initialHeight: number) {
  let previous = initialHeight;
  return function shrunkBy(height: number): number {
    const shrunk = Math.max(0, previous - height);
    previous = height;
    return shrunk;
  };
}

export type HeaderAnchor = "caret" | "block" | "top";

export interface HeaderAnchorInput {
  caretOnScreen: boolean;
  textTopInView: boolean;
}

export function headerAnchor({
  caretOnScreen,
  textTopInView,
}: HeaderAnchorInput): HeaderAnchor {
  if (caretOnScreen) return "caret";
  return textTopInView ? "top" : "block";
}

export function textTopInView(
  scrollTop: number,
  bodyTop: number,
  cover: number,
): boolean {
  return scrollTop <= bodyTop - cover + HEADER_EDGE_SLACK;
}

export function revealsBarAfterShow(
  wasShown: boolean,
  nowShown: boolean,
  scrollTop: number,
  barHeight: number,
): boolean {
  return !wasShown && nowShown && scrollTop > barHeight;
}

export const HOLD_GAP_BARS = 2;

export function holdGapFor(residual: number, barHeight: number): number {
  const moved = -residual;
  return moved > 1 && moved <= barHeight * HOLD_GAP_BARS ? moved : 0;
}

export function holdGapCollapsible(gap: number, scrollTop: number): boolean {
  return gap > 0 && scrollTop >= gap;
}
