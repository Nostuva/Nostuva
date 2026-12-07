import { beforeNavigate, goto } from "$app/navigation";
import { motion } from "$lib/motion/prefs.svelte";
import {
  MAX_LIFTED,
  isLiftable,
  nearestToCentre,
  pairById,
  visibleShare,
  type Tile as TileOf,
} from "./tiles";
import type { Rect } from "./types";

export type LiftPhase = "idle" | "out" | "placed" | "leaving" | "back";

export type Tile = TileOf<HTMLElement>;

export interface Snap {
  id: string;
  x: number;
  y: number;
  s: number;
  r: number;
  o: number;
  face: HTMLElement;
}

export interface LiftProbe {
  frame?: (label: string, ms: number) => void;
  mark?: (label: string) => void;
}

export const CARD_W = 150;
const BACK_MS = 440;
const LEAVE_MS = 170;
const FAILSAFE_MS = 2200;
const TILES_WAIT_MS = 1600;
const NO_LIBRARY_MS = 400;
const STALL_MS = 160;
const STARVED_MS = 100;
const FLIGHT_CAP_MS = 900;
const FADE_MS = 200;
const TILE_SELECTOR = ".memory-card[data-memory-id]";
const BACKDROP = "#09090b";
const GHOST_FROM = 0.1;

export const lift = $state({ phase: "idle" as LiftPhase, from: "" });
export const liftProbe: LiftProbe = {};

const scope: { root: HTMLElement | null } = { root: null };
let tiles: Tile[] = [];
let paired = new Map<string, Tile>();
let claimed = new Set<string>();
let orphans: Tile[] = [];
let snapshot: (() => Snap[]) | null = null;
let layer: HTMLElement | null = null;
let backSnaps: Snap[] = [];
let guard = false;
let stopWaiting: (() => void) | null = null;
let stopFlight: (() => void) | null = null;

const clamp01 = (v: number) => Math.min(1, Math.max(0, v));
export const smooth = (v: number) => {
  const c = clamp01(v);
  return c * c * (3 - 2 * c);
};
export const lerp = (a: number, b: number, t: number) => a + (b - a) * t;
export const easeOut = (t: number) => 1 - Math.pow(1 - clamp01(t), 3);
export const easeInOut = (t: number) => {
  const c = clamp01(t);
  return c < 0.5 ? 4 * c * c * c : 1 - Math.pow(-2 * c + 2, 3) / 2;
};
export const stagger = (rect: Rect, ms: number) =>
  Math.min(
    ms,
    (Math.max(0, rect.y) / innerHeight) * ms * 0.6 +
      (Math.max(0, rect.x) / innerWidth) * ms * 0.4,
  );

const GHOST_FRAME_MS = 3;
const GHOSTS_PER_FRAME = 5;

function buildGhost(tile: Tile): HTMLElement {
  const ghost = tile.node.cloneNode(true) as HTMLElement;
  ghost.querySelectorAll("video").forEach(video => video.remove());
  ghost.classList.add("nk-ghost");
  ghost.removeAttribute("href");
  ghost.setAttribute("data-sveltekit-preload-code", "off");
  ghost.setAttribute("data-sveltekit-preload-data", "off");
  ghost.removeAttribute("tabindex");
  ghost.setAttribute("aria-hidden", "true");
  ghost.inert = true;
  ghost.style.cssText += `;position:absolute;left:50%;top:50%;width:${tile.rect.w}px;height:${tile.rect.h}px;transform:translate(-50%,-50%) scale(${CARD_W / tile.rect.w});pointer-events:none;border-radius:14px;overflow:hidden;opacity:0`;
  return ghost;
}

export function ghostOf(tile: Tile): HTMLElement {
  const ready = tile.ghost ?? buildGhost(tile);
  tile.ghost = undefined;
  return ready;
}

function prepareGhosts(list: Tile[]) {
  let next = 0;
  const run = () => {
    if (list !== tiles) return;
    const began = performance.now();
    while (next < list.length && performance.now() - began < GHOST_FRAME_MS) {
      const tile = list[next++];
      tile.ghost ??= buildGhost(tile);
    }
    if (next < list.length) requestAnimationFrame(run);
  };
  requestAnimationFrame(run);
}

export function readTiles(root: HTMLElement, max = MAX_LIFTED): Tile[] {
  const viewport = { w: innerWidth, h: innerHeight };
  const found: Tile[] = [];
  root.querySelectorAll<HTMLElement>(TILE_SELECTOR).forEach(wrap => {
    const node = wrap.firstElementChild as HTMLElement | null;
    const id = wrap.dataset.memoryId;
    if (!node || !id) return;
    const box = wrap.getBoundingClientRect();
    const rect = { x: box.left, y: box.top, w: box.width, h: box.height };
    if (!isLiftable(rect, visibleShare(box, viewport))) return;
    found.push({ id, rect, wrap, node });
  });
  return nearestToCentre(found, viewport, max);
}

