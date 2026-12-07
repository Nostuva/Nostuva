import { Extension, type Editor } from "@tiptap/core";
import { Plugin, PluginKey, type EditorState } from "@tiptap/pm/state";
import { columnResizingPluginKey } from "@tiptap/pm/tables";
import type { EditorView } from "@tiptap/pm/view";
import {
  fadesFor,
  scrollForPointer,
  scrollMetrics,
  type ScrollMetrics,
} from "./scrollBar";
import {
  openTableMenu,
  type OpenTableMenu,
  type TableMenuItem,
} from "./tableMenu";
import {
  caretTableWrapper,
  selectColumnOf,
  selectFirstCell,
  selectRowOf,
  setPinFirstColumn,
} from "./tableModel";
import { PIN_FIRST_COLUMN_CLASS } from "./tableNode";

const HIDE_DELAY_MS = 260;
const BAR_GAP_PX = 3;
const BAR_TOUCH_GAP_PX = 44;
const SYSTEM_EDGE_PX = 30;
const COLUMN_GRIP_RISE_PX = 28;
const COLUMN_GRIP_BLEED_PX = 8;
const BADGE_RISE_PX = 30;
const MIN_COLUMN_GRIP_PX = 24;
const CORNER_PX = 16;

const controllers = new WeakMap<EditorView, TableControlsController>();
const controlsKey = new PluginKey("tableControls");

function coarsePointer() {
  return matchMedia("(pointer: coarse)").matches;
}

function toggleProperty(node: HTMLElement, name: string, value: string | null) {
  if (value === null) node.style.removeProperty(name);
  else node.style.setProperty(name, value);
}

function element(className: string, tag = "div") {
  const node = document.createElement(tag);
  node.className = className;
  return node;
}

interface Bar {
  track: HTMLElement;
  thumb: HTMLElement;
}

class TableControlsController {
  private readonly layer = element("table-controls");
  private readonly menuLayer = element("table-menus");
  private readonly badge = element("table-width-badge");
  private readonly bars = new Map<HTMLElement, Bar>();
  private readonly rowGrips: HTMLButtonElement[] = [];
  private readonly columnGrips: HTMLButtonElement[] = [];
  private readonly corner: HTMLButtonElement;
  private hovered: HTMLElement | null = null;
  private menuWrapper: HTMLElement | null = null;
  private menu: OpenTableMenu | null = null;
  private hideTimer: ReturnType<typeof setTimeout> | undefined;
  private frame = 0;
  private readonly resizeObserver: ResizeObserver;

  constructor(
    private readonly view: EditorView,
    private readonly editor: Editor,
  ) {
    this.corner = this.createGrip(
      "table-grip table-grip--corner",
      "Table options",
    );
    this.corner.innerHTML =
      '<svg viewBox="0 0 10 10" aria-hidden="true"><path d="M1 1h8v8H1zM1 5h8M5 1v8"/></svg>';
    this.corner.addEventListener("click", () => this.openCornerMenu());
    this.layer.append(this.corner, this.badge);
    const host = view.dom.parentElement;
    host?.append(this.layer, this.menuLayer);
    document.addEventListener("pointermove", this.onPointerMove, {
      passive: true,
    });
    document.addEventListener("pointerup", this.schedule, { passive: true });
    document.addEventListener("pointercancel", this.schedule, {
      passive: true,
    });
    document.addEventListener("scroll", this.schedule, {
      capture: true,
      passive: true,
    });
    window.addEventListener("resize", this.schedule);
    document.addEventListener("animationend", this.onSettled, true);
    document.addEventListener("transitionend", this.onSettled, true);
    this.resizeObserver = new ResizeObserver(this.schedule);
    this.resizeObserver.observe(view.dom);
    controllers.set(view, this);
    this.schedule();
  }

