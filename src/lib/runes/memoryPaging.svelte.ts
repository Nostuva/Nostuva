import { preloadData } from "$app/navigation";
import { navigating } from "$app/state";
import { preloadSpeculatively } from "$lib/scene/warmStill";
import { claimDestination } from "$lib/utils/claimDestination";
import { pointDashboardRestoreAt } from "$lib/utils/dashboardRestore";
import { isTextEntry } from "$lib/utils/focus";
import { layerStack } from "$lib/utils/layerStack";
import { rememberMemoryList } from "$lib/utils/memoryListContext";
import {
  neighboursIn,
  type Direction,
  type MemoryList,
  type Neighbours,
} from "$lib/utils/memoryNeighbours";
import { replaceCurrentEntry } from "$lib/utils/navigationHistory";
import type { ProtectedMemoryCard } from "$lib/types";

const ARROW_OWNERS = [
  '[role="slider"]',
  '[role="application"]',
  '[role="listbox"]',
  '[role="menu"]',
  '[role="grid"]',
  '[role="tablist"]',
  '[role="radiogroup"]',
  "[data-owns-arrows]",
  "video",
  "audio",
  'input[type="range"]',
].join(",");

export interface VaultPeek {
  card: ProtectedMemoryCard;
  spaceId: string;
  epoch: number;
}

export type PreloadedPage = Record<string, unknown>;

export interface MemoryPaging {
  readonly neighbours: Neighbours;
  vaultPeek?(id: string): VaultPeek | null;
  preloaded?(id: string): PreloadedPage | null;
  move(direction: Direction): Promise<boolean>;
}

export const pagerRegistry: { current: MemoryPaging | null } = {
  current: null,
};

let arrivedByPaging = false;

export function consumePagingArrival() {
  const arrived = arrivedByPaging;
  arrivedByPaging = false;
  return arrived;
}

const BOUNCE_PX = 14;
const PRELOAD_DELAY_MS = 400;

export function ownsArrowKeys(element: Element | null) {
  return !!element?.closest(ARROW_OWNERS);
}

export interface MemoryPagingOptions {
  currentId: () => string;
  list: () => MemoryList | null;
  href: (id: string) => string;
  surface: () => HTMLElement | undefined;
  preload?: boolean;
  eagerPreload?: boolean;
  onPreloaded?: (page: PreloadedPage) => void;
  onNeighbour?: (id: string) => () => void;
  claimPicture?: (page: PreloadedPage) => Promise<unknown>;
  vaultPeek?: (id: string) => VaultPeek | null;
}

export function createMemoryPaging(options: MemoryPagingOptions) {
  const neighbours = $derived(
    neighboursIn(options.list(), options.currentId()),
  );
  let moving = false;
  let disposed = false;
  const preloaded = new Map<string, PreloadedPage>();
  const preloading = new Map<string, Promise<PreloadedPage | null>>();

  $effect(() => {
    if (options.preload === false) return;
    const ids = [neighbours.previous, neighbours.next].filter(
      (id): id is string => id !== null,
    );
    for (const id of preloaded.keys())
      if (!ids.includes(id)) preloaded.delete(id);
    const releases = ids.map(id => options.onNeighbour?.(id));
    const timer = setTimeout(
      () => {
        for (const id of ids)
          preloading.set(
            id,
            preloadSpeculatively(id, () => preloadData(options.href(id)))
              .then(result => {
                if (result.type !== "loaded" || result.status !== 200)
                  return null;
                preloaded.set(id, result.data);
                options.onPreloaded?.(result.data);
                return result.data;
              })
              .catch(() => null)
              .finally(() => preloading.delete(id)),
          );
      },
      options.eagerPreload ? 0 : PRELOAD_DELAY_MS,
    );
    return () => {
      clearTimeout(timer);
      for (const release of releases) release?.();
    };
  });

  function bounce(direction: Direction) {
    const surface = options.surface();
    if (!surface || matchMedia("(prefers-reduced-motion: reduce)").matches)
      return;
    surface.animate(
      [
        { transform: "translateX(0)" },
        { transform: `translateX(${-direction * BOUNCE_PX}px)`, offset: 0.35 },
        { transform: "translateX(0)" },
      ],
      { duration: 280, easing: "cubic-bezier(0.22, 1, 0.36, 1)" },
    );
  }

  async function move(direction: Direction) {
    const id = direction === -1 ? neighbours.previous : neighbours.next;
    if (!id) {
      bounce(direction);
      return false;
    }
    if (moving) return true;
    moving = true;
    try {
      const list = options.list();
      if (list) {
        rememberMemoryList(list);
        pointDashboardRestoreAt(list, id);
      }
      const from = location.href;
      const current = await claimDestination(
        id,
        preloaded,
        preloading,
        options.claimPicture,
        () => !disposed && location.href === from && !navigating.to,
      );
      if (!current) return true;
      arrivedByPaging = true;
      await replaceCurrentEntry(options.href(id));
    } finally {
      moving = false;
    }
    return true;
  }

  function onKeydown(event: KeyboardEvent) {
    if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
    if (event.defaultPrevented || event.repeat || event.isComposing) return;
    if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey)
      return;
    if (layerStack.size > 0) return;
    const target = event.target instanceof Element ? event.target : null;
    const focused = document.activeElement;
    if (isTextEntry(target) || isTextEntry(focused)) return;
    if (ownsArrowKeys(target) || ownsArrowKeys(focused)) return;
    event.preventDefault();
    void move(event.key === "ArrowLeft" ? -1 : 1);
  }

  const paging = {
    get neighbours() {
      return neighbours;
    },
    move,
    bounce,
    onKeydown,
    vaultPeek: options.vaultPeek,
    preloaded: (id: string) => preloaded.get(id) ?? null,
  };

  $effect(() => {
    pagerRegistry.current = paging;
    return () => {
      disposed = true;
      if (pagerRegistry.current === paging) pagerRegistry.current = null;
    };
  });

  return paging;
}
