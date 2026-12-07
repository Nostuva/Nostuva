const TEXT_ENTRY =
  "input:not([type=checkbox]):not([type=radio]):not([type=range]):not([type=button]):not([type=submit]):not([type=reset]):not([type=file]):not([type=color]), textarea, select";

export function isTextEntry(element: Element | null): element is HTMLElement {
  if (!(element instanceof HTMLElement)) return false;
  return element.isContentEditable || element.matches(TEXT_ENTRY);
}

export function focusedTextEntry(): HTMLElement | null {
  const element = document.activeElement;
  return isTextEntry(element) ? element : null;
}

const TABBABLE =
  "button, a[href], input, textarea, select, [tabindex]:not([tabindex='-1'])";

export function tabbableWithin(container: HTMLElement): HTMLElement[] {
  return [...container.querySelectorAll<HTMLElement>(TABBABLE)].filter(
    node =>
      !node.hasAttribute("disabled") &&
      !node.closest("[inert]") &&
      node.getClientRects().length > 0,
  );
}

export function cycleTab(container: HTMLElement, event: KeyboardEvent) {
  if (event.key !== "Tab") return;
  const controls = tabbableWithin(container);
  const first = controls[0];
  const last = controls.at(-1);
  if (!first || !last) {
    event.preventDefault();
    container.focus();
    return;
  }
  const active = document.activeElement;
  if (event.shiftKey && (active === first || active === container)) {
    event.preventDefault();
    last.focus();
  } else if (!event.shiftKey && active === last) {
    event.preventDefault();
    first.focus();
  }
}
