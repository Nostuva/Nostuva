import type { Block } from "$lib/types";

export const IME_KEY_CODE = 229;
export const SUMMARY_LIMIT = 1;
export const SCROLL_EDGE = 6;

export type KeyAction =
  | { type: "pass" }
  | { type: "hold" }
  | { type: "promote"; hideKeyboard: boolean }
  | { type: "remove"; index: number }
  | { type: "open"; index: number }
  | { type: "enterResults" }
  | { type: "hideKeyboard" }
  | { type: "leaveScope" };

export type KeyState = {
  key: string;
  shift: boolean;
  modified: boolean;
  chunk: string;
  caretAtStart: boolean;
  blockCount: number;
  selected: number | null;
  firstSelectable: number;
  hasScope: boolean;
  phone: boolean;
};

export type KeyOutcome = {
  action: KeyAction;
  selected: number | null;
};

export type ImeKeyEvent = {
  isComposing: boolean;
  keyCode: number;
};

export type EntryScroll = {
  pill: { left: number; width: number } | null;
  scrollLeft: number;
  clientWidth: number;
  scrollWidth: number;
};

export type VisibleBlocks = {
  hidden: number;
  shown: { block: Block; index: number }[];
};

const PASS: KeyAction = { type: "pass" };
const HOLD: KeyAction = { type: "hold" };

export function blockDomId(surface: "row" | "dock", index: number): string {
  return `search-block-${surface}-${index}`;
}

export function selectionAnnouncement(label: string): string {
  return `${label} selected. Backspace removes it, Enter edits it.`;
}

export function isImeKey(event: ImeKeyEvent): boolean {
  return event.isComposing || event.keyCode === IME_KEY_CODE;
}

export function visibleBlocks(
  blocks: Block[],
  surface: "row" | "dock",
): VisibleBlocks {
  const all = blocks.map((block, index) => ({ block, index }));
  if (surface === "row" || all.length <= SUMMARY_LIMIT) {
    return { hidden: 0, shown: all };
  }
  return {
    hidden: all.length - SUMMARY_LIMIT,
    shown: all.slice(all.length - SUMMARY_LIMIT),
  };
}

export function firstSelectable(
  blockCount: number,
  surface: "row" | "dock",
): number {
  return surface === "dock" ? Math.max(blockCount - SUMMARY_LIMIT, 0) : 0;
}

export function stepKey(state: KeyState): KeyOutcome {
  if (state.modified) return { action: PASS, selected: state.selected };
  if (state.selected === null) return fromField(state);
  return fromSelection(state, state.selected);
}

function fromField(state: KeyState): KeyOutcome {
  const last = state.blockCount - 1;
  switch (state.key) {
    case "Backspace":
      if (!state.caretAtStart) break;
      if (last >= 0 && state.chunk === "") {
        return { action: { type: "remove", index: last }, selected: null };
      }
      if (last >= 0) return { action: HOLD, selected: last };
      if (state.hasScope && state.chunk === "") {
        return { action: { type: "leaveScope" }, selected: null };
      }
      break;
    case "ArrowLeft":
      if (state.caretAtStart && !state.shift && last >= 0) {
        return { action: HOLD, selected: last };
      }
      break;
    case "Enter":
      if (state.chunk.trim() !== "") {
        const action: KeyAction = {
          type: "promote",
          hideKeyboard: state.phone,
        };
        return { action, selected: null };
      }
      return {
        action: state.phone
          ? { type: "hideKeyboard" }
          : { type: "enterResults" },
        selected: null,
      };
  }
  return { action: PASS, selected: null };
}

function fromSelection(state: KeyState, index: number): KeyOutcome {
  const last = state.blockCount - 1;
  switch (state.key) {
    case "Backspace":
    case "Delete":
      return { action: { type: "remove", index }, selected: null };
    case "ArrowLeft":
      return {
        action: HOLD,
        selected: Math.max(state.firstSelectable, index - 1),
      };
    case "ArrowRight":
      return { action: HOLD, selected: index < last ? index + 1 : null };
    case "Home":
      return { action: HOLD, selected: state.firstSelectable };
    case "End":
      return { action: HOLD, selected: null };
    case "Enter":
    case " ":
      return { action: { type: "open", index }, selected: index };
    case "Escape":
      return { action: HOLD, selected: null };
    case "ArrowUp":
    case "ArrowDown":
    case "Tab":
      return { action: PASS, selected: index };
  }
  const typing = state.key.length === 1;
  return { action: PASS, selected: typing ? null : index };
}

export function entryScrollTarget(state: EntryScroll): number {
  if (!state.pill) return state.scrollWidth;
  const left = state.pill.left - SCROLL_EDGE;
  const right =
    state.pill.left + state.pill.width + SCROLL_EDGE - state.clientWidth;
  if (left < state.scrollLeft) return left;
  if (right > state.scrollLeft) return right;
  return state.scrollLeft;
}

export function valueToRestore(domValue: string, chunk: string): string | null {
  return domValue === chunk ? null : chunk;
}
