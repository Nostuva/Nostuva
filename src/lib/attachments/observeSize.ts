import type { Attachment } from "svelte/attachments";

export type ObservedSize = { width: number; height: number };

const listeners = new WeakMap<Element, (size: ObservedSize) => void>();
let shared: ResizeObserver | null = null;

function sharedObserver(): ResizeObserver {
  shared ??= new ResizeObserver(entries => {
    const sizes = entries.map(({ target }) => {
      const element = target as HTMLElement;
      const size = { width: element.clientWidth, height: element.clientHeight };
      return { element, size };
    });
    for (const { element, size } of sizes) listeners.get(element)?.(size);
  });
  return shared;
}

export function observeSize(
  onSize: (size: ObservedSize) => void,
): Attachment<HTMLElement> {
  return element => {
    const observer = sharedObserver();
    listeners.set(element, onSize);
    observer.observe(element);
    return () => {
      observer.unobserve(element);
      listeners.delete(element);
    };
  };
}
