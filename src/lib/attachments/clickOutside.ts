import type { Attachment } from "svelte/attachments";

export type ClickOutsideExclude =
  | Element
  | string
  | (() => Element | null | undefined)
  | Array<Element | string | (() => Element | null | undefined)>;

export type ClickOutsideOptions<E extends Event = PointerEvent> = {
  /**
   * Whether the handler should run. Defaults to `true`.
   * You can toggle this without changing the attachment itself.
   */
  enabled?: boolean;

  /**
   * Document event to listen for. Defaults to `'pointerdown'`.
   * Common alternatives: `'mousedown'`, `'click'`, `'touchstart'`.
   */
  event?: keyof DocumentEventMap;

  /**
   * Register the listener in the capture phase. Defaults to `true`,
   * which makes it more reliable when other code calls stopPropagation.
   */
  capture?: boolean;

  /**
   * Elements/selectors that should be treated as "inside" for the purpose of this
   * handler — clicking them will NOT trigger `onOutside`, even if they're outside
   * of the attached element (useful for popovers/portals).
   */
  exclude?: ClickOutsideExclude;

  /**
   * Called when the user clicks/taps outside the element (and outside any excluded zones).
   */
  onOutside: (event: E) => void;
};

function toArray(
  exclude: ClickOutsideExclude | undefined,
): Array<Element | string | (() => Element | null | undefined)> {
  if (!exclude) return [];
  return Array.isArray(exclude) ? exclude : [exclude];
}

function getComposedPath(event: Event): EventTarget[] {
  // `composedPath()` is important for shadow DOM and for some portal-like scenarios.
  return typeof (event as Event & { composedPath?: () => EventTarget[] })
    .composedPath === "function"
    ? (event as Event & { composedPath: () => EventTarget[] }).composedPath()
    : [];
}

function matchesSelectorInPath(path: EventTarget[], selector: string): boolean {
  for (const t of path) {
    if (t instanceof Element && t.matches(selector)) return true;
  }
  return false;
}

function isEventInside(node: Element, event: Event): boolean {
  const target = event.target;
  if (target instanceof Node && node.contains(target)) return true;
  const path = getComposedPath(event);
  return path.includes(node);
}

function isEventExcluded(
  event: Event,
  exclude: ClickOutsideExclude | undefined,
): boolean {
  const target = event.target;
  const path = getComposedPath(event);

  for (const item of toArray(exclude)) {
    if (typeof item === "string") {
      if (target instanceof Element && target.closest(item)) return true;
      if (matchesSelectorInPath(path, item)) return true;
      continue;
    }

    const el = typeof item === "function" ? item() : item;
    if (!el) continue;
    if (target instanceof Node && el.contains(target)) return true;
    if (path.includes(el)) return true;
  }

  return false;
}

/**
 * Svelte 5 attachment factory.
 *
 * Usage:
 * ```svelte
 * <div
 *   {@attach clickOutside({
 *     onOutside: () => (open = false),
 *     exclude: ['[data-floating-ui-portal]', () => portalEl]
 *   })}
 * />
 * ```
 */
export function clickOutside<E extends Event = PointerEvent>(
  options: ClickOutsideOptions<E>,
): Attachment<HTMLElement> {
  return node => {
    const eventName = options.event ?? "pointerdown";
    const capture = options.capture ?? true;

    const onEvent = (event: Event) => {
      if (options.enabled === false) return;
      if (isEventInside(node, event)) return;
      if (isEventExcluded(event, options.exclude)) return;

      (options.onOutside as (event: Event) => void)(event);
    };

    document.addEventListener(eventName, onEvent, { capture });

    return () => {
      document.removeEventListener(eventName, onEvent, { capture });
    };
  };
}
