import { virtualMasonryFor } from "$lib/runes/virtualMasonry.svelte";

// What "shown" means, read from the DOM only: stable hooks are `.memory-card`,
// `data-memory-id`, `data-memory-type`, the detail media classes and the PDF
// `data-first-page-rendered` flag. Nothing here reaches into component state.

export type Readiness = { ready: boolean; reason: string };

const decodes = new WeakMap<
  HTMLImageElement,
  { src: string; state: "wait" | "ok" | "broken" }
>();

/** Loaded and decoded (`decode()` resolved for the current source). */
export function imageState(img: HTMLImageElement): "wait" | "ok" | "broken" {
  if (!img.getAttribute("src")) return "wait";
  if (!img.complete) return "wait";
  if (img.naturalWidth === 0) return "broken";
  const src = img.currentSrc || img.src;
  let entry = decodes.get(img);
  if (!entry || entry.src !== src) {
    const fresh = { src, state: "wait" as "wait" | "ok" | "broken" };
    decodes.set(img, fresh);
    img.decode().then(
      () => (fresh.state = "ok"),
      () => (fresh.state = img.naturalWidth > 0 ? "ok" : "broken"),
    );
    entry = fresh;
  }
  return entry.state;
}

/** A thumbnail canvas painted by `paintThumbnail` (sized to the picture, not 300x150). */
export function canvasPainted(canvas: Element | null): boolean {
  if (!(canvas instanceof HTMLCanvasElement)) return false;
  if (canvas.classList.contains("invisible")) return false;
  const { width, height } = canvas;
  return width > 0 && height > 0 && !(width === 300 && height === 150);
}

export function cardReadiness(card: Element): Readiness {
  const figure = card.querySelector("figure[data-video-visible]");
  if (figure) {
    if (figure.getAttribute("data-video-visible") === "true")
      return { ready: true, reason: "video" };
    if (figure.querySelector("[data-video-placeholder]"))
      return { ready: true, reason: "video-placeholder" };
    const poster = figure.querySelector(":scope > img");
    if (!(poster instanceof HTMLImageElement))
      return { ready: false, reason: "video-no-poster" };
    const state = imageState(poster);
    return { ready: state !== "wait", reason: `poster-${state}` };
  }
  if (card.querySelector(".sheet.pending"))
    return { ready: false, reason: "page-pending" };
  let broken = false;
  for (const img of card.querySelectorAll("img")) {
    const state = imageState(img);
    if (state === "wait") return { ready: false, reason: "image" };
    if (state === "broken") broken = true;
  }
  if (
    !card.querySelector("img, video, canvas, svg") &&
    !card.textContent?.trim()
  )
    return { ready: false, reason: "empty" };
  return { ready: true, reason: broken ? "image-broken" : "ok" };
}

export function cardType(card: Element) {
  return card.getAttribute("data-memory-type") ?? "unknown";
}

interface Seen {
  since: number;
  readyAt: number | null;
  blank: boolean;
}

export interface VisitRecord {
  id: string;
  type: string;
  visibleMs: number;
  readyAfterMs: number | null;
}

const cards = document.getElementsByClassName("memory-card");
const LINEAR_SCAN_LIMIT = 300;

function shown(rect: DOMRect) {
  const height = Math.min(rect.bottom, innerHeight) - Math.max(rect.top, 0);
  return height > 0 && (height >= rect.height * 0.25 || height >= 120);
}

/**
 * Cards on screen, found by a binary search over `.memory-card` in document order
 * (the masonry grid places them top to bottom), so the cost per frame stays near the
 * number of visible cards however many are mounted. A card counts once a quarter of
 * it, or 120 px, is in the viewport.
 */
export function visibleCards(): Element[] {
  const total = cards.length;
  if (total === 0) return [];
  // A virtual grid mounts few cards, and dense packing does not keep them in
  // top-to-bottom order, so check each one.
  if (total <= LINEAR_SCAN_LIMIT) {
    return [...cards].filter(card => {
      const rect = card.getBoundingClientRect();
      return rect.width > 0 && shown(rect);
    });
  }
  let low = 0;
  let high = total - 1;
  while (low < high) {
    const mid = (low + high) >> 1;
    if (cards[mid].getBoundingClientRect().bottom <= 0) low = mid + 1;
    else high = mid;
  }
  const found: Element[] = [];
  let below = 0;
  for (let i = Math.max(0, low - 24); i < total && below < 24; i++) {
    const rect = cards[i].getBoundingClientRect();
    if (rect.top >= innerHeight) below++;
    else below = 0;
    if (rect.width > 0 && shown(rect)) found.push(cards[i]);
  }
  return found;
}

