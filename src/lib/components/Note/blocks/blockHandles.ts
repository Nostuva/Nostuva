import { Extension } from "@tiptap/core";
import {
  NodeSelection,
  Plugin,
  PluginKey,
  type EditorState,
} from "@tiptap/pm/state";
import { Decoration, DecorationSet, type EditorView } from "@tiptap/pm/view";
import {
  boxOf,
  firstLineBounds,
  firstLineCentre,
  landingAt,
  lineAbove,
  type Landing,
} from "./blockGeometry";
import { createPreview } from "./dragPreview";
import { dockTopEdge } from "../dock/dockEdge";
import {
  outerAndInner,
  unitChain,
  unitsAtSelection,
  moveBlock,
  historyBoundary,
  type BlockUnit,
} from "./moveBlock";

const GRIP_WIDTH = 16;
const GRIP_HEIGHT = 24;
const GRIP_GAP = 4;
const PILL_WIDTH = 44;
const PILL_HEIGHT = 22;
const PILL_RISE = 16;
const MARGIN_CLEARANCE_PX = 2;
const TABLE_GRIP_LANE_PX = 14;
const MAX_CLEARANCE_PASSES = 3;
const PILL_MIN_RISE = 6;
const PILL_TEXT_SLACK_PX = 3;
const CONTROL_SELECTOR = 'button, a[href], [role="button"]';
const DRAG_START_PX = 4;
const HIDE_DELAY_MS = 260;
const EDGE_SCROLL_PX = 56;
const EDGE_SCROLL_SPEED = 16;
const GUTTER_REACH_PX = 56;
const SYSTEM_EDGE_PX = 30;
const TASK_MENU_REACH_PX = 8;

const dragSourceKey = new PluginKey<number | null>("blockDragSource");
const controllers = new WeakMap<EditorView, BlockHandlesController>();

export function blockDragFor(view: EditorView) {
  return controllers.get(view) ?? null;
}

function hoverCapable() {
  return matchMedia("(hover: hover) and (pointer: fine)").matches;
}

export function scrollerOf(element: HTMLElement): HTMLElement {
  for (let node = element.parentElement; node; node = node.parentElement) {
    const { overflowY } = getComputedStyle(node);
    if (overflowY === "auto" || overflowY === "scroll") return node;
  }
  return document.scrollingElement as HTMLElement;
}

function gripIcon() {
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  svg.setAttribute("viewBox", "0 0 10 16");
  svg.setAttribute("aria-hidden", "true");
  for (const [cx, cy] of [
    [2.5, 3],
    [7.5, 3],
    [2.5, 8],
    [7.5, 8],
    [2.5, 13],
    [7.5, 13],
  ]) {
    const dot = document.createElementNS(ns, "circle");
    dot.setAttribute("cx", String(cx));
    dot.setAttribute("cy", String(cy));
    dot.setAttribute("r", "1.4");
    svg.append(dot);
  }
  return svg;
}

interface GripSpot {
  x: number;
  y: number;
  pill: boolean;
}

interface DragSession {
  source: BlockUnit;
  pointerType: string;
  startX: number;
  startY: number;
  x: number;
  y: number;
  started: boolean;
  landing: Landing | null;
  preview: HTMLElement | null;
  frame: number;
}

class BlockHandlesController {
  private readonly layer: HTMLDivElement;
  private readonly outerGrip: HTMLButtonElement;
  private readonly innerGrip: HTMLButtonElement;
  private readonly line: HTMLDivElement;
  private outer: BlockUnit | null = null;
  private inner: BlockUnit | null = null;
  private session: DragSession | null = null;
  private hideTimer: ReturnType<typeof setTimeout> | undefined;
  private typing = false;
  private hovering = false;
  private frame = 0;

  constructor(private readonly view: EditorView) {
    this.layer = document.createElement("div");
    this.layer.className = "block-handles";
    this.outerGrip = this.createGrip("outer");
    this.innerGrip = this.createGrip("inner");
    this.line = document.createElement("div");
    this.line.className = "block-drop-line";
    this.layer.append(this.outerGrip, this.innerGrip, this.line);
    view.dom.parentElement?.append(this.layer);
    view.dom.addEventListener("keydown", this.onTyping);
    view.dom.addEventListener("beforeinput", this.onTyping);
    view.dom.addEventListener("pointerdown", this.onEditorPointerDown);
    document.addEventListener("pointermove", this.onHover, { passive: true });
    document.addEventListener("scroll", this.schedulePlace, {
      capture: true,
      passive: true,
    });
    window.addEventListener("resize", this.schedulePlace);
    document.addEventListener("animationend", this.onSettled, true);
    document.addEventListener("transitionend", this.onSettled, true);
    controllers.set(view, this);
  }

