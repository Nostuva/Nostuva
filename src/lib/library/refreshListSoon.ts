import { invalidate } from "$app/navigation";

const QUIET_MS = 250;
const LONGEST_WAIT_MS = 1000;

let timer: ReturnType<typeof setTimeout> | null = null;
let firstAskedAt = 0;

/**
 * Reloads the memory lists once a burst of background events goes quiet
 * (or after a second at most), instead of once per event.
 */
export function refreshListSoon() {
  const now = Date.now();
  if (timer === null) firstAskedAt = now;
  else clearTimeout(timer);
  const wait = Math.min(
    QUIET_MS,
    Math.max(0, firstAskedAt + LONGEST_WAIT_MS - now),
  );
  timer = setTimeout(() => {
    timer = null;
    void invalidate("memories:list");
  }, wait);
}
