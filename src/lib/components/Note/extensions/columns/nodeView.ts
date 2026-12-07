import type { NodeViewRenderer } from "@tiptap/core";
import type { Node as ProseMirrorNode } from "@tiptap/pm/model";
import { widthsTransaction } from "./commands";
import { reducedMotion } from "./reveal";
import {
  boundariesOf,
  dragBoundary,
  equalWidths,
  minWidthFor,
  presetBoundaries,
  sameWidths,
  widthsTemplate,
} from "./widths";

const KEYBOARD_STEP = 1;
const KEYBOARD_STEP_COARSE = 5;
const READOUT_LIFT = 34;
const GUTTER_LABEL = "Resize columns";
const FADE_PX = 28;
const EDGE_SLACK_PX = 2;

function readout(widths: readonly number[], index: number): string {
  return `${widths[index].toFixed(1)} / ${widths[index + 1].toFixed(1)}`;
}

export const columnsNodeView: NodeViewRenderer = ({
  node: initialNode,
  editor,
  getPos,
}) => {
  let node: ProseMirrorNode = initialNode;

  const dom = document.createElement("div");
  dom.className = "columns-block";
  dom.setAttribute("data-type", "columns");

  const scroller = document.createElement("div");
  scroller.className = "columns-scroll";
  const contentDOM = document.createElement("div");
  contentDOM.className = "columns-grid";
  scroller.append(contentDOM);
  dom.append(scroller);

  const dots = document.createElement("div");
  dots.className = "columns-dots";
  dots.contentEditable = "false";
  dots.setAttribute("aria-hidden", "true");
  dots.setAttribute("data-owns-swipe", "");
  dom.append(dots);
  let dotPointer: number | null = null;
  let dotTarget = -1;

  const gutters: HTMLDivElement[] = [];
  let shownWidths: number[] = [...node.attrs.widths];
  let drag: {
    index: number;
    start: number[];
    left: number;
    gap: number;
    span: number;
    pointerId: number;
    gutterTop: number;
  } | null = null;

  function createGutter(index: number): HTMLDivElement {
    const gutter = document.createElement("div");
    gutter.className = "columns-gutter";
    gutter.contentEditable = "false";
    gutter.tabIndex = 0;
    gutter.setAttribute("role", "separator");
    gutter.setAttribute("aria-orientation", "vertical");
    gutter.setAttribute("aria-label", GUTTER_LABEL);
    gutter.style.setProperty("--gutter-index", String(index));

    const grip = document.createElement("span");
    grip.className = "columns-grip";
    const label = document.createElement("span");
    label.className = "columns-readout";
    gutter.append(grip, label);

    gutter.addEventListener("pointerdown", event => beginDrag(event, index));
    gutter.addEventListener("pointermove", continueDrag);
    gutter.addEventListener("pointerup", finishDrag);
    gutter.addEventListener("pointercancel", cancelDrag);
    gutter.addEventListener("keydown", event => nudge(event, index));
    gutter.addEventListener("dblclick", () =>
      commit(equalWidths(shownWidths.length)),
    );
    return gutter;
  }

  function paint(widths: readonly number[]) {
    shownWidths = [...widths];
    dom.style.setProperty("--columns-template", widthsTemplate(widths));
    dom.style.setProperty("--columns-count", String(widths.length));
    const boundaries = boundariesOf(widths);
    gutters.forEach((gutter, index) => {
      gutter.style.setProperty(
        "--gutter-position",
        String(boundaries[index] / 100),
      );
      gutter.setAttribute(
        "aria-valuenow",
        String(Math.round(boundaries[index])),
      );
      gutter.setAttribute("aria-valuemin", String(minWidthFor(widths.length)));
      gutter.setAttribute("aria-valuemax", "75");
      const label = gutter.querySelector(".columns-readout");
      if (label) label.textContent = readout(widths, index);
    });
  }

  function syncDots(count: number) {
    while (dots.children.length > count) dots.lastElementChild?.remove();
    while (dots.children.length < count) {
      dots.append(document.createElement("i"));
    }
  }

  function measureScroll() {
    const overflowing = scroller.scrollWidth > scroller.clientWidth + 1;
    dom.classList.toggle("is-overflowing", overflowing);
    const max = scroller.scrollWidth - scroller.clientWidth;
    const left = overflowing && scroller.scrollLeft > EDGE_SLACK_PX;
    const right = overflowing && scroller.scrollLeft < max - EDGE_SLACK_PX;
    dom.style.setProperty("--fade-left", left ? `${FADE_PX}px` : "0px");
    dom.style.setProperty("--fade-right", right ? `${FADE_PX}px` : "0px");
    const view = scroller.getBoundingClientRect();
    Array.from(contentDOM.children).forEach((column, index) => {
      const box = column.getBoundingClientRect();
      const visible =
        !overflowing ||
        (box.right > view.left + 1 && box.left < view.right - 1);
      dots.children[index]?.classList.toggle("on", visible);
    });
  }

  function dotIndexAt(clientX: number): number {
    let nearest = 0;
    let nearestGap = Infinity;
    Array.from(dots.children).forEach((dot, index) => {
      const box = dot.getBoundingClientRect();
      const gap = Math.abs(clientX - (box.left + box.width / 2));
      if (gap < nearestGap) {
        nearest = index;
        nearestGap = gap;
      }
    });
    return nearest;
  }

  function showColumn(index: number, smooth: boolean) {
    const column = contentDOM.children[index];
    if (!(column instanceof HTMLElement)) return;
    const inset = parseFloat(
      getComputedStyle(scroller).scrollPaddingInlineStart || "0",
    );
    scroller.scrollTo({
      left: column.offsetLeft - scroller.offsetLeft - inset,
      behavior: smooth ? "smooth" : "instant",
    });
  }

  dots.addEventListener("pointerdown", event => {
    if (event.button > 0 || !dom.classList.contains("is-overflowing")) return;
    event.preventDefault();
    dots.setPointerCapture(event.pointerId);
    dotPointer = event.pointerId;
    dotTarget = dotIndexAt(event.clientX);
    showColumn(dotTarget, !reducedMotion());
  });
  dots.addEventListener("pointermove", event => {
    if (event.pointerId !== dotPointer) return;
    const index = dotIndexAt(event.clientX);
    if (index === dotTarget) return;
    dotTarget = index;
    showColumn(index, false);
  });
  const endDotPress = (event: PointerEvent) => {
    if (event.pointerId === dotPointer) dotPointer = null;
  };
  dots.addEventListener("pointerup", endDotPress);
  dots.addEventListener("pointercancel", endDotPress);

  let measureFrame = 0;
  function scheduleMeasure() {
    if (measureFrame) return;
    measureFrame = requestAnimationFrame(() => {
      measureFrame = 0;
      measureScroll();
    });
  }

  scroller.addEventListener("scroll", scheduleMeasure, { passive: true });
  const observer =
    typeof ResizeObserver === "undefined"
      ? null
      : new ResizeObserver(scheduleMeasure);
  observer?.observe(scroller);
  observer?.observe(contentDOM);

  function syncGutters(count: number) {
    while (gutters.length > count - 1) gutters.pop()?.remove();
    while (gutters.length < count - 1) {
      const gutter = createGutter(gutters.length);
      gutters.push(gutter);
      dom.append(gutter);
    }
  }

  function commit(widths: number[]) {
    const pos = getPos();
    if (typeof pos !== "number" || !editor.isEditable) return;
    if (sameWidths(widths, node.attrs.widths)) {
      paint(node.attrs.widths);
      return;
    }
    editor.view.dispatch(widthsTransaction(editor.state, pos, widths));
  }

  function beginDrag(event: PointerEvent, index: number) {
    if (event.pointerType !== "mouse" || event.button !== 0) return;
    if (!editor.isEditable) return;
    event.preventDefault();
    const gutter = event.currentTarget as HTMLDivElement;
    gutter.setPointerCapture(event.pointerId);
    const rect = contentDOM.getBoundingClientRect();
    const gap = parseFloat(getComputedStyle(contentDOM).columnGap) || 0;
    drag = {
      index,
      start: [...shownWidths],
      left: rect.left,
      gap,
      span: rect.width - gap * (shownWidths.length - 1),
      pointerId: event.pointerId,
      gutterTop: gutter.getBoundingClientRect().top,
    };
    dom.classList.add("is-resizing");
    gutter.classList.add("is-dragging");
  }

  function continueDrag(event: PointerEvent) {
    if (!drag || event.pointerId !== drag.pointerId) return;
    const offset = event.clientX - drag.left - (drag.index + 0.5) * drag.gap;
    const next = dragBoundary(
      drag.start,
      drag.index,
      (offset / drag.span) * 100,
      { snap: !event.altKey },
    );
    const gutter = event.currentTarget as HTMLDivElement;
    const label = gutter.querySelector<HTMLElement>(".columns-readout");
    label?.style.setProperty(
      "top",
      `${Math.max(4, event.clientY - drag.gutterTop - READOUT_LIFT)}px`,
    );
    gutter.classList.toggle("is-snapped", sitsOnPreset(next, drag.index));
    paint(next);
  }

  function sitsOnPreset(widths: readonly number[], index: number): boolean {
    const position = boundariesOf(widths)[index];
    return presetBoundaries(widths.length, index).some(
      preset => Math.abs(preset - position) < 0.01,
    );
  }

  function endDrag(event: PointerEvent) {
    const gutter = event.currentTarget as HTMLDivElement;
    if (gutter.hasPointerCapture(event.pointerId)) {
      gutter.releasePointerCapture(event.pointerId);
    }
    gutter
      .querySelector<HTMLElement>(".columns-readout")
      ?.style.removeProperty("top");
    gutter.classList.remove("is-dragging", "is-snapped");
    dom.classList.remove("is-resizing");
    drag = null;
  }

  function finishDrag(event: PointerEvent) {
    if (!drag || event.pointerId !== drag.pointerId) return;
    const widths = shownWidths;
    endDrag(event);
    commit(widths);
  }

  function cancelDrag(event: PointerEvent) {
    if (!drag || event.pointerId !== drag.pointerId) return;
    endDrag(event);
    paint(node.attrs.widths);
  }

  function nudge(event: KeyboardEvent, index: number) {
    if (!editor.isEditable) return;
    const direction =
      event.key === "ArrowLeft" ? -1 : event.key === "ArrowRight" ? 1 : 0;
    if (direction === 0) return;
    event.preventDefault();
    const current = boundariesOf(shownWidths)[index];
    const step = event.shiftKey ? KEYBOARD_STEP_COARSE : KEYBOARD_STEP;
    const next = dragBoundary(shownWidths, index, current + direction * step, {
      snap: false,
    });
    commit(next);
  }

  syncGutters(node.childCount);
  syncDots(node.childCount);
  paint(node.attrs.widths);
  scheduleMeasure();

  return {
    dom,
    contentDOM,
    update(updated) {
      if (updated.type !== node.type) return false;
      node = updated;
      syncGutters(node.childCount);
      syncDots(node.childCount);
      if (!drag) paint(node.attrs.widths);
      scheduleMeasure();
      return true;
    },
    destroy() {
      observer?.disconnect();
      if (measureFrame) cancelAnimationFrame(measureFrame);
    },
    ignoreMutation(mutation) {
      if (mutation.type === "selection") return false;
      if (!contentDOM.contains(mutation.target)) return true;
      return mutation.type === "attributes" && mutation.target === contentDOM;
    },
    stopEvent(event) {
      const target = event.target;
      return (
        target instanceof Node &&
        dom.contains(target) &&
        !contentDOM.contains(target)
      );
    },
  };
};
