import { flushSync } from "svelte";
import type { Editor } from "@tiptap/core";
import {
  barCover,
  barSettleTarget,
  barSettled,
  barSurfaceOpacity,
  barTitleOpacity,
  caretShift,
  createShrinkWatch,
  headerAnchor,
  holdGapCollapsible,
  holdGapFor,
  initialBar,
  nextBar,
  revealsBarAfterShow,
  shrinkCoveredCaret,
  textTopInView,
  type BarState,
} from "./noteHeader";

const USER_SCROLL_WINDOW_MS = 1200;
const WHEEL_WINDOW_MS = 500;
const PROGRAMMATIC_WINDOW_MS = 450;
const SETTLE_IDLE_MS = 140;
const SETTLE_MS = 180;
const CARET_TOP_GAP = 8;
const CARET_BOTTOM_GAP = 30;
const SLIDE_MS = 220;
const SLIDE_EASING = "cubic-bezier(0.16, 1, 0.3, 1)";

export interface NoteScrollOptions {
  root: HTMLElement;
  scroller: HTMLElement;
  column: HTMLElement;
  barSlot: HTMLElement;
  shown: () => boolean;
  editor: () => Editor | null;
  keyboardUp: () => boolean;
  onBar: (visible: boolean) => void;
}

const BLOCK_SELECTOR = "p, h1, h2, h3, li, blockquote, pre, td, th";
const FALLBACK_LINE_HEIGHT = 28;

interface CaretBox {
  top: number;
  bottom: number;
}

function headRect(editor: Editor): CaretBox {
  const { view } = editor;
  const head = view.coordsAtPos(editor.state.selection.head);
  if (head.bottom > head.top) return head;
  const node = view.domAtPos(editor.state.selection.head).node;
  const element = node instanceof Element ? node : node.parentElement;
  const block = element?.closest(BLOCK_SELECTOR) ?? element;
  if (!block) return head;
  const rect = block.getBoundingClientRect();
  const lineHeight =
    parseFloat(getComputedStyle(block).lineHeight) || FALLBACK_LINE_HEIGHT;
  return { top: rect.bottom - lineHeight, bottom: rect.bottom };
}

