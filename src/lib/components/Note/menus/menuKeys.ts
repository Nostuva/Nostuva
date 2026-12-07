export const NO_HIGHLIGHT = -1;

export type MenuKeyAction =
  | { kind: "highlight"; index: number }
  | { kind: "pick"; index: number }
  | { kind: "pass" };

interface MenuKeyInput {
  key: string;
  shiftKey?: boolean;
  highlightedIndex: number;
  itemCount: number;
}

function stepHighlight(
  current: number,
  count: number,
  direction: 1 | -1,
): number {
  if (count === 0) return NO_HIGHLIGHT;
  if (current === NO_HIGHLIGHT) return direction === 1 ? 0 : count - 1;
  return (current + direction + count) % count;
}

export function resolveMenuKey({
  key,
  shiftKey = false,
  highlightedIndex,
  itemCount,
}: MenuKeyInput): MenuKeyAction {
  if (itemCount === 0) return { kind: "pass" };

  if (key === "ArrowDown") {
    return {
      kind: "highlight",
      index: stepHighlight(highlightedIndex, itemCount, 1),
    };
  }
  if (key === "ArrowUp") {
    return {
      kind: "highlight",
      index: stepHighlight(highlightedIndex, itemCount, -1),
    };
  }
  if (key === "Tab") {
    return {
      kind: "highlight",
      index: stepHighlight(highlightedIndex, itemCount, shiftKey ? -1 : 1),
    };
  }
  if (
    key === "Enter" &&
    highlightedIndex >= 0 &&
    highlightedIndex < itemCount
  ) {
    return { kind: "pick", index: highlightedIndex };
  }
  return { kind: "pass" };
}

export function keepHighlight(
  previousIds: readonly string[],
  highlightedIndex: number,
  nextIds: readonly string[],
): number {
  const highlightedId = previousIds[highlightedIndex];
  if (nextIds.length === 0) return NO_HIGHLIGHT;
  const nextIndex = nextIds.indexOf(highlightedId);
  return nextIndex < 0 ? 0 : nextIndex;
}

export type MenuKeyOutcome =
  { kind: "pass" } | { kind: "highlighted" } | { kind: "pick"; index: number };

export class MenuController {
  private ids: string[] = [];
  highlightedIndex = NO_HIGHLIGHT;

  reset() {
    this.ids = [];
    this.highlightedIndex = NO_HIGHLIGHT;
  }

  setIds(nextIds: string[]) {
    this.highlightedIndex = keepHighlight(
      this.ids,
      this.highlightedIndex,
      nextIds,
    );
    this.ids = nextIds;
  }

  handleKey(event: {
    key: string;
    shiftKey?: boolean;
    ctrlKey?: boolean;
    metaKey?: boolean;
    altKey?: boolean;
  }): MenuKeyOutcome {
    if (event.ctrlKey || event.metaKey || event.altKey) return { kind: "pass" };

    const action = resolveMenuKey({
      key: event.key,
      shiftKey: event.shiftKey,
      highlightedIndex: this.highlightedIndex,
      itemCount: this.ids.length,
    });

    if (action.kind === "highlight") {
      this.highlightedIndex = action.index;
      return { kind: "highlighted" };
    }
    if (action.kind === "pick") return { kind: "pick", index: action.index };
    return { kind: "pass" };
  }
}
