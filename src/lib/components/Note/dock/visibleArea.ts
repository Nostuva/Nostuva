import { safeAreaTop } from "../menus/safeAreaTop";

export const EDGE_INSET = 12;
export const MENU_GAP = 8;
export const TOP_GAP = 6;
export const MIN_ROOM = 140;

export interface Area {
  top: number;
  bottom: number;
  left: number;
  right: number;
}

export interface Placement {
  left: number;
  top: number;
  maxHeight: number;
  side: "above" | "below" | "over";
}

export interface PlaceInput {
  area: Area;
  anchorLeft: number;
  dockTop: number;
  dockBottom: number;
  coverTop?: number;
  width: number;
  height: number;
}

function keyboardInsetPx(): number {
  const probe = document.createElement("div");
  Object.assign(probe.style, {
    position: "fixed",
    visibility: "hidden",
    pointerEvents: "none",
    paddingBottom: "var(--app-keyboard-inset-height, 0px)",
  });
  document.body.appendChild(probe);
  const inset = parseFloat(getComputedStyle(probe).paddingBottom) || 0;
  probe.remove();
  return inset;
}

function bottomOf(selector: string): number {
  const element = document.querySelector<HTMLElement>(selector);
  if (!element || getComputedStyle(element).visibility === "hidden") return 0;
  return element.getBoundingClientRect().bottom;
}

export function readArea(withHeader: boolean): Area {
  const viewport = window.visualViewport;
  const offsetTop = viewport?.offsetTop ?? 0;
  const offsetLeft = viewport?.offsetLeft ?? 0;
  const width = viewport?.width ?? window.innerWidth;
  const height = viewport?.height ?? window.innerHeight;
  const bar = bottomOf(".bar-slot");
  const row = withHeader ? bottomOf(".note-header .static-row") : 0;
  return {
    top: Math.max(safeAreaTop(), offsetTop, bar, row),
    bottom: Math.min(
      offsetTop + height,
      window.innerHeight - keyboardInsetPx(),
    ),
    left: offsetLeft,
    right: offsetLeft + width,
  };
}

function clamp(value: number, low: number, high: number): number {
  return Math.max(low, Math.min(value, Math.max(low, high)));
}

export function placeBox(input: PlaceInput): Placement {
  const { area, anchorLeft, dockTop, dockBottom } = input;
  const usable = area.right - area.left - 2 * EDGE_INSET;
  const width = Math.min(input.width, usable);
  const left = clamp(
    anchorLeft,
    area.left + EDGE_INSET,
    area.right - EDGE_INSET - width,
  );
  const above = Math.max(0, dockTop - MENU_GAP - area.top - TOP_GAP);
  const below = Math.max(0, area.bottom - dockBottom - MENU_GAP * 2);
  const wanted = Math.min(input.height, MIN_ROOM);
  if (above < wanted && below < wanted) {
    const ceiling = Math.max(area.top, input.coverTop ?? area.top);
    const room = Math.max(0, area.bottom - ceiling - TOP_GAP - MENU_GAP);
    const used = Math.min(input.height, room);
    return {
      left,
      top: area.bottom - MENU_GAP - used,
      maxHeight: room,
      side: "over",
    };
  }
  const side = above >= wanted || above >= below ? "above" : ("below" as const);
  const room = side === "above" ? above : below;
  const used = Math.min(input.height, room);
  const top =
    side === "above" ? dockTop - MENU_GAP - used : dockBottom + MENU_GAP;
  return { left, top, maxHeight: room, side };
}

export function outside(box: DOMRect, area: Area): string[] {
  const found: string[] = [];
  if (box.top < area.top - 0.5) found.push("top");
  if (box.bottom > area.bottom + 0.5) found.push("bottom");
  if (box.left < area.left + EDGE_INSET - 0.5) found.push("left");
  if (box.right > area.right - EDGE_INSET + 0.5) found.push("right");
  return found;
}