let roots: HTMLElement[] = [];
let rootsCheckedAt = -Infinity;

/** Grids owned by a virtual masonry (none in a build without one). */
function virtualRoots(now: number): HTMLElement[] {
  const found = new Set<HTMLElement>();
  for (const card of cards)
    if (card.parentElement && virtualMasonryFor(card.parentElement))
      found.add(card.parentElement);
  if (found.size === 0) {
    roots = roots.filter(root => root.isConnected);
    if (roots.length === 0 && now - rootsCheckedAt > 500) {
      rootsCheckedAt = now;
      for (const element of document.querySelectorAll<HTMLElement>(
        "main div, section div, div[style*='height']",
      ))
        if (virtualMasonryFor(element)) roots.push(element);
    }
    return roots;
  }
  roots = [...found];
  return roots;
}

/**
 * Tiles a virtual grid has placed on screen but not mounted (their card row is
 * not loaded yet). They have no element, so they would otherwise be invisible to
 * the readiness checks. Tile heights are not exposed; a tile counts when its top
 * is between 150 px above the viewport and 40 px above its bottom.
 */
export function awaitingTiles(now: number): string[] {
  const awaiting: string[] = [];
  const mounted = new Set<string>();
  for (const card of cards)
    mounted.add(card.getAttribute("data-memory-id") ?? "");
  for (const root of virtualRoots(now)) {
    const virtual = virtualMasonryFor(root);
    if (!virtual) continue;
    const rootTop = root.getBoundingClientRect().top;
    for (const tile of virtual.visible) {
      const top = rootTop + tile.y;
      if (top > -150 && top < innerHeight - 40 && !mounted.has(tile.id))
        awaiting.push(tile.id);
    }
  }
  return awaiting;
}

export function isVirtualGrid() {
  return virtualRoots(performance.now()).length > 0;
}

/** Remembers when each card came on screen and when it first showed its content. */
export class CardWatch {
  visible = new Map<Element, Seen>();
  /** Placed-but-unmounted virtual tiles on screen, by id. */
  awaiting = new Map<string, Seen>();
  visits: VisitRecord[] | null = null;
  blanks: { id: string; type: string; reason: string }[] = [];
  #checkedAt = -1;

  refresh(now: number) {
    if (now === this.#checkedAt) return;
    this.#checkedAt = now;
    const current = new Set(visibleCards());
    const pending = new Set(awaitingTiles(now));
    for (const card of [...this.visible.keys()])
      if (!current.has(card)) this.#leave(card, now);
    for (const card of current)
      if (!this.visible.has(card)) {
        const id = card.getAttribute("data-memory-id") ?? "";
        const earlier = this.awaiting.get(id);
        this.awaiting.delete(id);
        this.visible.set(card, {
          since: earlier?.since ?? now,
          readyAt: null,
          blank: earlier?.blank ?? false,
        });
      }
    for (const [id, seen] of [...this.awaiting])
      if (!pending.has(id)) {
        this.awaiting.delete(id);
        this.#leaveUnmounted(id, seen, now);
      }
    for (const id of pending)
      if (!this.awaiting.has(id))
        this.awaiting.set(id, { since: now, readyAt: null, blank: false });
  }

  #leaveUnmounted(id: string, seen: Seen, now: number) {
    if (!this.visits) return;
    if (!seen.blank && now - seen.since >= 500) {
      seen.blank = true;
      this.blanks.push({ id, type: "unmounted", reason: "never-mounted" });
    }
    this.visits.push({
      id,
      type: "unmounted",
      visibleMs: Math.round(now - seen.since),
      readyAfterMs: null,
    });
  }