  destroy() {
    this.cancel();
    cancelAnimationFrame(this.frame);
    clearTimeout(this.hideTimer);
    this.view.dom.removeEventListener("keydown", this.onTyping);
    this.view.dom.removeEventListener("beforeinput", this.onTyping);
    this.view.dom.removeEventListener("pointerdown", this.onEditorPointerDown);
    document.removeEventListener("pointermove", this.onHover);
    document.removeEventListener("scroll", this.schedulePlace, true);
    window.removeEventListener("resize", this.schedulePlace);
    document.removeEventListener("animationend", this.onSettled, true);
    document.removeEventListener("transitionend", this.onSettled, true);
    this.layer.remove();
    controllers.delete(this.view);
  }

  update(previous: EditorState) {
    if (this.session) {
      if (!this.view.editable || this.view.state.doc !== previous.doc) {
        queueMicrotask(() => this.cancel());
      }
      return;
    }
    if (!this.view.editable) {
      this.hide();
      return;
    }
    if (!hoverCapable()) this.followSelection();
    this.schedulePlace();
  }

  get dragging() {
    return !!this.session?.started;
  }

  begin(
    source: BlockUnit,
    event: { clientX: number; clientY: number; pointerType: string },
  ) {
    this.cancel();
    this.session = {
      source,
      pointerType: event.pointerType,
      startX: event.clientX,
      startY: event.clientY,
      x: event.clientX,
      y: event.clientY,
      started: false,
      landing: null,
      preview: null,
      frame: 0,
    };
  }

  lift(
    source: BlockUnit,
    event: { clientX: number; clientY: number; pointerType: string },
  ) {
    this.begin(source, event);
    this.start();
  }

  move(clientX: number, clientY: number) {
    const session = this.session;
    if (!session) return;
    session.x = clientX;
    session.y = clientY;
    if (!session.started) {
      const distance = Math.hypot(
        clientX - session.startX,
        clientY - session.startY,
      );
      if (distance < DRAG_START_PX) return;
      this.start();
    }
    this.track();
  }

  finish() {
    const session = this.session;
    if (!session) return;
    if (!session.started) {
      this.session = null;
      this.selectBlock(session.source);
      return;
    }
    const landing = session.landing;
    this.end();
    const source = this.currentSource(session.source);
    if (!landing || !source || !this.view.editable) return;
    const tr = moveBlock(this.view.state, source, landing.slot);
    if (!tr) return;
    this.view.dispatch(tr.scrollIntoView());
    this.view.dispatch(historyBoundary(this.view.state));
    if (session.pointerType === "mouse") this.view.focus();
  }

  cancel() {
    if (this.session?.started) this.end();
    this.session = null;
  }

  private currentSource(source: BlockUnit) {
    const { doc } = this.view.state;
    if (
      source.pos < 0 ||
      source.pos + source.node.nodeSize > doc.content.size
    ) {
      return null;
    }
    return doc.nodeAt(source.pos) === source.node ? source : null;
  }

  private start() {
    const session = this.session;
    if (!session) return;
    session.started = true;
    clearTimeout(this.hideTimer);
    this.view.dispatch(
      this.view.state.tr.setMeta(dragSourceKey, session.source.pos),
    );
    session.preview = createPreview(session.source.node);
    document.body.append(session.preview);
    document.body.classList.add("is-block-dragging");
    this.layer.classList.add("is-dragging");
    this.track();
    this.loop();
  }

  private end() {
    const session = this.session;
    this.session = null;
    if (!session) return;
    cancelAnimationFrame(session.frame);
    session.preview?.remove();
    document.body.classList.remove("is-block-dragging");
    this.layer.classList.remove("is-dragging");
    this.line.classList.remove("is-visible");
    if (!this.view.isDestroyed) {
      this.view.dispatch(this.view.state.tr.setMeta(dragSourceKey, null));
    }
  }

  private track() {
    const session = this.session;
    if (!session?.started) return;
    if (!this.currentSource(session.source)) {
      this.cancel();
      return;
    }
    this.placePreview(session);
    session.landing = landingAt(
      this.view,
      session.source,
      session.x,
      session.y,
    );
    this.drawLine(session.landing);
  }

