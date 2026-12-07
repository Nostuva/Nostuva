import type { MemoryList } from "./memoryNeighbours";

export interface DashboardRestoreSnapshot {
  path: string;
  search: string;
  scrollY: number;
  memoryId: string;
  memoryIndex: number;
  cardViewportTop: number | null;
  timestamp: number;
}

export type DashboardExit = Omit<DashboardRestoreSnapshot, "timestamp">;

const DASHBOARD_RESTORE_KEY = "dashboard:restore:v1";
export const DASHBOARD_RESTORE_TTL_MS = 1000 * 60 * 10;

export function clearDashboardRestoreSnapshot() {
  if (typeof window === "undefined") return;
  sessionStorage.removeItem(DASHBOARD_RESTORE_KEY);
}

export function writeDashboardRestoreSnapshot(
  snapshot: DashboardRestoreSnapshot,
) {
  sessionStorage.setItem(DASHBOARD_RESTORE_KEY, JSON.stringify(snapshot));
}

export function readDashboardRestoreSnapshot(): DashboardRestoreSnapshot | null {
  if (typeof window === "undefined") return null;

  const rawSnapshot = sessionStorage.getItem(DASHBOARD_RESTORE_KEY);
  if (!rawSnapshot) return null;

  try {
    const snapshot = JSON.parse(rawSnapshot) as DashboardRestoreSnapshot;

    if (Date.now() - snapshot.timestamp > DASHBOARD_RESTORE_TTL_MS) {
      clearDashboardRestoreSnapshot();
      return null;
    }

    return snapshot;
  } catch {
    clearDashboardRestoreSnapshot();
    return null;
  }
}

export function snapshotForHistoryReturn(
  left: DashboardExit | null,
  navigationType: string,
  to: URL,
  now: number,
): DashboardRestoreSnapshot | null {
  if (!left || navigationType !== "popstate") return null;
  if (to.pathname !== left.path || to.search !== left.search) return null;
  return { ...left, timestamp: now };
}

export function pointDashboardRestoreAt(list: MemoryList, memoryId: string) {
  if (list.source !== "dashboard") return;
  const memoryIndex = list.ids.indexOf(memoryId);
  if (memoryIndex === -1) return;
  const [path, search = ""] = splitUrl(list.url);
  const previous = readDashboardRestoreSnapshot();
  const scrollY =
    previous?.path === path && previous.search === search
      ? previous.scrollY
      : 0;
  writeDashboardRestoreSnapshot({
    path,
    search,
    scrollY,
    memoryId,
    memoryIndex,
    cardViewportTop: null,
    timestamp: Date.now(),
  });
}

export function pointDashboardRestoreAtScroll() {
  if (typeof window === "undefined" || location.pathname !== "/") return;
  const anchor = topVisibleCard();
  writeDashboardRestoreSnapshot({
    path: location.pathname,
    search: location.search,
    scrollY: window.scrollY,
    memoryId: anchor?.element.dataset.memoryId ?? "",
    memoryIndex: Number(anchor?.element.dataset.memoryIndex ?? -1),
    cardViewportTop: anchor?.top ?? null,
    timestamp: Date.now(),
  });
}

function topVisibleCard() {
  const visible = Array.from(
    document.querySelectorAll<HTMLElement>(".memory-card[data-memory-id]"),
  )
    .map(element => ({ element, top: element.getBoundingClientRect() }))
    .filter(
      ({ top }) =>
        top.height > 0 && top.bottom > 0 && top.top < window.innerHeight,
    )
    .sort((a, b) => a.top.top - b.top.top);
  const first = visible[0];
  return first && { element: first.element, top: first.top.top };
}

function splitUrl(url: string): [string, string?] {
  const at = url.indexOf("?");
  return at === -1 ? [url] : [url.slice(0, at), url.slice(at)];
}