export function liftScope(node: HTMLElement) {
  node.dataset.libraryGrid = "";
  scope.root = node;
  if (backSnaps.length) settle(node);
  return () => {
    if (scope.root === node) scope.root = null;
  };
}

type Arrival =
  { kind: "ready"; tiles: Tile[] } | { kind: "starved" } | { kind: "none" };

function awaitTiles(root: HTMLElement, arrived: (arrival: Arrival) => void) {
  stopWaiting?.();
  let frame = 0;
  let lastFrame = performance.now();
  const observer = new MutationObserver(look);
  const done = (arrival: Arrival) => {
    observer.disconnect();
    cancelAnimationFrame(frame);
    clearTimeout(giveUp);
    stopWaiting = null;
    arrived(arrival);
  };
  function look() {
    if (!root.querySelector(TILE_SELECTOR)) return;
    if (performance.now() - lastFrame > STARVED_MS) {
      done({ kind: "starved" });
      return;
    }
    const tiles = readTiles(root);
    if (tiles.length) done({ kind: "ready", tiles });
  }
  const poll = () => {
    lastFrame = performance.now();
    look();
    frame = requestAnimationFrame(poll);
  };
  const giveUp = setTimeout(() => done({ kind: "none" }), TILES_WAIT_MS);
  stopWaiting = () => done({ kind: "none" });
  observer.observe(root, { childList: true, subtree: true });
  look();
  frame = requestAnimationFrame(poll);
}

export async function enterPlace(
  href: string,
  options: { root?: HTMLElement } = {},
) {
  const root = options.root ?? scope.root;
  resetOut();
  lift.from = location.pathname + location.search;
  if (root && !motion.reduced) {
    tiles = readTiles(root);
    if (tiles.length) {
      lift.phase = "out";
      prepareGhosts(tiles);
    }
  }
  await goto(href);
  setTimeout(() => {
    if (lift.phase === "out") lift.phase = "idle";
  }, FAILSAFE_MS);
}

export function preferredIds(): string[] {
  return lift.phase === "out" ? tiles.map(tile => tile.id) : [];
}

export function adopt(ids: string[]) {
  if (lift.phase !== "out") return 0;
  paired = pairById(tiles, ids);
  const used = new Set(paired.values());
  orphans = tiles.filter(tile => !used.has(tile));
  claimed = new Set();
  return paired.size;
}

export function claim(id: string): Tile | undefined {
  if (lift.phase !== "out") return undefined;
  const tile = paired.get(id);
  if (!tile || claimed.has(id)) return undefined;
  claimed.add(id);
  return tile;
}

export function takeOrphans(): Tile[] {
  const out = orphans;
  orphans = [];
  return out;
}

export function placed() {
  if (lift.phase !== "out") return;
  lift.phase = "placed";
  setTimeout(() => {
    if (lift.phase === "placed") lift.phase = "idle";
  }, 60);
}

function resetOut() {
  tiles = [];
  paired = new Map();
  claimed = new Set();
  orphans = [];
  if (lift.phase === "out" || lift.phase === "placed") lift.phase = "idle";
}

export function registerField(fn: () => Snap[]) {
  snapshot = fn;
  return () => {
    if (snapshot === fn) snapshot = null;
  };
}

export async function leavePlace(href: string) {
  if (guard) return;
  guard = true;
  try {
    if (!motion.reduced && snapshot) {
      lift.phase = "leaving";
      await new Promise(resolve => setTimeout(resolve, LEAVE_MS));
      const began = performance.now();
      backSnaps = snapshot ? snapshot() : [];
      if (backSnaps.length) {
        mountLayer(backSnaps);
        lift.phase = "back";
      } else lift.phase = "idle";
      liftProbe.frame?.("snapshot", performance.now() - began);
    }
    await goto(href);
  } finally {
    guard = false;
  }
  if (lift.phase !== "back") lift.phase = "idle";
  setTimeout(() => {
    if (lift.phase !== "back" || backSnaps.length === 0) return;
    backSnaps = [];
    fadeLayer();
  }, NO_LIBRARY_MS);
}

export function isPlaceUrl(url: URL) {
  return url.pathname === "/settings" || url.pathname.startsWith("/settings/");
}

