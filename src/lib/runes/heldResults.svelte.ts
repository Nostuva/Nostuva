import { untrack } from "svelte";
import { NO_ROWS, keptAfter, rowsToShow } from "./heldRows";

const PENDING_QUERY_CAP_MS = 3000;

export function holdEmptyResults<T>(
  loaded: () => T[],
  loadedKey: () => string,
  typedKey: () => string,
) {
  let kept = $state.raw<T[]>(NO_ROWS);
  let releasedKey = $state<string | null>(null);

  const resolved = () => ({
    rows: loaded(),
    key: loadedKey(),
    typedKey: typedKey(),
  });

  $effect(() => {
    const current = resolved();
    kept = keptAfter(
      untrack(() => kept),
      current,
    );
  });

  $effect(() => {
    const current = resolved();
    if (rowsToShow(kept, current, null) === current.rows) return;
    const timer = setTimeout(
      () => (releasedKey = current.key),
      PENDING_QUERY_CAP_MS,
    );
    return () => clearTimeout(timer);
  });

  return {
    get rows() {
      return rowsToShow(kept, resolved(), releasedKey);
    },
  };
}
