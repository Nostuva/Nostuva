import type { FrontendOperation } from "../commands/tracing";
import { SEARCH_PARAM } from "../utils/searchQuery";

type Navigation = { from: { url: URL } | null; to: { url: URL } | null };

export function operationForNavigation(
  navigation: Navigation,
): FrontendOperation | null {
  const from = navigation.from?.url;
  const to = navigation.to?.url;
  if (!to) return null;
  if (!from && to.pathname === "/") return "dashboard_paint";
  if (
    to.pathname === "/" &&
    to.search !== from?.search &&
    to.searchParams.has(SEARCH_PARAM)
  )
    return "search_results";
  if (
    /^\/vault\/[^/]+\/(?!trash$)[^/]+$/.test(to.pathname) &&
    to.pathname !== from?.pathname
  )
    return "memory_open";
  if (
    /^\/[^/]+$/.test(to.pathname) &&
    !["/settings", "/spaces", "/sync", "/vault"].includes(to.pathname) &&
    !to.pathname.startsWith("/dev-") &&
    to.pathname !== from?.pathname
  )
    return "memory_open";
  return null;
}

export function createNavigationTimings(
  write: (operation: FrontendOperation, elapsedMs: number) => Promise<void>,
  now: () => number,
  afterPaint: (complete: () => void) => void,
) {
  let pending: { operation: FrontendOperation; started: number } | null = null;
  let generation = 0;
  let dashboardRecorded = false;
  return {
    before(navigation: Navigation) {
      generation += 1;
      const operation = operationForNavigation(navigation);
      pending = operation ? { operation, started: now() } : null;
    },
    after(navigation: Navigation) {
      const timing =
        pending ??
        (!dashboardRecorded &&
        operationForNavigation(navigation) === "dashboard_paint"
          ? { operation: "dashboard_paint" as const, started: now() }
          : null);
      pending = null;
      if (!timing) return;
      const current = generation;
      afterPaint(() => {
        if (current !== generation) return;
        if (timing.operation === "dashboard_paint") {
          if (dashboardRecorded) return;
          dashboardRecorded = true;
        }
        try {
          void write(
            timing.operation,
            Math.max(0, now() - timing.started),
          ).catch(() => {});
        } catch {}
      });
    },
  };
}
