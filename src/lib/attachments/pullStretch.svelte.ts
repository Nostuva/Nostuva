import type { Attachment } from "svelte/attachments";
import { layoutTopOf } from "$lib/utils/layoutTop";

export type PullStretchOptions = {
  /**
   * Vertical spread added per pixel of distance from the first child, at full
   * pull. A child `d` px below the anchor is pushed down by `d * factor`, so
   * the gap between two children grows by `factor * (their spacing)`.
   * Keep small — 0.08 grows a ~250px gap by ~20px.
   * @default 0.08
   */
  factor?: number;

  /**
   * Hard cap (px) on how far any single child is pushed, so far-down content
   * never flies off during a deep pull.
   * @default 48
   */
  max?: number;
};

/**
 * Svelte 5 attachment that "stretches" the vertical spacing between an
 * element's direct children in response to a pull gesture.
 *
 * It works on any container (grid, flex, block) because it spreads children
 * with `transform: translateY()` — purely compositor work, no reflow, and
 * immune to the grid-`row-gap`-times-row-span multiplication problem.
 *
 * Same-row items (identical layout top) receive the same offset, so masonry
 * rows stay aligned. Children marked `data-stretch-skip` (e.g. absolutely
 * positioned overlays) are ignored and don't count as the anchor.
 *
 * ```svelte
 * <div {@attach pullStretch(() => progress)}>…</div>
 * ```
 *
 * @param progress Reactive getter returning the pull amount in `0..1`.
 */
export function pullStretch(
  progress: () => number,
  options: PullStretchOptions = {},
): Attachment<HTMLElement> {
  const { factor = 0.08, max = 48 } = options;

  return node => {
    // Persists across effect runs so we never clobber transforms set by other
    // code (e.g. entrance transitions) until a pull has actually engaged.
    let engaged = false;

    $effect(() => {
      const p = Math.max(0, Math.min(progress(), 1));
      if (p === 0 && !engaged) return;

      const items = (Array.from(node.children) as HTMLElement[]).filter(
        child => child.dataset.stretchSkip === undefined,
      );
      if (items.length === 0) return;

      // Read first (no layout thrash), then write transforms.
      const tops = items.map(layoutTopOf);
      const base = tops[0];

      items.forEach((child, i) => {
        const relTop = Math.max(0, tops[i] - base);
        const offset = Math.min(relTop * factor, max) * p;

        child.style.transform = offset ? `translateY(${offset}px)` : "";
        child.style.transition =
          p === 0 ? "transform 320ms cubic-bezier(0.22, 1, 0.36, 1)" : "none";
      });

      engaged = p > 0;
    });
  };
}