  private placePreview(session: DragSession) {
    const preview = session.preview;
    if (!preview) return;
    const touch = session.pointerType !== "mouse";
    const width = preview.offsetWidth;
    const height = preview.offsetHeight;
    const x = touch ? session.x - width / 2 : session.x + 14;
    const y = touch ? session.y - height - 36 : session.y + 10;
    const left = Math.max(8, Math.min(x, window.innerWidth - width - 8));
    preview.style.transform = `translate(${left}px, ${Math.max(8, y)}px)`;
  }

  private drawLine(landing: Landing | null) {
    if (!landing) {
      this.line.classList.remove("is-visible");
      return;
    }
    const host = this.hostBox();
    this.line.style.transform = `translate(${landing.left - host.left}px, ${landing.y - host.top}px)`;
    this.line.style.width = `${landing.right - landing.left}px`;
    this.line.classList.add("is-visible");
  }

  private loop() {
    const session = this.session;
    if (!session?.started) return;
    const scroller = scrollerOf(this.view.dom);
    const bounds =
      scroller === document.scrollingElement
        ? { top: 0, bottom: window.innerHeight }
        : scroller.getBoundingClientRect();
    const top = Math.max(bounds.top, 0);
    const bottom = Math.min(
      bounds.bottom,
      window.innerHeight,
      dockTopEdge() ?? Infinity,
    );
    const speed =
      session.y < top + EDGE_SCROLL_PX
        ? -EDGE_SCROLL_SPEED * (1 - (session.y - top) / EDGE_SCROLL_PX)
        : session.y > bottom - EDGE_SCROLL_PX
          ? EDGE_SCROLL_SPEED * (1 - (bottom - session.y) / EDGE_SCROLL_PX)
          : 0;
    if (speed !== 0) {
      scroller.scrollTop += Math.max(
        -EDGE_SCROLL_SPEED,
        Math.min(EDGE_SCROLL_SPEED, speed),
      );
      this.track();
    }
    session.frame = requestAnimationFrame(() => this.loop());
  }

  private selectBlock(unit: BlockUnit) {
    const source = this.currentSource(unit);
    if (!source || !this.view.editable) return;
    if (!NodeSelection.isSelectable(source.node)) return;
    const { state } = this.view;
    this.view.dispatch(
      state.tr.setSelection(NodeSelection.create(state.doc, source.pos)),
    );
    if (hoverCapable()) this.view.focus();
  }

  private createGrip(lane: "outer" | "inner") {
    const grip = document.createElement("button");
    grip.type = "button";
    grip.className = `block-grip block-grip--${lane}`;
    grip.tabIndex = -1;
    grip.setAttribute(
      "aria-label",
      lane === "outer" ? "Move block" : "Move block inside the column",
    );
    grip.title = "Drag to move";
    grip.append(gripIcon());
    grip.addEventListener("pointerdown", event => {
      const unit = lane === "outer" ? this.outer : this.inner;
      if (!unit || !this.view.editable) return;
      if (event.pointerType === "mouse" && event.button !== 0) return;
      event.preventDefault();
      event.stopPropagation();
      grip.setPointerCapture(event.pointerId);
      this.begin(unit, event);
    });
    grip.addEventListener("pointermove", event => {
      if (grip.hasPointerCapture(event.pointerId))
        this.move(event.clientX, event.clientY);
    });
    grip.addEventListener("pointerup", event => {
      if (!grip.hasPointerCapture(event.pointerId)) return;
      grip.releasePointerCapture(event.pointerId);
      this.finish();
    });
    grip.addEventListener("pointercancel", () => this.cancel());
    grip.addEventListener("lostpointercapture", () => {
      if (this.session && !this.session.started) this.session = null;
    });
    grip.addEventListener("keydown", event => {
      if (event.key === "Escape") this.cancel();
    });
    return grip;
  }

  private onSettled = (event: Event) => {
    const target = event.target;
    if (target instanceof Node && target.contains(this.view.dom)) {
      this.schedulePlace();
    }
  };

  private onTyping = () => {
    if (this.session) return;
    this.typing = true;
    this.hide();
  };

  private onEditorPointerDown = () => {
    this.typing = false;
  };