export function useLeaveGuard(stays: (url: URL) => boolean = isPlaceUrl) {
  beforeNavigate(navigation => {
    if (guard || !navigation.to || navigation.willUnload) return;
    if (stays(navigation.to.url)) return;
    const { pathname, search, hash } = navigation.to.url;
    navigation.cancel();
    void leavePlace(pathname + search + hash);
  });
}

const placement = (x: number, y: number, s: number, r: number) =>
  `translate3d(${x.toFixed(1)}px,${y.toFixed(1)}px,0) rotate(${r.toFixed(2)}deg) scale(${s.toFixed(3)})`;

function mountLayer(snaps: Snap[]) {
  unmountLayer();
  layer = document.createElement("div");
  layer.className = "nk-lift-layer";
  layer.setAttribute("aria-hidden", "true");
  layer.style.cssText =
    "position:fixed;inset:0;z-index:2147483000;pointer-events:none;overflow:hidden";
  const ground = document.createElement("div");
  ground.className = "nk-lift-ground";
  ground.style.cssText = `position:absolute;inset:0;background:${BACKDROP};opacity:1`;
  layer.appendChild(ground);
  for (const snap of snaps) {
    const flyer = document.createElement("div");
    flyer.className = "nk-flyer";
    flyer.dataset.id = snap.id;
    flyer.style.cssText = `position:absolute;left:0;top:0;width:${CARD_W}px;translate:-50% -50%;will-change:transform,opacity;transform:${placement(snap.x, snap.y, snap.s, snap.r)};opacity:${snap.o}`;
    flyer.appendChild(snap.face);
    layer.appendChild(flyer);
  }
  document.body.appendChild(layer);
}

function unmountLayer() {
  layer?.remove();
  layer = null;
}

interface Leg {
  flyer: HTMLElement;
  ghost: HTMLElement | null;
  snap: Snap;
  tile: Tile | null;
  t0: number;
  toX: number;
  toY: number;
  toS: number;
  done: boolean;
}

function fadeLayer() {
  const leaving = layer;
  if (!leaving) {
    lift.phase = "idle";
    return;
  }
  layer = null;
  leaving.style.transition = `opacity ${FADE_MS}ms ease-out`;
  leaving.style.opacity = "0";
  setTimeout(() => leaving.remove(), FADE_MS + 40);
  lift.phase = "idle";
}

function currentTile(root: HTMLElement, tile: Tile): Tile | null {
  if (tile.wrap.isConnected) return tile;
  const wrap = root.querySelector<HTMLElement>(
    `${TILE_SELECTOR}[data-memory-id="${CSS.escape(tile.id)}"]`,
  );
  const node = wrap?.firstElementChild as HTMLElement | null | undefined;
  return wrap && node ? { ...tile, wrap, node } : null;
}

function showTile(tile: Tile) {
  tile.wrap.style.transition = "";
  tile.wrap.style.opacity = "";
}

function settle(root: HTMLElement) {
  const snaps = backSnaps;
  backSnaps = [];
  if (!layer || snaps.length === 0) {
    unmountLayer();
    lift.phase = "idle";
    return;
  }
  liftProbe.mark?.("settle:begin");
  awaitTiles(root, arrival => {
    if (arrival.kind === "none" || !layer) {
      liftProbe.mark?.("settle:no-tiles");
      fadeLayer();
    } else if (arrival.kind === "starved") {
      liftProbe.mark?.("settle:starved");
      revealLibrary(root);
    } else {
      liftProbe.mark?.("settle:tiles");
      fly(root, snaps, arrival.tiles);
    }
  });
}

function revealLibrary(root: HTMLElement) {
  unmountLayer();
  lift.phase = "idle";
  root.animate([{ opacity: 0 }, { opacity: 1 }], {
    duration: FADE_MS,
    easing: "ease-out",
  });
}

