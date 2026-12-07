export const MENU_MAX_HEIGHT = 320;
export const VIEWPORT_PADDING = 8;
export const MENU_GAP = 6;
export const MIN_USEFUL_HEIGHT = 120;

export type MenuSide = "above" | "below" | "sheet";

export interface MenuSpaceInput {
  caretTop: number;
  caretBottom: number;
  topLimit: number;
  bottomLimit: number;
}

export interface MenuPlacement {
  side: MenuSide;
  maxHeight: number;
}

function roomBelow({ caretBottom, bottomLimit }: MenuSpaceInput): number {
  return bottomLimit - VIEWPORT_PADDING - (caretBottom + MENU_GAP);
}

function roomAbove({ caretTop, topLimit }: MenuSpaceInput): number {
  return caretTop - MENU_GAP - (topLimit + VIEWPORT_PADDING);
}

export function placeMenu(
  input: MenuSpaceInput,
  cap: number,
  keep?: MenuSide,
): MenuPlacement {
  const below = roomBelow(input);
  const above = roomAbove(input);
  const roomier: MenuSide = above > below ? "above" : "below";
  const roomierRoom = roomier === "above" ? above : below;
  if (roomierRoom < MIN_USEFUL_HEIGHT) return placeSheet(input, cap);
  const kept = keep && keep !== "sheet" ? keep : roomier;
  const keptRoom = kept === "above" ? above : below;
  const side = keptRoom >= MIN_USEFUL_HEIGHT ? kept : roomier;
  const room = side === "above" ? above : below;
  return { side, maxHeight: Math.max(0, Math.min(cap, room)) };
}

function placeSheet(
  { topLimit, bottomLimit }: MenuSpaceInput,
  cap: number,
): MenuPlacement {
  const room = bottomLimit - topLimit - 2 * VIEWPORT_PADDING;
  return { side: "sheet", maxHeight: Math.max(0, Math.min(cap, room)) };
}

export function clampLeft(
  caretLeft: number,
  menuWidth: number,
  viewportWidth: number,
): number {
  const rightmost = viewportWidth - VIEWPORT_PADDING - menuWidth;
  return Math.max(VIEWPORT_PADDING, Math.min(caretLeft, rightmost));
}
