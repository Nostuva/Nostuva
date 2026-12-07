const CLEAR_PX = 20;
const FADE_PX = 30;
const REREAD_MS = 400;
const HEADER_SELECTOR = ".place-head, .place-index > header";
export const ZONE_SELECTOR = [
  HEADER_SELECTOR,
  "input:not([type=checkbox]):not([type=radio]):not([type=hidden])",
  "textarea",
  "#analysis-status > *",
].join(",");

interface Zone {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

const smooth = (value: number) => {
  const clamped = Math.min(1, Math.max(0, value));
  return clamped * clamped * (3 - 2 * clamped);
};

export function createClearZones(scope: () => HTMLElement | null | undefined) {
  let zones: Zone[] = [];
  let origin = { x: 0, y: 0 };
  let dirty = true;
  let readAt = -1e9;
  const sizes = new Map<string, { width: number; height: number }>();

  function read(now: number) {
    dirty = false;
    readAt = now;
    const root = scope();
    const base = root?.getBoundingClientRect();
    origin = { x: base?.left ?? 0, y: base?.top ?? 0 };
    const next: Zone[] = [];
    document.querySelectorAll<HTMLElement>(ZONE_SELECTOR).forEach(element => {
      const box = element.getBoundingClientRect();
      if (!box.width || !box.height) return;
      const style = element.matches(HEADER_SELECTOR)
        ? getComputedStyle(element)
        : null;
      next.push({
        left: box.left + parseFloat(style?.paddingLeft ?? "0"),
        top: box.top + parseFloat(style?.paddingTop ?? "0"),
        right: box.right - parseFloat(style?.paddingRight ?? "0"),
        bottom: box.bottom - parseFloat(style?.paddingBottom ?? "0"),
      });
    });
    zones = next;
    document.querySelectorAll<HTMLElement>(".fc[data-id]").forEach(card => {
      sizes.set(card.dataset.id!, {
        width: card.offsetWidth,
        height: card.offsetHeight,
      });
    });
  }

  return {
    markDirty() {
      dirty = true;
    },

    clearance(
      id: string,
      u: number,
      v: number,
      width: number,
      height: number,
      now: number,
      scale: number,
    ) {
      if (dirty || now - readAt > REREAD_MS) read(now);
      const size = sizes.get(id);
      const halfWidth = ((size?.width ?? 0) * scale) / 2;
      const halfHeight = ((size?.height ?? 0) * scale) / 2;
      const x = origin.x + u * width;
      const y = origin.y + v * height;
      let factor = 1;
      for (const zone of zones) {
        const dx = Math.max(
          zone.left - x - halfWidth,
          0,
          x - zone.right - halfWidth,
        );
        const dy = Math.max(
          zone.top - y - halfHeight,
          0,
          y - zone.bottom - halfHeight,
        );
        factor = Math.min(
          factor,
          smooth((Math.hypot(dx, dy) - CLEAR_PX) / FADE_PX),
        );
        if (factor <= 0) return 0;
      }
      return factor;
    },
  };
}

export type ClearZones = ReturnType<typeof createClearZones>;