function fly(root: HTMLElement, snaps: Snap[], found: Tile[]) {
  const stage = layer!;
  const map = pairById(
    found,
    snaps.map(snap => snap.id),
  );
  const flyers = new Map<string, HTMLElement>();
  stage
    .querySelectorAll<HTMLElement>(".nk-flyer")
    .forEach(flyer => flyers.set(flyer.dataset.id!, flyer));

  const legs: Leg[] = [];
  const used = new Set<Tile>();
  for (const snap of snaps) {
    const flyer = flyers.get(snap.id);
    if (!flyer) continue;
    const tile = map.get(snap.id) ?? null;
    if (tile) {
      used.add(tile);
      tile.wrap.style.transition = "none";
      tile.wrap.style.opacity = "0";
    }
    legs.push({
      flyer,
      ghost: null,
      snap,
      tile,
      t0: 0,
      toX: tile ? tile.rect.x + tile.rect.w / 2 : 0,
      toY: tile ? tile.rect.y + tile.rect.h / 2 : 0,
      toS: tile ? tile.rect.w / CARD_W : 1,
      done: false,
    });
  }
  const rest = found.filter(tile => !used.has(tile));
  rest.forEach(tile => {
    tile.wrap.style.transition = "none";
    tile.wrap.style.opacity = "0";
  });

  const ground = stage.querySelector<HTMLElement>(".nk-lift-ground");
  if (ground) {
    ground.style.transition = "opacity 380ms ease-out";
    requestAnimationFrame(() => (ground.style.opacity = "0"));
  }

  const start = performance.now();
  legs.forEach(
    leg => (leg.t0 = start + (leg.tile ? stagger(leg.tile.rect, 110) : 0)),
  );
  let alive = legs.length;
  let ended = false;
  let lastTick = 0;
  const timers: ReturnType<typeof setTimeout>[] = [];
  liftProbe.mark?.("flight:start");

  const settleTiles = () => {
    legs.forEach(leg => leg.tile && showTile(leg.tile));
    rest.forEach(showTile);
  };

  const finish = () => {
    if (ended) return;
    ended = true;
    timers.forEach(clearTimeout);
    stopFlight = null;
    liftProbe.mark?.("settle:finish");
    settleTiles();
    unmountLayer();
    lift.phase = "idle";
  };

  const abort = () => {
    if (ended) return;
    ended = true;
    timers.forEach(clearTimeout);
    stopFlight = null;
    liftProbe.mark?.("settle:fade");
    settleTiles();
    legs.forEach(leg => leg.ghost?.remove());
    fadeLayer();
  };
  stopFlight = finish;

  rest.forEach(tile =>
    timers.push(
      setTimeout(
        () => {
          tile.wrap.style.transition = "opacity 260ms ease-out";
          tile.wrap.style.opacity = "";
        },
        160 + stagger(tile.rect, 160),
      ),
    ),
  );
  timers.push(setTimeout(abort, FLIGHT_CAP_MS));

  const tick = (now: number) => {
    if (ended) return;
    if (lastTick && now - lastTick > STALL_MS) {
      abort();
      return;
    }
    lastTick = now;
    const began = performance.now();
    const targets = legs.map(leg => {
      if (leg.done || !leg.tile) return null;
      const tile = currentTile(root, leg.tile);
      if (!tile) return null;
      leg.tile = tile;
      return tile.wrap.getBoundingClientRect();
    });
    let ghosts = 0;
    legs.forEach((leg, index) => {
      if (leg.done) return;
      const progress = clamp01((now - leg.t0) / BACK_MS);
      const { snap, flyer } = leg;
      const box = targets[index];
      if (leg.tile && box) {
        leg.toX = box.left + box.width / 2;
        leg.toY = box.top + box.height / 2;
        leg.toS = box.width / CARD_W;
        if (!leg.ghost && progress > GHOST_FROM && ghosts < GHOSTS_PER_FRAME) {
          leg.ghost = ghostOf(leg.tile);
          flyer.appendChild(leg.ghost);
          ghosts += 1;
        }
        const q = easeInOut(progress);
        flyer.style.transform = placement(
          lerp(snap.x, leg.toX, q),
          lerp(snap.y, leg.toY, q),
          lerp(snap.s, leg.toS, q) * (1 + Math.sin(Math.PI * q) * 0.06),
          lerp(snap.r, 0, q),
        );
        flyer.style.opacity = String(lerp(snap.o, 1, smooth(progress * 1.6)));
        snap.face.style.opacity = String(1 - smooth((progress - 0.25) / 0.5));
        if (leg.ghost)
          leg.ghost.style.opacity = String(smooth((progress - 0.3) / 0.6));
        if (progress >= 1) {
          leg.done = true;
          leg.tile.wrap.style.transition = "none";
          leg.tile.wrap.style.opacity = "";
          flyer.remove();
          alive -= 1;
        }
      } else {
        flyer.style.opacity = String(snap.o * (1 - smooth(progress * 1.4)));
        if (progress >= 1) {
          leg.done = true;
          flyer.remove();
          alive -= 1;
        }
      }
    });
    liftProbe.frame?.("leave", performance.now() - began);
    if (alive > 0) requestAnimationFrame(tick);
    else timers.push(setTimeout(finish, 30));
  };
  requestAnimationFrame(tick);
}

export function cancelLift() {
  stopWaiting?.();
  stopFlight?.();
  resetOut();
  backSnaps = [];
  unmountLayer();
  guard = false;
  lift.phase = "idle";
}
