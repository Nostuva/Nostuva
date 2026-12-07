import type { Attachment } from "svelte/attachments";

type Listener = (width: number) => void;

let observer: ResizeObserver | undefined;
const listeners = new WeakMap<Element, Listener>();

function sharedObserver(): ResizeObserver {
  observer ??= new ResizeObserver(entries => {
    for (const entry of entries) {
      const width =
        entry.contentBoxSize?.[0]?.inlineSize ?? entry.contentRect.width;
      listeners.get(entry.target)?.(width);
    }
  });
  return observer;
}

/** Reports an element's content width from one ResizeObserver shared by every caller. */
export function watchWidth(element: Element, listener: Listener): () => void {
  listeners.set(element, listener);
  sharedObserver().observe(element);
  return () => {
    listeners.delete(element);
    observer?.unobserve(element);
  };
}

/**
 * The widest the attached element (or, for a `display: contents` host, its first child) has
 * been, so a picture chosen for it is asked for again only when it grows.
 */
export function createPeakWidth() {
  let width = $state(0);

  const attach: Attachment<HTMLElement> = host => {
    const target = host.firstElementChild ?? host;
    return watchWidth(target, next => {
      if (next > width) width = next;
    });
  };

  return {
    get width() {
      return width;
    },
    attach,
  };
}