  destroy() {
    cancelAnimationFrame(this.frame);
    clearTimeout(this.hideTimer);
    this.menu?.close();
    this.resizeObserver.disconnect();
    document.removeEventListener("pointermove", this.onPointerMove);
    document.removeEventListener("pointerup", this.schedule);
    document.removeEventListener("pointercancel", this.schedule);
    document.removeEventListener("scroll", this.schedule, true);
    window.removeEventListener("resize", this.schedule);
    document.removeEventListener("animationend", this.onSettled, true);
    document.removeEventListener("transitionend", this.onSettled, true);
    this.layer.remove();
    this.menuLayer.remove();
    controllers.delete(this.view);
  }

  update(previous: EditorState) {
    if (!this.view.state.selection.eq(previous.selection)) {
      this.revealCaretBesidePin();
    }
    this.schedule();
  }

  private schedule = () => {
    cancelAnimationFrame(this.frame);
    this.frame = requestAnimationFrame(() => this.refresh());
  };

  private onSettled = (event: Event) => {
    const target = event.target;
    if (target instanceof Node && target.contains(this.view.dom)) {
      this.schedule();
    }
  };

  private onPointerMove = (event: PointerEvent) => {
    if (this.dragging()) this.schedule();
    if (event.pointerType !== "mouse" || !this.view.editable) return;
    const target = event.target as Element | null;
    if (
      !target ||
      this.layer.contains(target) ||
      this.menuLayer.contains(target)
    ) {
      clearTimeout(this.hideTimer);
      return;
    }
    const wrapper = target.closest<HTMLElement>(".tableWrapper");
    if (wrapper && this.view.dom.contains(wrapper)) {
      clearTimeout(this.hideTimer);
      if (wrapper !== this.hovered) {
        this.hovered = wrapper;
        this.schedule();
      }
      return;
    }
    if (!this.hovered) return;
    clearTimeout(this.hideTimer);
    this.hideTimer = setTimeout(() => {
      this.hovered = null;
      this.schedule();
    }, HIDE_DELAY_MS);
  };

  private wrappers() {
    return [...this.view.dom.querySelectorAll<HTMLElement>(".tableWrapper")];
  }

  private activeWrapper() {
    if (!this.view.editable) return null;
    const candidates = [
      this.menuWrapper,
      this.hovered,
      caretTableWrapper(this.view),
    ];
    return candidates.find(item => item?.isConnected) ?? null;
  }

  private dragging() {
    return !!this.draggedCell();
  }

  private draggedCell(): HTMLElement | null {
    const state = columnResizingPluginKey.getState(this.view.state);
    if (state?.dragging && state.activeHandle > -1) {
      const cell = this.view.nodeDOM(state.activeHandle);
      if (cell instanceof HTMLElement) return cell;
    }
    return (
      this.view.dom
        .querySelector(".table-col-grip.is-dragging")
        ?.closest<HTMLElement>("td, th") ?? null
    );
  }

  private refresh() {
    if (this.view.isDestroyed) return;
    const host = this.layer.parentElement!.getBoundingClientRect();
    this.syncBars(host);
    this.syncGrips(this.activeWrapper(), host);
    this.syncBadge(host);
    this.menu?.reposition();
    if (this.dragging()) this.schedule();
  }

  private syncBars(host: DOMRect) {
    const wrappers = this.wrappers();
    for (const [wrapper, bar] of this.bars) {
      if (wrappers.includes(wrapper)) continue;
      bar.track.remove();
      this.bars.delete(wrapper);
    }
    for (const wrapper of wrappers) {
      const pinned = wrapper.classList.contains(PIN_FIRST_COLUMN_CLASS);
      const box = wrapper.getBoundingClientRect();
      const edge = coarsePointer() ? SYSTEM_EDGE_PX : 0;
      const trackLeft = Math.max(box.left, edge);
      const trackWidth = Math.max(
        0,
        Math.min(box.right, window.innerWidth - edge) - trackLeft,
      );
      const metrics = scrollMetrics(
        wrapper.clientWidth,
        wrapper.scrollWidth,
        wrapper.scrollLeft,
        trackWidth,
      );
      const fades = fadesFor(wrapper.scrollLeft, metrics?.max ?? 0, pinned);
      wrapper.style.setProperty("--fade-left", `${fades.left}px`);
      wrapper.style.setProperty("--fade-right", `${fades.right}px`);
      wrapper.toggleAttribute("data-faded", fades.left + fades.right > 0);
      this.syncTouchMargins(wrapper, !!metrics);
      this.syncPinWidth(wrapper, pinned);
      const bar = this.barFor(wrapper);
      if (!metrics) {
        bar.track.classList.remove("is-visible");
        continue;
      }
      bar.track.style.transform = `translate(${trackLeft - host.left}px, ${box.bottom - host.top + BAR_GAP_PX}px)`;
      bar.track.style.width = `${trackWidth}px`;
      bar.thumb.style.width = `${metrics.thumbWidth}px`;
      bar.thumb.style.transform = `translateX(${metrics.thumbLeft}px)`;
      bar.track.classList.add("is-visible");
    }
  }

