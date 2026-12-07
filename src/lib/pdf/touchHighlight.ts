interface Caret {
  node: Node;
  offset: number;
}

type CaretDocument = Document & {
  caretRangeFromPoint?(x: number, y: number): Range | null;
  caretPositionFromPoint?(
    x: number,
    y: number,
  ): { offsetNode: Node; offset: number } | null;
};

const TEXT_SPAN = ".textLayer span:not(.markedContent)";
const BLANK_PAGE =
  ".textLayer, .textLayer .endOfContent, .textLayer [role=img], .textLayer .textLayerImages, .textLayer .textLayerImagePlaceholder";
const INSET = 1;

function spanAt(x: number, y: number): Element | null {
  for (const element of document.elementsFromPoint(x, y)) {
    if (element.matches(TEXT_SPAN)) return element;
  }
  return null;
}

function layerOf(node: Node | null): Element | null {
  return node?.parentElement?.closest(".textLayer") ?? null;
}

function inTextSpan(node: Node | null): boolean {
  return !!node?.parentElement?.closest(TEXT_SPAN);
}

export function startsOnBlankPage(target: EventTarget | null): boolean {
  return target instanceof Element && target.matches(BLANK_PAGE);
}

export function caretAt(x: number, y: number): Caret | null {
  const span = spanAt(x, y);
  if (!span) return null;
  const box = span.getBoundingClientRect();
  const top = Math.min(Math.max(y, box.top + INSET), box.bottom - INSET);
  const doc = document as CaretDocument;
  const range = doc.caretRangeFromPoint?.(x, top);
  if (range) {
    return inTextSpan(range.startContainer)
      ? { node: range.startContainer, offset: range.startOffset }
      : null;
  }
  const position = doc.caretPositionFromPoint?.(x, top);
  return position && inTextSpan(position.offsetNode)
    ? { node: position.offsetNode, offset: position.offset }
    : null;
}

export interface HighlightDrag {
  move(point: { x: number; y: number }): void;
  end(): void;
}

const SLOP = 10;

export function attachTouchHighlight(
  container: HTMLElement,
  drag?: HighlightDrag,
): () => void {
  const down = new Set<number>();
  let pointer: number | null = null;
  let anchor: Caret | null = null;
  let start: { x: number; y: number; moved: boolean } | null = null;

  function stopDrag() {
    if (start?.moved) drag?.end();
    start = null;
  }

  function cancel() {
    pointer = null;
    anchor = null;
    stopDrag();
    document.getSelection()?.removeAllRanges();
  }

  function begin(event: PointerEvent) {
    if (startsOnBlankPage(event.target)) event.stopPropagation();
    if (event.pointerType === "mouse") return;
    down.add(event.pointerId);
    if (down.size > 1) {
      if (pointer !== null) cancel();
      return;
    }
    const caret = caretAt(event.clientX, event.clientY);
    if (!caret) return;
    pointer = event.pointerId;
    anchor = caret;
    start = { x: event.clientX, y: event.clientY, moved: false };
  }

  function extend(event: PointerEvent) {
    if (event.pointerId !== pointer || !anchor) return;
    if (start && !start.moved)
      start.moved =
        Math.hypot(event.clientX - start.x, event.clientY - start.y) > SLOP;
    if (start?.moved && event.pointerType === "touch")
      drag?.move({ x: event.clientX, y: event.clientY });
    const focus = caretAt(event.clientX, event.clientY);
    if (!focus || layerOf(focus.node) !== layerOf(anchor.node)) return;
    document
      .getSelection()
      ?.setBaseAndExtent(anchor.node, anchor.offset, focus.node, focus.offset);
  }

  function finish(event: PointerEvent) {
    down.delete(event.pointerId);
    if (event.pointerId !== pointer) return;
    pointer = null;
    anchor = null;
    stopDrag();
    if (event.type === "pointercancel") {
      document.getSelection()?.removeAllRanges();
    }
  }

  container.addEventListener("pointerdown", begin, true);
  container.addEventListener("pointermove", extend, true);
  container.addEventListener("pointerup", finish, true);
  container.addEventListener("pointercancel", finish, true);
  return () => {
    container.removeEventListener("pointerdown", begin, true);
    container.removeEventListener("pointermove", extend, true);
    container.removeEventListener("pointerup", finish, true);
    container.removeEventListener("pointercancel", finish, true);
    if (pointer !== null) cancel();
  };
}
