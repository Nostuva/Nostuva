import { getContext, setContext } from "svelte";
import type { Attachment } from "svelte/attachments";
import {
  cardActivation,
  remeasureMasonry,
  type Activation,
} from "$lib/attachments";
import {
  cardVariantFor,
  readColumnTracks,
  type MemoryLayout,
} from "$lib/utils/memoryLayout";
import { rememberMemoryList } from "$lib/utils/memoryListContext";
import type { MemoryList } from "$lib/utils/memoryNeighbours";
import type { Memory } from "$types";
import {
  neighbourOf,
  visualOrder,
  type FocusMove,
  type TileRect,
} from "./gridFocus";
import { memoryLayout } from "./memoryLayout.svelte";
import { MemorySelection } from "./memorySelection.svelte";
import type { VirtualMasonry } from "./virtualMasonry.svelte";

export type CardMenuState = {
  memory: Memory;
  opener: HTMLElement;
  origin: Activation["origin"];
  x: number;
  y: number;
};

const CONTEXT_KEY = Symbol("memory-grid");

const MEMORY_GRID_BASE_CLASS =
  "relative grid grid-flow-dense auto-rows-[1px] grid-cols-1 gap-x-2 gap-y-0";

const MEMORY_GRID_LAYOUT_CLASS: Record<MemoryLayout, string> = {
  compact:
    "min-[320px]:grid-cols-[repeat(auto-fill,minmax(min(10.5rem,calc((100%_-_1rem)_/_3)),1fr))]",
  normal:
    "min-[320px]:grid-cols-[repeat(auto-fill,minmax(min(17.5rem,calc((100%_-_0.5rem)_/_2)),1fr))]",
  wide: "grid-cols-[repeat(auto-fill,minmax(min(25rem,100%),1fr))]",
};

export function memoryGridClass(layout: MemoryLayout): string {
  return `${MEMORY_GRID_BASE_CLASS} ${MEMORY_GRID_LAYOUT_CLASS[layout]}`;
}

const MEMORY_PAGE_BASE_CLASS = "relative z-10 p-3 text-white/90 sm:p-4";

const MEMORY_PAGE_COMPACT_CLASS =
  "pt-[calc(var(--app-safe-area-top)+var(--app-top-gap))] pb-[calc(var(--app-safe-area-bottom)+88px)] sm:pt-[calc(var(--app-safe-area-top)+var(--app-top-gap))]";

const MEMORY_PAGE_ROW_CLASS = "pt-[60px] sm:pt-[60px]";

export function memoryPageClass(compact: boolean): string {
  return `${MEMORY_PAGE_BASE_CLASS} ${compact ? MEMORY_PAGE_COMPACT_CLASS : MEMORY_PAGE_ROW_CLASS}`;
}

type ScrollAnchor = { id: string; top: number };

export class MemoryGrid {
  selection = new MemorySelection();
  menu = $state<CardMenuState | null>(null);
  selectable = $state(true);
  root: HTMLElement | null = null;
  listContext: (() => MemoryList) | null = null;
  /** Set when tiles are virtualized: positions then come from the packer. */
  virtual: VirtualMasonry | null = null;
  columnWidth = $state(0);
  columns = $state(1);
  ready = $derived(this.columnWidth > 0);
  variant = $derived(cardVariantFor(this.columnWidth));
  #anchor: ScrollAnchor | null = null;

  observe: Attachment<HTMLElement> = root => {
    this.root = root;
    const observer = new ResizeObserver(() => this.#measure(root));
    observer.observe(root);

    $effect.pre(() => {
      void memoryLayout.current;
      this.#anchor = this.#captureAnchor();
    });

    $effect(() => {
      void memoryLayout.current;
      this.#measure(root);
      const anchor = this.#anchor;
      this.#anchor = null;
      void remeasureMasonry().then(() => {
        if (anchor) this.#restore(anchor);
      });
    });

    return () => {
      observer.disconnect();
      this.root = null;
    };
  };

  #measure(root: HTMLElement) {
    const tracks = readColumnTracks(getComputedStyle(root).gridTemplateColumns);
    this.columnWidth = tracks.width;
    this.columns = Math.max(tracks.columns, 1);
  }