  private syncTouchMargins(wrapper: HTMLElement, overflowing: boolean) {
    const touch = coarsePointer();
    toggleProperty(
      wrapper,
      "--bar-gap",
      touch && overflowing ? `${BAR_TOUCH_GAP_PX}px` : null,
    );
    toggleProperty(
      wrapper,
      "--bar-top",
      touch && this.view.editable ? `${COLUMN_GRIP_RISE_PX}px` : null,
    );
  }

  private syncPinWidth(wrapper: HTMLElement, pinned: boolean) {
    const first = wrapper.querySelector<HTMLElement>("tr > :first-child");
    wrapper.style.setProperty(
      "--pin-width",
      pinned && first ? `${first.getBoundingClientRect().width}px` : "0px",
    );
  }

  private revealCaretBesidePin() {
    const wrapper = caretTableWrapper(this.view);
    if (!wrapper?.classList.contains(PIN_FIRST_COLUMN_CLASS)) return;
    const pinWidth = parseFloat(wrapper.style.getPropertyValue("--pin-width"));
    if (!pinWidth) return;
    const caret = this.view.coordsAtPos(this.view.state.selection.from);
    const hidden = wrapper.getBoundingClientRect().left + pinWidth - caret.left;
    const cell = this.view.domAtPos(this.view.state.selection.from).node;
    const inFirst = (
      cell instanceof Element ? cell : cell.parentElement
    )?.closest("tr > :first-child");
    if (hidden > 0 && !inFirst) wrapper.scrollLeft -= hidden + 8;
  }

  private barFor(wrapper: HTMLElement): Bar {
    const known = this.bars.get(wrapper);
    if (known) return known;
    const track = element("table-scroll-bar");
    track.setAttribute("role", "scrollbar");
    track.setAttribute("aria-orientation", "horizontal");
    track.setAttribute("aria-label", "Scroll table sideways");
    track.setAttribute("data-owns-swipe", "");
    const thumb = element("table-scroll-bar__thumb");
    track.append(thumb);
    track.addEventListener("pointerdown", event =>
      this.dragBar(wrapper, track, thumb, event),
    );
    this.layer.append(track);
    const bar = { track, thumb };
    this.bars.set(wrapper, bar);
    return bar;
  }

  private metricsOf(
    wrapper: HTMLElement,
    track: HTMLElement,
  ): ScrollMetrics | null {
    return scrollMetrics(
      wrapper.clientWidth,
      wrapper.scrollWidth,
      wrapper.scrollLeft,
      track.getBoundingClientRect().width,
    );
  }

  private dragBar(
    wrapper: HTMLElement,
    track: HTMLElement,
    thumb: HTMLElement,
    event: PointerEvent,
  ) {
    const metrics = this.metricsOf(wrapper, track);
    if (!metrics || (event.pointerType === "mouse" && event.button !== 0))
      return;
    event.preventDefault();
    const trackBox = track.getBoundingClientRect();
    const thumbBox = thumb.getBoundingClientRect();
    const onThumb =
      event.clientX >= thumbBox.left && event.clientX <= thumbBox.right;
    const grab = onThumb
      ? event.clientX - thumbBox.left
      : metrics.thumbWidth / 2;
    const follow = (clientX: number) => {
      const live = this.metricsOf(wrapper, track);
      if (!live) return;
      wrapper.scrollLeft = scrollForPointer(
        live,
        trackBox.width,
        clientX - trackBox.left,
        grab,
      );
    };
    follow(event.clientX);
    track.setPointerCapture(event.pointerId);
    track.classList.add("is-dragging");
    const move = (next: PointerEvent) => follow(next.clientX);
    const finish = () => {
      track.classList.remove("is-dragging");
      track.removeEventListener("pointermove", move);
      track.removeEventListener("pointerup", finish);
      track.removeEventListener("pointercancel", finish);
    };
    track.addEventListener("pointermove", move);
    track.addEventListener("pointerup", finish);
    track.addEventListener("pointercancel", finish);
  }

