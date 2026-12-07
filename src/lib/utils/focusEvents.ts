import { untrack } from "svelte";

export function afterFocusChange(handler: () => void): () => void {
  return () => queueMicrotask(handler);
}

export function outsideReaction<E extends Event>(
  handler: (event: E) => void,
): (event: E) => void {
  return event => untrack(() => handler(event));
}