  #captureAnchor(): ScrollAnchor | null {
    if (!this.root || window.scrollY === 0) return null;
    let anchor: (ScrollAnchor & { left: number }) | null = null;
    for (const card of this.root.querySelectorAll<HTMLElement>(
      ".memory-card[data-memory-id]",
    )) {
      const rect = card.getBoundingClientRect();
      if (rect.top < 0) continue;
      const better =
        !anchor ||
        rect.top < anchor.top ||
        (rect.top === anchor.top && rect.left < anchor.left);
      if (better) {
        anchor = { id: card.dataset.memoryId!, top: rect.top, left: rect.left };
      }
    }
    return anchor && { id: anchor.id, top: anchor.top };
  }

  #restore(anchor: ScrollAnchor) {
    const card = this.root?.querySelector<HTMLElement>(
      `.memory-card[data-memory-id="${CSS.escape(anchor.id)}"]`,
    );
    if (!card) return;
    const delta = card.getBoundingClientRect().top - anchor.top;
    if (Math.abs(delta) > 1) window.scrollBy({ top: delta, behavior: "auto" });
  }

  activation(memory: Memory): Attachment<HTMLElement> {
    return cardActivation({
      enabled: () => this.selectable && !this.selection.active,
      onActivate: ({ element, origin, x, y }) => {
        this.menu = { memory, opener: element, origin, x, y };
      },
    });
  }

  closeMenu() {
    this.menu = null;
  }

  rememberList() {
    if (this.listContext) rememberMemoryList(this.listContext());
  }

  openMenuFromClick(memory: Memory, opener: HTMLElement, event: MouseEvent) {
    const rect = opener.getBoundingClientRect();
    const fromKeyboard = event.detail === 0;
    const fromTouch = (event as PointerEvent).pointerType === "touch";
    this.menu = {
      memory,
      opener,
      origin: fromKeyboard ? "keyboard" : fromTouch ? "touch" : "mouse",
      x: fromKeyboard ? rect.left + rect.width / 2 : event.clientX,
      y: fromKeyboard ? rect.top + rect.height / 2 : event.clientY,
    };
  }

  #tileRects(): TileRect[] {
    if (this.virtual) return this.virtual.tileRects();
    const cards = this.root?.querySelectorAll<HTMLElement>(
      ".memory-card[data-memory-id]",
    );
    if (!cards) return [];
    return Array.from(cards, card => {
      const { left, top, width, height } = card.getBoundingClientRect();
      return { id: card.dataset.memoryId!, left, top, width, height };
    });
  }

  visualOrder(): string[] {
    return visualOrder(this.#tileRects());
  }

  #tileAnchor(id: string): HTMLElement | null {
    return (
      this.root?.querySelector<HTMLElement>(
        `.memory-card[data-memory-id="${CSS.escape(id)}"] > a`,
      ) ?? null
    );
  }

  #focusTile(id: string): boolean {
    const anchor = this.#tileAnchor(id);
    if (anchor) {
      anchor.focus();
      return true;
    }
    const top = this.virtual?.topOf(id);
    if (top === null || top === undefined) return false;
    window.scrollTo({
      top: Math.max(0, top - window.innerHeight / 3),
      behavior: "auto",
    });
    const focusWhenMounted = (attempt: number) => {
      const mounted = this.#tileAnchor(id);
      if (mounted) mounted.focus();
      else if (attempt < 6)
        requestAnimationFrame(() => focusWhenMounted(attempt + 1));
    };
    requestAnimationFrame(() => focusWhenMounted(0));
    return true;
  }

  focusResults(): boolean {
    const first = this.visualOrder()[0];
    return first !== undefined && this.#focusTile(first);
  }

  moveFocus(fromId: string, move: FocusMove): boolean {
    const target = neighbourOf(this.#tileRects(), fromId, move);
    return target !== null && this.#focusTile(target);
  }

  handleClick(event: MouseEvent, memory: Memory): boolean {
    if (!this.selectable) return false;
    const modified = event.metaKey || event.ctrlKey;
    if (!this.selection.active && !modified && !event.shiftKey) return false;

    event.preventDefault();
    if (event.shiftKey && this.selection.active) {
      this.selection.range(this.visualOrder(), memory.id);
    } else {
      this.selection.toggle(memory.id);
    }
    return true;
  }
}

export function setMemoryGrid(grid: MemoryGrid) {
  setContext(CONTEXT_KEY, grid);
}

export function getMemoryGrid(): MemoryGrid {
  return getContext<MemoryGrid>(CONTEXT_KEY);
}
