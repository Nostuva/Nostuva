const ROW = "[data-focus-row]";
const SECTION = "[data-lotus-section]";
const HEADING = "[data-focus-heading]";

interface Remembered {
  element: Element;
  row: Element | null;
  section: string | null;
  position: number;
}

function headings(root: HTMLElement): HTMLElement[] {
  return [...root.querySelectorAll<HTMLElement>(HEADING)];
}

function remember(root: HTMLElement, element: Element): Remembered {
  const section = element.closest<HTMLElement>(SECTION);
  const heading = section?.querySelector<HTMLElement>(HEADING) ?? null;
  return {
    element,
    row: element.closest(ROW),
    section: section?.dataset.lotusSection ?? null,
    position: heading ? headings(root).indexOf(heading) : 0,
  };
}

function inside(root: HTMLElement, element: Element | null): boolean {
  return !!element && element.isConnected && root.contains(element);
}

function successor(root: HTMLElement, from: Remembered): HTMLElement | null {
  if (inside(root, from.row)) return from.row as HTMLElement;
  const all = headings(root);
  const sameSection = all.find(
    heading =>
      heading.closest<HTMLElement>(SECTION)?.dataset.lotusSection ===
      from.section,
  );
  return sameSection ?? all[Math.min(from.position, all.length - 1)] ?? null;
}

function removesFocused(
  records: readonly MutationRecord[],
  focused: Element,
): boolean {
  return records.some(record =>
    [...record.removedNodes].some(node => node.contains(focused)),
  );
}

export function keepFocus(root: HTMLElement): () => void {
  let remembered: Remembered | null = null;
  let dislodged = false;
  let timer: ReturnType<typeof setTimeout> | undefined;

  function absorb(records: readonly MutationRecord[]) {
    if (remembered && removesFocused(records, remembered.element))
      dislodged = true;
  }

  function schedule() {
    clearTimeout(timer);
    timer = setTimeout(restore);
  }

  function onFocusIn(event: FocusEvent) {
    if (!(event.target instanceof Element)) return;
    observer.takeRecords();
    dislodged = false;
    remembered = remember(root, event.target);
  }

  function onFocusOut(event: FocusEvent) {
    const next = event.relatedTarget;
    if (next instanceof Node) {
      if (!root.contains(next)) remembered = null;
      return;
    }
    const left = event.target;
    queueMicrotask(() => {
      absorb(observer.takeRecords());
      if (!(left instanceof Node) || document.activeElement === left) return;
      if (dislodged || !left.isConnected) schedule();
      else remembered = null;
    });
  }

  function restore() {
    if (!remembered) return;
    const active = document.activeElement;
    if (active && active !== document.body) {
      dislodged = false;
      return;
    }
    if (!dislodged && inside(root, remembered.element)) return;
    const target = inside(root, remembered.element)
      ? (remembered.element as HTMLElement)
      : successor(root, remembered);
    target?.focus({ preventScroll: true });
  }

  const observer = new MutationObserver(records => {
    absorb(records);
    schedule();
  });
  observer.observe(root, { childList: true, subtree: true });
  root.addEventListener("focusin", onFocusIn);
  root.addEventListener("focusout", onFocusOut);

  return () => {
    clearTimeout(timer);
    observer.disconnect();
    root.removeEventListener("focusin", onFocusIn);
    root.removeEventListener("focusout", onFocusOut);
  };
}
