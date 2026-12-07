import { goto } from "$app/navigation";
import { isPlaceUrl } from "$lib/components/Field";
import {
  snapshotForHistoryReturn,
  writeDashboardRestoreSnapshot,
  type DashboardExit,
} from "$lib/utils/dashboardRestore";

const LIBRARY = "/";
const CARD_SELECTOR = ".memory-card[data-memory-id]";

let exit: DashboardExit | null = null;

function topmostCard(): { card: HTMLElement; top: number } | null {
  let found: { card: HTMLElement; top: number; left: number } | null = null;
  for (const card of document.querySelectorAll<HTMLElement>(CARD_SELECTOR)) {
    const { top, left, height } = card.getBoundingClientRect();
    if (height === 0 || top < 0) continue;
    if (!found || top < found.top || (top === found.top && left < found.left))
      found = { card, top, left };
  }
  return found;
}

function libraryExit(from: URL): DashboardExit {
  const anchor = topmostCard();
  return {
    path: from.pathname,
    search: from.search,
    scrollY: window.scrollY,
    memoryId: anchor?.card.dataset.memoryId ?? "",
    memoryIndex: Number(anchor?.card.dataset.memoryIndex ?? -1),
    cardViewportTop: anchor?.top ?? null,
  };
}

export function rememberLibraryExit(from: URL, to: URL) {
  if (!isPlaceUrl(to)) return;
  exit = from.pathname === LIBRARY ? libraryExit(from) : null;
}

export function leaveLibraryExit(navigationType: string, to: URL) {
  const snapshot = snapshotForHistoryReturn(
    exit,
    navigationType,
    to,
    Date.now(),
  );
  if (snapshot) writeDashboardRestoreSnapshot(snapshot);
  exit = null;
}

export function goToLibrary(event?: Event) {
  event?.preventDefault();
  const left = exit;
  if (left) writeDashboardRestoreSnapshot({ ...left, timestamp: Date.now() });
  void goto(left ? left.path + left.search : LIBRARY);
}
