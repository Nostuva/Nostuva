export type MenuOrigin = "mouse" | "keyboard" | "touch";

export type MenuAnchor = { x: number; y: number; origin: MenuOrigin };

const EDGE = 8;
const TOUCH_GAP = 18;
const ITEM_SELECTOR =
  '[role="menuitem"]:not(:disabled), [role="menuitemcheckbox"]:not(:disabled)';

export function placeMenu(
  anchor: MenuAnchor,
  width: number,
  height: number,
  viewport = { width: window.innerWidth, height: window.innerHeight },
) {
  const maxLeft = viewport.width - width - EDGE;
  const maxTop = viewport.height - height - EDGE;
  const gap = anchor.origin === "touch" ? TOUCH_GAP : 0;
  const left =
    anchor.origin === "touch"
      ? anchor.x - width / 2
      : anchor.x <= maxLeft
        ? anchor.x
        : anchor.x - width;
  const below = anchor.y + gap;
  const top = below <= maxTop ? below : anchor.y - height - gap;
  return {
    left: Math.max(EDGE, Math.min(left, maxLeft)),
    top: Math.max(EDGE, Math.min(top, maxTop)),
  };
}

export function menuItems(root: ParentNode | null | undefined) {
  return Array.from(root?.querySelectorAll<HTMLElement>(ITEM_SELECTOR) ?? []);
}

function centre(element: HTMLElement) {
  const rect = element.getBoundingClientRect();
  return { x: rect.left + rect.width / 2, y: rect.top + rect.height / 2, rect };
}

function stepVertical(root: HTMLElement, delta: 1 | -1) {
  const list = menuItems(root);
  if (!list.length) return;
  const active = document.activeElement as HTMLElement | null;
  const wrap = () => list[delta > 0 ? 0 : list.length - 1].focus();
  if (!active || !list.includes(active)) return wrap();
  const from = centre(active);
  const beyond = list.filter(candidate => {
    const rect = candidate.getBoundingClientRect();
    return delta > 0
      ? rect.top >= from.rect.bottom - 2
      : rect.bottom <= from.rect.top + 2;
  });
  if (!beyond.length) return wrap();
  const score = (candidate: HTMLElement) => {
    const point = centre(candidate);
    return Math.abs(point.y - from.y) * 1000 + Math.abs(point.x - from.x);
  };
  beyond.sort((a, b) => score(a) - score(b))[0].focus();
}

function stepAcross(active: HTMLElement, delta: 1 | -1) {
  const row = menuItems(active.parentElement);
  row[row.indexOf(active) + delta]?.focus();
}

export function menuKeydown(
  event: KeyboardEvent,
  root: HTMLElement | null,
  close: (restoreFocus: boolean) => void,
) {
  if (!root) return;
  const active = document.activeElement as HTMLElement | null;
  switch (event.key) {
    case "ArrowDown":
    case "ArrowUp":
      event.preventDefault();
      stepVertical(root, event.key === "ArrowDown" ? 1 : -1);
      break;
    case "ArrowLeft":
    case "ArrowRight":
      if (!active?.dataset.cell) break;
      event.preventDefault();
      stepAcross(active, event.key === "ArrowRight" ? 1 : -1);
      break;
    case "Home":
    case "End":
      event.preventDefault();
      menuItems(root)
        .at(event.key === "Home" ? 0 : -1)
        ?.focus();
      break;
    case "Tab":
      close(false);
      break;
  }
}

export function watchDismiss(
  root: () => HTMLElement | null,
  close: () => void,
) {
  function outside(event: Event) {
    if (root()?.contains(event.target as Node)) return;
    close();
  }
  window.addEventListener("pointerdown", outside, true);
  window.addEventListener("scroll", outside, { capture: true, passive: true });
  window.addEventListener("resize", close);
  window.addEventListener("blur", close);
  return () => {
    window.removeEventListener("pointerdown", outside, true);
    window.removeEventListener("scroll", outside, true);
    window.removeEventListener("resize", close);
    window.removeEventListener("blur", close);
  };
}
