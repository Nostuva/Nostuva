import type { Attachment } from "svelte/attachments";
import { fitInto, type Box } from "../utils/fitInto";

export function visibleBounds(): Box {
  const viewport = window.visualViewport;
  const overlap =
    parseFloat(
      getComputedStyle(document.documentElement).getPropertyValue(
        "--app-keyboard-overlap-height",
      ),
    ) || 0;
  const left = viewport?.offsetLeft ?? 0;
  const top = viewport?.offsetTop ?? 0;
  return {
    left,
    top,
    right: left + (viewport?.width ?? window.innerWidth),
    bottom: top + (viewport?.height ?? window.innerHeight) - overlap,
  };
}

export function keepOnScreen(
  anchor?: () => Element | null | undefined,
): Attachment<HTMLElement> {
  return node => {
    function place() {
      node.style.translate = "";
      const { dx, dy } = fitInto(
        node.getBoundingClientRect(),
        visibleBounds(),
        anchor?.()?.getBoundingClientRect() ?? null,
      );
      if (dx || dy) node.style.translate = `${dx}px ${dy}px`;
    }
    place();
    const observer = new ResizeObserver(place);
    observer.observe(node);
    window.addEventListener("resize", place);
    window.visualViewport?.addEventListener("resize", place);
    return () => {
      observer.disconnect();
      window.removeEventListener("resize", place);
      window.visualViewport?.removeEventListener("resize", place);
      node.style.translate = "";
    };
  };
}