  #leave(card: Element, now: number) {
    const seen = this.visible.get(card);
    if (!seen) return;
    this.visible.delete(card);
    // A long frame can carry a card on and off screen between two checks; it was
    // still shown blank for that whole frame.
    if (
      this.visits &&
      seen.readyAt === null &&
      !seen.blank &&
      now - seen.since >= 500
    ) {
      seen.blank = true;
      this.blanks.push({
        id: card.getAttribute("data-memory-id") ?? "",
        type: cardType(card),
        reason: "left-blank",
      });
    }
    this.visits?.push({
      id: card.getAttribute("data-memory-id") ?? "",
      type: cardType(card),
      visibleMs: Math.round(now - seen.since),
      readyAfterMs:
        seen.readyAt === null ? null : Math.round(seen.readyAt - seen.since),
    });
  }

  /** All visible cards show their content (at least one card visible). */
  allReady(now = performance.now()) {
    this.refresh(now);
    if (this.visible.size === 0) return false;
    let ready = this.awaiting.size === 0;
    for (const [card, seen] of this.visible) {
      if (seen.readyAt !== null) continue;
      if (cardReadiness(card).ready) seen.readyAt = now;
      else ready = false;
    }
    return ready;
  }

  anyReady(now = performance.now()) {
    this.refresh(now);
    for (const [card, seen] of this.visible) {
      if (seen.readyAt !== null) return true;
      if (cardReadiness(card).ready) {
        seen.readyAt = now;
        return true;
      }
    }
    return false;
  }

  /** Per-frame bookkeeping while scrolling: ready times and blank-after-500 ms. */
  track(now: number) {
    this.refresh(now);
    for (const [id, seen] of this.awaiting)
      if (!seen.blank && now - seen.since >= 500) {
        seen.blank = true;
        this.blanks.push({ id, type: "unmounted", reason: "not-mounted" });
      }
    for (const [card, seen] of this.visible) {
      if (seen.readyAt !== null) continue;
      const state = cardReadiness(card);
      if (state.ready) seen.readyAt = now;
      else if (!seen.blank && now - seen.since >= 500) {
        seen.blank = true;
        this.blanks.push({
          id: card.getAttribute("data-memory-id") ?? "",
          type: cardType(card),
          reason: state.reason,
        });
      }
    }
  }

  beginSession() {
    this.visits = [];
    this.blanks = [];
  }

  endSession() {
    const now = performance.now();
    for (const card of [...this.visible.keys()]) this.#leave(card, now);
    for (const [id, seen] of [...this.awaiting]) {
      this.awaiting.delete(id);
      this.#leaveUnmounted(id, seen, now);
    }
    const visits = this.visits ?? [];
    const blanks = this.blanks;
    this.visits = null;
    this.blanks = [];
    return { visits, blanks };
  }
}

export interface DetailState {
  kind: string;
  thumb: boolean;
  full: boolean;
}

function inViewport(element: Element) {
  const rect = element.getBoundingClientRect();
  return (
    rect.width > 0 &&
    rect.height > 0 &&
    rect.bottom > 0 &&
    rect.top < innerHeight &&
    rect.right > 0 &&
    rect.left < innerWidth
  );
}

function visibleImagesReady(root: Element) {
  for (const img of root.querySelectorAll("img"))
    if (inViewport(img) && imageState(img) === "wait") return false;
  return true;
}

/** Thumbnail and full content of the open memory, detected from the detail DOM. */
export function detailState(): DetailState {
  const pdf = document.querySelector(".pdf-viewer-container");
  if (pdf || document.querySelector(".pdf-shell-page, .detail-loading-shell")) {
    const full =
      !!pdf?.hasAttribute("data-first-page-rendered") ||
      !!pdf?.querySelector(".page[data-loaded] canvas:not([hidden])");
    return {
      kind: "pdf",
      full,
      thumb:
        full ||
        canvasPainted(document.querySelector("canvas.pdf-first-page")) ||
        canvasPainted(document.querySelector("canvas.pdf-shell-page")),
    };
  }
  const video = document.querySelector("video[controls]");
  if (video instanceof HTMLVideoElement) {
    const full =
      video.readyState >= 2 && !video.classList.contains("invisible");
    return {
      kind: "video",
      full,
      thumb:
        full || canvasPainted(document.querySelector("canvas.video-poster")),
    };
  }
  const image = document.querySelector("img.media-image");
  if (image instanceof HTMLImageElement) {
    const full =
      imageState(image) === "ok" && !image.classList.contains("opacity-0");
    return {
      kind: "image",
      full,
      thumb:
        full || canvasPainted(document.querySelector("canvas.media-thumbnail")),
    };
  }
  const note = document.querySelector("section .note-page");
  if (note) {
    const editor = note.querySelector(".ProseMirror");
    const draft = note.querySelector("textarea.note-editor-draft");
    const rich = !!editor?.textContent?.trim();
    const plain = draft instanceof HTMLTextAreaElement && !!draft.value.trim();
    return {
      kind: "note",
      thumb: rich || plain,
      full: rich && visibleImagesReady(editor!),
    };
  }
  const article = document.querySelector("section article");
  const text = !!article?.textContent?.trim();
  const full = !!article && text && visibleImagesReady(article);
  return { kind: "other", thumb: full, full };
}
