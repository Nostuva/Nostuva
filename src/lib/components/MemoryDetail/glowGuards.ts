import { luminance, srgbToLinear } from "./edgeColors";
import { MAX_GUARDS, type Guard } from "./radianceModel";

const BACKDROP_ENCODED = 0.04;
const TEXT_CONTRAST = 4.5;
const ICON_CONTRAST = 3;
const MIN_GUARD_CAP = 0.01;
const GUARD_MARGIN = 0.85;
const CHROME_ELEMENTS = "p, span, time, a, button, h1, h2, h3";

function guardCap(
  element: Element,
  probe: CanvasRenderingContext2D | null,
  hasText: boolean,
) {
  let channels = [255, 255, 255];
  let alpha = 1;
  if (probe) {
    probe.clearRect(0, 0, 1, 1);
    probe.fillStyle = "#ffffff";
    probe.fillStyle = getComputedStyle(element).color;
    probe.fillRect(0, 0, 1, 1);
    const [r, g, b, a] = probe.getImageData(0, 0, 1, 1).data;
    channels = [r, g, b];
    alpha = a / 255;
  }
  const [r, g, b] = channels.map(channel =>
    srgbToLinear(alpha * (channel / 255) + (1 - alpha) * BACKDROP_ENCODED),
  );
  const effective = luminance([r, g, b]);
  const needed = hasText ? TEXT_CONTRAST : ICON_CONTRAST;
  return Math.max(
    MIN_GUARD_CAP,
    GUARD_MARGIN * ((effective + 0.05) / needed - 0.05),
  );
}

function textExtent(element: Element) {
  const range = document.createRange();
  range.selectNodeContents(element);
  return range.getBoundingClientRect();
}

export function chromeGuards(
  surface: Element | null,
  bounds: DOMRect,
  probe: CanvasRenderingContext2D | null,
): Guard[] {
  if (!surface) return [];
  const guards: Guard[] = [];
  const bars = [...surface.children].filter(
    child => child.tagName === "HEADER" || child.tagName === "NAV",
  );
  for (const bar of bars) {
    for (const element of bar.querySelectorAll(CHROME_ELEMENTS)) {
      if (guards.length >= MAX_GUARDS) return guards;
      const style = getComputedStyle(element);
      if (style.visibility === "hidden") continue;
      const hasText = [...element.childNodes].some(
        node => node.nodeType === Node.TEXT_NODE && node.textContent?.trim(),
      );
      if (element.querySelector(CHROME_ELEMENTS) && !hasText) continue;
      const box = hasText
        ? textExtent(element)
        : element.getBoundingClientRect();
      if (box.width < 4 || box.height < 4) continue;
      guards.push({
        x: box.left - bounds.left,
        y: box.top - bounds.top,
        width: box.width,
        height: box.height,
        cap: guardCap(element, probe, hasText),
      });
    }
  }
  return guards;
}