function prefersReducedMotion(): boolean {
  return window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

export function createNoteScroll(options: NoteScrollOptions) {
  const { root, scroller, column, barSlot } = options;

  let lastBarHeight = barSlot.offsetHeight;
  let bar: BarState = initialBar(scroller.scrollTop, lastBarHeight);
  let barUp = false;
  let touchActive = false;
  let userUntil = 0;
  let programmaticUntil = 0;
  let settleTimer = 0;
  let settleClear = 0;
  let gapTimer = 0;
  let holdGap = 0;
  let caretFrame = 0;
  let caretShrink = 0;
  let caretAnywhere = false;
  let slide: Animation | null = null;

  function now(): number {
    return performance.now();
  }

  function markProgrammatic() {
    programmaticUntil = now() + PROGRAMMATIC_WINDOW_MS;
  }

  function userScrolling(): boolean {
    return (touchActive || now() < userUntil) && now() >= programmaticUntil;
  }

  function barHeight(): number {
    return barSlot.offsetHeight;
  }

  function fullCover(): number {
    return Math.max(
      0,
      barSlot.offsetTop + barSlot.offsetHeight - scroller.offsetTop,
    );
  }

  function coverNow(): number {
    return barUp ? barCover(fullCover(), bar.hidden, barHeight()) : 0;
  }

  function liveEditor(): Editor | null {
    const editor = options.editor();
    return editor && !editor.isDestroyed ? editor : null;
  }

  function caretRect() {
    const editor = liveEditor();
    if (!editor || !editor.isFocused) return null;
    return headRect(editor);
  }

  function applyBar() {
    const height = barHeight();
    barSlot.style.setProperty("--bar-shift", `${-bar.hidden}px`);
    barSlot.style.setProperty(
      "--bar-surface",
      String(barSurfaceOpacity(bar.top)),
    );
    barSlot.style.setProperty("--bar-title", String(barTitleOpacity(bar.top)));
    const visible = options.shown() && bar.hidden < height;
    if (visible === barUp) return;
    barUp = visible;
    options.onBar(visible);
  }

  function evaluate(userDriven = false) {
    const height = barHeight();
    if (height !== lastBarHeight && lastBarHeight > 0) {
      bar = { ...bar, hidden: (bar.hidden * height) / lastBarHeight };
    }
    lastBarHeight = height;
    bar = options.shown()
      ? nextBar(bar, {
          top: scroller.scrollTop,
          barHeight: height,
          userScroll: userDriven && userScrolling(),
        })
      : initialBar(scroller.scrollTop, height);
    applyBar();
  }

  function cancelSettle() {
    clearTimeout(settleTimer);
    clearTimeout(settleClear);
    if (!barSlot.hasAttribute("data-settling")) return;
    const { m42 } = new DOMMatrixReadOnly(getComputedStyle(barSlot).transform);
    barSlot.removeAttribute("data-settling");
    bar = { ...bar, hidden: Math.min(barHeight(), Math.max(0, -m42)) };
    applyBar();
  }

  function moveBarTo(hidden: number) {
    if (!prefersReducedMotion()) {
      barSlot.setAttribute("data-settling", "");
      clearTimeout(settleClear);
      settleClear = window.setTimeout(
        () => barSlot.removeAttribute("data-settling"),
        SETTLE_MS + 40,
      );
    }
    bar = { ...bar, hidden };
    applyBar();
  }

  function settle() {
    const height = barHeight();
    if (touchActive || barSettled(bar.hidden, height)) return;
    moveBarTo(barSettleTarget(bar.hidden, height));
  }

  function scheduleSettle() {
    clearTimeout(settleTimer);
    settleTimer = window.setTimeout(settle, SETTLE_IDLE_MS);
  }

  function onScroll() {
    if (userScrolling()) cancelSettle();
    evaluate(true);
    if (userScrolling()) scheduleSettle();
    scheduleGapCollapse();
  }

  function onTouchStart() {
    touchActive = true;
    cancelSettle();
  }

  function onTouchEnd(event: TouchEvent) {
    if (event.touches.length > 0) return;
    touchActive = false;
    userUntil = now() + USER_SCROLL_WINDOW_MS;
    scheduleSettle();
    scheduleGapCollapse();
  }

  function onWheel() {
    userUntil = now() + WHEEL_WINDOW_MS;
  }

  function keepCaretClear(shrunkBy: number | null) {
    const caret = caretRect();
    if (!caret) return;
    const box = scroller.getBoundingClientRect();
    if (
      shrunkBy !== null &&
      !shrinkCoveredCaret({
        caretTop: caret.top,
        caretBottom: caret.bottom,
        topEdge: box.top,
        bottomEdge: box.bottom,
        shrunkBy,
      })
    ) {
      return;
    }
    const delta = caretShift({
      caretTop: caret.top,
      caretBottom: caret.bottom,
      topEdge: box.top + coverNow() + CARET_TOP_GAP,
      bottomEdge: box.bottom - CARET_BOTTOM_GAP,
    });
    if (delta === 0) return;
    markProgrammatic();
    scroller.scrollTop += delta;
  }

  function runCaret() {
    const shrunkBy = caretAnywhere ? null : caretShrink;
    caretAnywhere = false;
    caretShrink = 0;
    keepCaretClear(shrunkBy);
  }

  function scheduleCaret(shrunkBy?: number) {
    if (shrunkBy === undefined) caretAnywhere = true;
    else caretShrink = Math.max(caretShrink, shrunkBy);
    cancelAnimationFrame(caretFrame);
    caretFrame = requestAnimationFrame(runCaret);
  }

  function onEditorChange() {
    markProgrammatic();
    scheduleCaret();
  }

  function noteBody(): HTMLElement | null {
    return column.querySelector<HTMLElement>(".note-body");
  }

  function bodyTop(): number {
    const body = noteBody();
    if (!body) return 0;
    const offset =
      body.getBoundingClientRect().top - scroller.getBoundingClientRect().top;
    return offset + scroller.scrollTop;
  }

  function typingHere(): boolean {
    const touchOnly = window.matchMedia("(hover: none)").matches;
    return !touchOnly || options.keyboardUp();
  }

  function caretOnScreen(): boolean {
    const caret = typingHere() ? caretRect() : null;
    if (!caret) return false;
    const box = scroller.getBoundingClientRect();
    return caret.bottom > box.top && caret.top < box.bottom;
  }

  function caretInBarZone(): boolean {
    const caret = caretRect();
    if (!caret) return false;
    const box = scroller.getBoundingClientRect();
    return caret.top < box.top + fullCover() + CARET_TOP_GAP;
  }

  function blockMeasure(): (() => number) | null {
    const box = scroller.getBoundingClientRect();
    const floor = box.top + coverNow();
    const block = Array.from(column.querySelectorAll(".tiptap > *")).find(
      child => {
        const rect = child.getBoundingClientRect();
        return rect.bottom > floor && rect.top < box.bottom;
      },
    );
    return block ? () => block.getBoundingClientRect().top : null;
  }

  function slideBack(distance: number) {
    slide?.cancel();
    if (prefersReducedMotion()) return;
    slide = column.animate(
      [{ transform: `translateY(${-distance}px)` }, { transform: "none" }],
      { duration: SLIDE_MS, easing: SLIDE_EASING },
    );
  }

  function setHoldGap(px: number) {
    holdGap = px;
    column.style.setProperty("--hold-gap", `${px}px`);
  }

  function holdCaretOrBlock(change: () => void, onCaret: boolean) {
    const editor = liveEditor();
    const measure =
      onCaret && editor ? () => headRect(editor).top : blockMeasure();
    const before = measure?.() ?? 0;
    change();
    flushSync();
    if (!measure) return;
    scroller.scrollTop += measure() - before;
    let residual = measure() - before;
    const gap = holdGapFor(residual, barHeight());
    if (gap > 0) {
      setHoldGap(gap);
      residual = measure() - before;
    }
    if (Math.abs(residual) > 1) slideBack(residual);
  }

  function collapseHoldGap() {
    if (!holdGapCollapsible(holdGap, scroller.scrollTop)) return;
    const measure = blockMeasure();
    const before = measure?.() ?? 0;
    markProgrammatic();
    setHoldGap(0);
    if (measure) scroller.scrollTop += measure() - before;
  }

  function scheduleGapCollapse() {
    clearTimeout(gapTimer);
    if (holdGap <= 0) return;
    gapTimer = window.setTimeout(() => {
      if (!touchActive) collapseHoldGap();
    }, SETTLE_IDLE_MS);
  }

  function showTextAtTop(change: () => void) {
    const before = noteBody()?.getBoundingClientRect().top ?? 0;
    change();
    flushSync();
    scroller.scrollTop = 0;
    const residual = (noteBody()?.getBoundingClientRect().top ?? 0) - before;
    if (Math.abs(residual) > 1) slideBack(residual);
  }

  function holdAnchor(change: () => void) {
    markProgrammatic();
    cancelSettle();
    slide?.cancel();
    const wasShown = options.shown();
    const onCaret = caretOnScreen();
    const apply = () => {
      setHoldGap(0);
      change();
    };
    const anchor = headerAnchor({
      caretOnScreen: onCaret,
      textTopInView: textTopInView(scroller.scrollTop, bodyTop(), coverNow()),
    });
    if (anchor === "top") showTextAtTop(apply);
    else holdCaretOrBlock(apply, anchor === "caret");
    const revealed = revealsBarAfterShow(
      wasShown,
      options.shown(),
      scroller.scrollTop,
      barHeight(),
    );
    if (revealed && !caretInBarZone()) {
      bar = { hidden: barHeight(), top: scroller.scrollTop };
      moveBarTo(0);
    } else {
      evaluate();
    }
  }

  function revealTop(): Promise<void> {
    markProgrammatic();
    scroller.scrollTo({
      top: 0,
      behavior: prefersReducedMotion() ? "auto" : "smooth",
    });
    return Promise.resolve();
  }

  function reset() {
    cancelSettle();
    clearTimeout(gapTimer);
    setHoldGap(0);
    scroller.scrollTop = 0;
    bar = initialBar(0, barHeight());
    applyBar();
  }

  root.addEventListener("touchstart", onTouchStart, { passive: true });
  root.addEventListener("touchend", onTouchEnd, { passive: true });
  root.addEventListener("touchcancel", onTouchEnd, { passive: true });
  scroller.addEventListener("scroll", onScroll, { passive: true });
  scroller.addEventListener("wheel", onWheel, { passive: true });

  function syncScrollbarWidth() {
    const width = scroller.offsetWidth - scroller.clientWidth;
    root.style.setProperty("--note-scrollbar", `${width}px`);
  }

  syncScrollbarWidth();
  applyBar();

  const scrollerShrunkBy = createShrinkWatch(scroller.clientHeight);

  const resizeObserver = new ResizeObserver(() => {
    syncScrollbarWidth();
    evaluate();
    const shrunkBy = scrollerShrunkBy(scroller.clientHeight);
    if (shrunkBy > 0) scheduleCaret(shrunkBy);
  });
  resizeObserver.observe(scroller);

  const viewportShrunkBy = createShrinkWatch(
    window.visualViewport?.height ?? window.innerHeight,
  );

  function onViewportResize() {
    const height = window.visualViewport?.height ?? window.innerHeight;
    const shrunkBy = viewportShrunkBy(height);
    if (shrunkBy > 0) scheduleCaret(shrunkBy);
  }

  window.visualViewport?.addEventListener("resize", onViewportResize);

  return {
    evaluate,
    holdAnchor,
    onEditorChange,
    revealTop,
    reset,
    markProgrammatic,
    destroy() {
      cancelAnimationFrame(caretFrame);
      clearTimeout(settleTimer);
      clearTimeout(settleClear);
      clearTimeout(gapTimer);
      slide?.cancel();
      resizeObserver.disconnect();
      root.removeEventListener("touchstart", onTouchStart);
      root.removeEventListener("touchend", onTouchEnd);
      root.removeEventListener("touchcancel", onTouchEnd);
      scroller.removeEventListener("scroll", onScroll);
      scroller.removeEventListener("wheel", onWheel);
      window.visualViewport?.removeEventListener("resize", onViewportResize);
    },
  };
}

export type NoteScroll = ReturnType<typeof createNoteScroll>;