  private createGrip(className: string, label: string) {
    const grip = element(className, "button") as HTMLButtonElement;
    grip.type = "button";
    grip.tabIndex = -1;
    grip.setAttribute("aria-label", label);
    grip.addEventListener("pointerdown", event => event.preventDefault());
    return grip;
  }

  private ensureGrips(
    pool: HTMLButtonElement[],
    count: number,
    kind: "row" | "column",
  ) {
    while (pool.length < count) {
      const grip = this.createGrip(
        `table-grip table-grip--${kind}`,
        `${kind} options`,
      );
      const index = pool.length;
      grip.addEventListener("click", () =>
        kind === "row" ? this.openRowMenu(index) : this.openColumnMenu(index),
      );
      pool.push(grip);
      this.layer.append(grip);
    }
    pool.forEach((grip, at) => grip.classList.toggle("is-visible", at < count));
  }

  private hideGrips() {
    this.ensureGrips(this.rowGrips, 0, "row");
    this.ensureGrips(this.columnGrips, 0, "column");
    this.corner.classList.remove("is-visible");
  }

  private syncGrips(wrapper: HTMLElement | null, host: DOMRect) {
    const table = wrapper?.querySelector("table");
    if (!wrapper || !table) {
      this.hideGrips();
      return;
    }
    const box = wrapper.getBoundingClientRect();
    const touch = coarsePointer();
    const zone = touch ? 44 : 14;
    const bleed = touch ? 14 : 0;
    const columnZone = touch ? COLUMN_GRIP_RISE_PX + COLUMN_GRIP_BLEED_PX : 14;
    const columnBleed = touch ? COLUMN_GRIP_BLEED_PX : 0;
    const rowBoxes = [...table.rows].map(row => row.getBoundingClientRect());
    const cells = [...(table.rows[0]?.cells ?? [])].map(cell =>
      cell.getBoundingClientRect(),
    );
    const pinEdge = wrapper.classList.contains(PIN_FIRST_COLUMN_CLASS)
      ? box.left + (cells[0]?.width ?? 0)
      : box.left;
    const visible = cells
      .map((rect, index) => ({
        index,
        left: Math.max(rect.left, box.left, index === 0 ? box.left : pinEdge),
        right: Math.min(rect.right, box.right),
      }))
      .filter(spot => spot.right - spot.left >= MIN_COLUMN_GRIP_PX);
    this.ensureGrips(this.rowGrips, rowBoxes.length, "row");
    this.ensureGrips(this.columnGrips, visible.length, "column");
    rowBoxes.forEach((rect, index) => {
      const grip = this.rowGrips[index];
      grip.style.cssText = `left:${box.left - host.left - zone + bleed}px;top:${rect.top - host.top + 2}px;width:${zone}px;height:${rect.height - 4}px;--bar-inset:${bleed + 6}px`;
    });
    visible.forEach((spot, order) => {
      const grip = this.columnGrips[order];
      grip.dataset.column = String(spot.index);
      grip.style.cssText = `left:${spot.left - host.left + 2}px;top:${box.top - host.top - columnZone + columnBleed}px;width:${spot.right - spot.left - 4}px;height:${columnZone}px;--bar-inset:${columnBleed + 6}px`;
    });
    this.corner.style.cssText = `left:${box.left - host.left - CORNER_PX}px;top:${box.top - host.top - CORNER_PX}px`;
    this.corner.classList.add("is-visible");
  }

