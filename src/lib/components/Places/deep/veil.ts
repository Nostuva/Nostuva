import { surgeEnvelope, type Surge } from "./surge.svelte";

const STEPS = 25;

export function createVeil(still: () => boolean, surge: () => Surge) {
  let veil: HTMLElement | undefined;
  let root: HTMLElement | null = null;
  let shown = -1;

  return {
    attach(node: HTMLElement) {
      veil = node;
      root = node.closest<HTMLElement>(".places");
      shown = -1;
      return () => {
        if (veil === node) veil = undefined;
      };
    },

    tick(now: number) {
      const level = still()
        ? 0
        : Math.round(surgeEnvelope(now - surge().at, surge().held) * STEPS) /
          STEPS;
      if (level === shown) return;
      shown = level;
      if (!veil) return;
      veil.style.opacity = String(level);
      root?.style.setProperty("--surge", String(level));
    },
  };
}
