import type { Editor } from "@tiptap/core";

export const PANEL_SECTIONS = ["page", "note"] as const;

export type PanelSection = (typeof PANEL_SECTIONS)[number];

export const DEFAULT_PANEL_SECTION: PanelSection = "page";

export const SECTION_LABELS: Record<PanelSection, string> = {
  page: "Page",
  note: "Note",
};

export type NoteSpot = "date" | "spaces";

export interface PanelRequest {
  section: PanelSection;
  spot?: NoteSpot;
}

export function isPanelSection(value: unknown): value is PanelSection {
  return PANEL_SECTIONS.includes(value as PanelSection);
}

export function requestForControl(spot: NoteSpot): PanelRequest {
  return { section: "note", spot };
}

export function sectionToShow(
  request: PanelRequest | undefined,
  remembered: PanelSection,
): PanelSection {
  return request?.section ?? remembered;
}

export function spotToShow(
  request: PanelRequest | undefined,
): NoteSpot | undefined {
  return request?.section === "note" ? request.spot : undefined;
}

export const DEFAULT_PANEL_HEIGHT_PX = 300;
export const MIN_PANEL_HEIGHT_PX = 220;
export const PANEL_SCREEN_SHARE = 0.55;

export interface PanelHeightInput {
  keyboardHeight: number;
  rememberedKeyboardHeight: number | null;
  visibleHeight: number;
}

export function panelHeightFor({
  keyboardHeight,
  rememberedKeyboardHeight,
  visibleHeight,
}: PanelHeightInput): number {
  if (keyboardHeight > 0) return Math.round(keyboardHeight);
  const ceiling = Math.max(
    MIN_PANEL_HEIGHT_PX,
    Math.floor(visibleHeight * PANEL_SCREEN_SHARE),
  );
  const wanted = rememberedKeyboardHeight ?? DEFAULT_PANEL_HEIGHT_PX;
  return Math.round(Math.min(Math.max(wanted, MIN_PANEL_HEIGHT_PX), ceiling));
}

export const NOTE_STRIP_PX = 220;
export const EXPAND_SNAP_SHARE = 1 / 3;
export const EXPAND_FLING_PX_PER_MS = 0.5;

export function expandedPanelHeight(
  collapsedHeight: number,
  visibleHeight: number,
  contentHeight: number,
): number {
  const ceiling = Math.round(visibleHeight - NOTE_STRIP_PX);
  return Math.max(collapsedHeight, Math.min(Math.ceil(contentHeight), ceiling));
}

export interface PanelDrag {
  startHeight: number;
  startExpanded: boolean;
  height: number;
  velocity: number;
  collapsedHeight: number;
  expandedHeight: number;
}

export function clampPanelDrag(
  height: number,
  collapsedHeight: number,
  expandedHeight: number,
): number {
  return Math.min(expandedHeight, Math.max(collapsedHeight, height));
}

export function dragEndsExpanded({
  startExpanded,
  height,
  velocity,
  collapsedHeight,
  expandedHeight,
}: PanelDrag): boolean {
  if (Math.abs(velocity) >= EXPAND_FLING_PX_PER_MS) return velocity > 0;
  const range = expandedHeight - collapsedHeight;
  if (range <= 0) return false;
  const share = (height - collapsedHeight) / range;
  return startExpanded
    ? share > 1 - EXPAND_SNAP_SHARE
    : share > EXPAND_SNAP_SHARE;
}

export const KEYBOARD_RETURN_SLACK_PX = 2;
export const KEYBOARD_RETURN_TIMEOUT_MS = 900;
export const KEYBOARD_SLIDE_MS = 280;

export function keyboardHasReplacedPanel(
  keyboardHeight: number,
  panelHeight: number,
): boolean {
  return keyboardHeight >= panelHeight - KEYBOARD_RETURN_SLACK_PX;
}

export type PanelPlacement = "side" | "bottom";

export function placementFor(wide: boolean, compact: boolean): PanelPlacement {
  return wide && !compact ? "side" : "bottom";
}

export interface SwapRule {
  presentation: "panel" | "sheet";
  returnKeyboard: boolean;
}

export function swapRuleFor(placement: PanelPlacement): SwapRule {
  return placement === "side"
    ? { presentation: "panel", returnKeyboard: true }
    : { presentation: "sheet", returnKeyboard: false };
}

export interface LiftInput {
  placement: PanelPlacement;
  fieldFocused: boolean;
  keyboardHeight: number;
}

export function isLifted({
  placement,
  fieldFocused,
  keyboardHeight,
}: LiftInput): boolean {
  return placement === "bottom" && fieldFocused && keyboardHeight > 0;
}

const TEXT_ENTRY_TYPES = new Set([
  "text",
  "search",
  "url",
  "email",
  "tel",
  "password",
  "number",
]);

export function isTextEntry(
  element: { tagName: string; type?: string } | null,
): boolean {
  if (!element) return false;
  if (element.tagName === "TEXTAREA") return true;
  return (
    element.tagName === "INPUT" && TEXT_ENTRY_TYPES.has(element.type ?? "text")
  );
}

export function pressKeepsFieldFocus(
  fieldFocused: boolean,
  target: { closest(selector: string): unknown } | null,
): boolean {
  return fieldFocused && !!target?.closest("button");
}

export function noteHasTasks(editor: Editor): boolean {
  if (editor.isDestroyed) return false;
  let found = false;
  editor.state.doc.descendants(node => {
    if (found) return false;
    if (node.type.name === "taskItem") found = true;
    return !found;
  });
  return found;
}

const SPOT_MARGIN_PX = 4;
const SPOT_VISIBLE_SHARE = 0.6;

export function spotScrollTop(
  scrollTop: number,
  bodyTop: number,
  targetTop: number,
): number {
  return Math.max(0, scrollTop + (targetTop - bodyTop) - SPOT_MARGIN_PX);
}

export function spotInView(
  bodyTop: number,
  bodyBottom: number,
  targetTop: number,
): boolean {
  const limit = bodyTop + (bodyBottom - bodyTop) * SPOT_VISIBLE_SHARE;
  return targetTop >= bodyTop - 1 && targetTop <= limit;
}