  private syncBadge(host: DOMRect) {
    const cell = this.draggedCell();
    if (!cell) {
      this.badge.classList.remove("is-visible");
      return;
    }
    const rect = cell.getBoundingClientRect();
    this.badge.textContent = `${Math.round(rect.width)} px`;
    this.badge.style.transform = `translate(${rect.right - host.left}px, ${rect.top - host.top - BADGE_RISE_PX}px) translateX(-50%)`;
    this.badge.classList.add("is-visible");
  }

  private showMenu(
    anchor: HTMLElement,
    wrapper: HTMLElement,
    label: string,
    items: TableMenuItem[],
  ) {
    this.menu?.close();
    this.menuWrapper = wrapper;
    this.menu = openTableMenu(anchor, this.menuLayer, label, items, () => {
      this.menu = null;
      this.menuWrapper = null;
      if (!coarsePointer()) this.view.dom.focus({ preventScroll: true });
      this.schedule();
    });
  }

  private run(action: (chain: ReturnType<Editor["chain"]>) => boolean) {
    action(this.editor.chain());
  }

  private openRowMenu(index: number) {
    const wrapper = this.activeWrapper();
    const row = wrapper?.querySelectorAll("tr")[index];
    const anchor = this.rowGrips[index];
    const cell = row?.querySelector<HTMLElement>("td, th");
    if (!wrapper || !cell) return;
    selectRowOf(this.view, cell);
    const rowCount = wrapper.querySelectorAll("tr").length;
    const items: TableMenuItem[] = [
      {
        label: "Insert row above",
        run: () => this.run(c => c.addRowBefore().run()),
      },
      {
        label: "Insert row below",
        run: () => this.run(c => c.addRowAfter().run()),
      },
    ];
    if (index === 0) {
      items.push({
        label: "Header row",
        run: () => this.run(c => c.toggleHeaderRow().run()),
      });
    }
    items.push({
      label: "Delete row",
      danger: true,
      disabled: rowCount < 2,
      run: () => this.run(c => c.deleteRow().run()),
    });
    this.showMenu(anchor, wrapper, "Row", items);
  }

  private openColumnMenu(order: number) {
    const wrapper = this.activeWrapper();
    const anchor = this.columnGrips[order];
    const column = Number(anchor?.dataset.column);
    const cell = wrapper?.querySelector("tr")?.children[column];
    if (!wrapper || !(cell instanceof HTMLElement)) return;
    selectColumnOf(this.view, cell);
    const columnCount = wrapper.querySelector("tr")?.children.length ?? 0;
    this.showMenu(anchor, wrapper, "Column", [
      {
        label: "Insert column left",
        run: () => this.run(c => c.addColumnBefore().run()),
      },
      {
        label: "Insert column right",
        run: () => this.run(c => c.addColumnAfter().run()),
      },
      {
        label: "Delete column",
        danger: true,
        disabled: columnCount < 2,
        run: () => this.run(c => c.deleteColumn().run()),
      },
    ]);
  }

  private openCornerMenu() {
    const wrapper = this.activeWrapper();
    if (!wrapper) return;
    const pinned = wrapper.classList.contains(PIN_FIRST_COLUMN_CLASS);
    selectFirstCell(this.view, wrapper);
    this.showMenu(this.corner, wrapper, "Table", [
      {
        label: "Header row",
        run: () => this.run(c => c.toggleHeaderRow().run()),
      },
      {
        label: "Keep first column in view",
        checked: pinned,
        run: () => setPinFirstColumn(this.view, wrapper, !pinned),
      },
      {
        label: "Delete table",
        danger: true,
        run: () => this.run(c => c.deleteTable().run()),
      },
    ]);
  }
}

export function tableControlsFor(view: EditorView) {
  return controllers.get(view) ?? null;
}

export const TableControls = Extension.create({
  name: "tableControls",

  addProseMirrorPlugins() {
    const editor = this.editor;
    return [
      new Plugin({
        key: controlsKey,
        view(view) {
          const controller = new TableControlsController(view, editor);
          return {
            update: (_view, previous) => controller.update(previous),
            destroy: () => controller.destroy(),
          };
        },
      }),
    ];
  },
});