  private onHover = (event: PointerEvent) => {
    if (event.pointerType !== "mouse" || this.session) return;
    if (!this.view.editable) return;
    const target = event.target as Node | null;
    if (target && this.layer.contains(target)) {
      clearTimeout(this.hideTimer);
      return;
    }
    const content = boxOf(this.view, -1);
    if (!content) return;
    const outer = this.outerAt(content, event.clientY);
    const outerBox = outer ? boxOf(this.view, outer.pos) : null;
    const left = Math.min(content.left, outerBox?.left ?? Infinity);
    const right = Math.max(content.right, outerBox?.right ?? -Infinity);
    const inside =
      !!outer &&
      event.clientY >= content.top - 4 &&
      event.clientY <= content.bottom + 4 &&
      event.clientX >= left - GUTTER_REACH_PX &&
      event.clientX <= right + GUTTER_REACH_PX;
    if (!inside) {
      this.hovering = false;
      this.hideSoon();
      return;
    }
    this.hovering = true;
    this.typing = false;
    const overBlock =
      !!outerBox &&
      event.clientX >= outerBox.left &&
      event.clientX <= outerBox.right;
    this.show(
      outer,
      overBlock ? this.innerAt(event.clientX, event.clientY) : null,
    );
  };

  private unitsAt(x: number, y: number) {
    const hit = this.view.posAtCoords({ left: x, top: y });
    if (!hit) return { outer: null, inner: null };
    const { doc } = this.view.state;
    const pos =
      hit.inside >= 0 && doc.nodeAt(hit.inside)?.isAtom ? hit.inside : hit.pos;
    return outerAndInner(doc, unitChain(doc, pos));
  }

  private outerAt(content: { left: number; right: number }, y: number) {
    return this.unitsAt((content.left + content.right) / 2, y).outer;
  }

  private innerAt(x: number, y: number) {
    return this.unitsAt(x, y).inner;
  }

  private followSelection() {
    const state = this.view.state;
    const selected = state.selection instanceof NodeSelection;
    if (
      !this.view.editable ||
      this.typing ||
      (!selected && !this.view.hasFocus())
    ) {
      this.hide();
      return;
    }
    const { outer, inner } = unitsAtSelection(state);
    this.show(outer, inner);
  }

  private show(outer: BlockUnit | null, inner: BlockUnit | null) {
    clearTimeout(this.hideTimer);
    this.outer = outer;
    this.inner = inner;
    this.schedulePlace();
  }

  private hide() {
    clearTimeout(this.hideTimer);
    this.outer = null;
    this.inner = null;
    this.place();
  }

  private hideSoon() {
    clearTimeout(this.hideTimer);
    this.hideTimer = setTimeout(() => {
      if (!this.hovering) this.hide();
    }, HIDE_DELAY_MS);
  }

  private schedulePlace = () => {
    cancelAnimationFrame(this.frame);
    this.frame = requestAnimationFrame(() => this.place());
  };

  private hostBox() {
    return this.layer.parentElement!.getBoundingClientRect();
  }

  private place() {
    if (this.view.isDestroyed) return;
    const host = this.hostBox();
    const content = boxOf(this.view, -1);
    const outer = this.spotFor(this.outer, content, "outer");
    const inner = this.spotFor(this.inner, content, "inner");
    if (outer?.pill && inner && Math.abs(outer.y - inner.y) < PILL_HEIGHT) {
      inner.x = Math.min(inner.x, outer.x - PILL_WIDTH - GRIP_GAP);
    }
    this.drawGrip(this.outerGrip, outer, host);
    this.drawGrip(this.innerGrip, inner, host);
  }

  private spotFor(
    unit: BlockUnit | null,
    content: ReturnType<typeof boxOf>,
    lane: "outer" | "inner",
  ): GripSpot | null {
    const live = unit ? this.currentSource(unit) : null;
    const centre = live ? firstLineCentre(this.view, live) : null;
    const box = live ? boxOf(this.view, live.pos) : null;
    if (!live || centre === null || !box) return null;
    if (lane === "outer" && hoverCapable()) {
      const rowGrips =
        live.node.type.spec.tableRole === "table" ? TABLE_GRIP_LANE_PX : 0;
      const x =
        Math.min(box.left, content?.left ?? Infinity) -
        GRIP_WIDTH -
        GRIP_GAP -
        rowGrips;
      if (x >= this.leftClip() + MARGIN_CLEARANCE_PX) {
        return { x, y: centre - GRIP_HEIGHT / 2, pill: false };
      }
    }
    const edgeClearance = hoverCapable() ? MARGIN_CLEARANCE_PX : SYSTEM_EDGE_PX;
    const farRight = window.innerWidth - PILL_WIDTH - edgeClearance;
    const hungY = this.pillTop(live, box.top);
    const x = Math.min(
      Math.max(box.right, content?.right ?? 0) - PILL_WIDTH,
      farRight,
      this.leftOfTaskMenu(live, hungY + PILL_HEIGHT / 2, PILL_WIDTH),
    );
    const above = lineAbove(this.view, live);
    const pastLineEnd =
      above && above.bottom > hungY + PILL_TEXT_SLACK_PX
        ? Math.min(farRight, above.right + GRIP_GAP)
        : x;
    return {
      x: this.clearOfControls(Math.max(x, pastLineEnd), hungY),
      y: hungY,
      pill: true,
    };
  }

