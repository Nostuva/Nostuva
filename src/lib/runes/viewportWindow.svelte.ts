import type { Attachment } from "svelte/attachments";

const LOAD_MARGIN = "100% 0px";
const KEEP_MARGIN = "130% 0px";

type Listener = (intersecting: boolean) => void;

function createSharedObserver(rootMargin: string) {
  const listeners = new WeakMap<Element, Listener>();
  const observer = new IntersectionObserver(
    entries => {
      for (const entry of entries) {
        listeners.get(entry.target)?.(entry.isIntersecting);
      }
    },
    { rootMargin },
  );
  return {
    watch(element: Element, listener: Listener) {
      listeners.set(element, listener);
      observer.observe(element);
      return () => {
        listeners.delete(element);
        observer.unobserve(element);
      };
    },
  };
}

let loadObserver: ReturnType<typeof createSharedObserver> | undefined;
let keepObserver: ReturnType<typeof createSharedObserver> | undefined;

export function createViewportWindow() {
  let near = $state(false);

  const attach: Attachment<HTMLElement> = host => {
    loadObserver ??= createSharedObserver(LOAD_MARGIN);
    keepObserver ??= createSharedObserver(KEEP_MARGIN);
    const card = host.firstElementChild ?? host;
    const stopLoading = loadObserver.watch(card, intersecting => {
      if (intersecting) near = true;
    });
    const stopKeeping = keepObserver.watch(card, intersecting => {
      if (!intersecting) near = false;
    });
    return () => {
      stopLoading();
      stopKeeping();
      near = false;
    };
  };

  return {
    get near() {
      return near;
    },
    attach,
  };
}