  private pillTop(unit: BlockUnit, blockTop: number) {
    const hung = blockTop - PILL_RISE;
    const above = lineAbove(this.view, unit);
    const own = firstLineBounds(this.view, unit);
    if (!above || !own || above.bottom <= hung + PILL_TEXT_SLACK_PX)
      return hung;
    const centred = (above.bottom + own.top) / 2 - PILL_HEIGHT / 2;
    return Math.max(
      blockTop - PILL_HEIGHT,
      Math.min(centred, blockTop - PILL_MIN_RISE),
    );
  }

  private clearOfControls(x: number, y: number) {
    let left = x;
    for (let pass = 0; pass < MAX_CLEARANCE_PASSES; pass += 1) {
      const control = this.controlUnder(left, y);
      if (!control) break;
      left = control.left - GRIP_GAP - PILL_WIDTH;
    }
    return left;
  }

  private controlUnder(x: number, y: number) {
    const points = [
      [x + PILL_WIDTH / 2, y + PILL_HEIGHT / 2],
      [x + 3, y + 3],
      [x + PILL_WIDTH - 3, y + 3],
      [x + 3, y + PILL_HEIGHT - 3],
      [x + PILL_WIDTH - 3, y + PILL_HEIGHT - 3],
    ];
    for (const [px, py] of points) {
      for (const hit of document.elementsFromPoint(px, py)) {
        const control = hit.closest(CONTROL_SELECTOR);
        if (control && !this.ownsControl(control)) {
          return control.getBoundingClientRect();
        }
      }
    }
    return null;
  }

  private ownsControl(control: Element) {
    return (
      this.layer.contains(control) ||
      this.view.dom.contains(control) ||
      !!control.closest(".table-controls, .table-menus")
    );
  }

  private leftClip() {
    const scroller = scrollerOf(this.view.dom);
    return scroller === document.scrollingElement
      ? 0
      : scroller.getBoundingClientRect().left;
  }

  private leftOfTaskMenu(unit: BlockUnit, centre: number, width: number) {
    const dom = this.view.nodeDOM(unit.pos);
    const menu =
      dom instanceof HTMLElement
        ? dom.querySelector(".task-menu-button")
        : null;
    const box = menu?.getBoundingClientRect();
    if (!box || centre < box.top - 12 || centre > box.bottom + 12) {
      return Infinity;
    }
    return box.left - TASK_MENU_REACH_PX - width - GRIP_GAP;
  }

  private drawGrip(
    grip: HTMLButtonElement,
    spot: GripSpot | null,
    host: DOMRect,
  ) {
    if (!spot) {
      grip.classList.remove("is-visible");
      return;
    }
    grip.classList.toggle("is-pill", spot.pill);
    grip.style.transform = `translate(${spot.x - host.left}px, ${spot.y - host.top}px)`;
    grip.classList.add("is-visible");
  }
}

export const BlockHandles = Extension.create({
  name: "blockHandles",

  addProseMirrorPlugins() {
    return [
      new Plugin<number | null>({
        key: dragSourceKey,
        state: {
          init: () => null,
          apply(tr, value) {
            const meta = tr.getMeta(dragSourceKey) as number | null | undefined;
            if (meta !== undefined) return meta;
            return value === null ? null : tr.mapping.map(value);
          },
        },
        props: {
          decorations(state) {
            const pos = dragSourceKey.getState(state);
            const node =
              pos === null || pos === undefined ? null : state.doc.nodeAt(pos);
            if (pos === null || pos === undefined || !node) return null;
            return DecorationSet.create(state.doc, [
              Decoration.node(pos, pos + node.nodeSize, {
                class: "is-block-drag-source",
              }),
            ]);
          },
        },
        view(view) {
          const controller = new BlockHandlesController(view);
          return {
            update: (_view, previous) => controller.update(previous),
            destroy: () => controller.destroy(),
          };
        },
      }),
    ];
  },
});
