export const CHROME_SELECTOR =
  'header, nav, aside, .note-bar, .dock-limit, [role="toolbar"], [role="dialog"], [role="listbox"], [role="menu"], [popover], .sheet-layer, .suggestion-menu, .dock-menu, .link-field, .task-selection-bar, [data-note-task-selection], [role="tooltip"]';
const SKIPPED = `${CHROME_SELECTOR}, [data-backdrop-ignore], .measure-probe, img, video, canvas, svg`;
const REACH_VIEWPORTS = 2;
const CHROME_MAX_SHARE = 0.5;

export interface Origin {
  left: number;
  top: number;
  width: number;
  height: number;
}

function visible(element: Element) {
  const style = getComputedStyle(element);
  return style.display !== "none" && style.visibility !== "hidden";
}

function push(out: number[], box: DOMRect, origin: Origin) {
  if (box.width < 1 || box.height < 1) return;
  out.push(box.left - origin.left, box.top - origin.top, box.width, box.height);
}

let measureContext: CanvasRenderingContext2D | null = null;

function fieldText(
  out: number[],
  field: HTMLTextAreaElement | HTMLInputElement,
  origin: Origin,
) {
  const value = field.value || field.placeholder;
  if (!value) return;
  const box = field.getBoundingClientRect();
  const style = getComputedStyle(field);
  const lineHeight =
    parseFloat(style.lineHeight) || parseFloat(style.fontSize) * 1.3;
  measureContext ??= document.createElement("canvas").getContext("2d");
  if (!measureContext || box.height > lineHeight * 1.6)
    return push(out, box, origin);
  measureContext.font = `${style.fontWeight} ${style.fontSize} ${style.fontFamily}`;
  const inset = parseFloat(style.paddingLeft) || 0;
  const width = Math.min(
    box.width,
    measureContext.measureText(value).width + inset * 2,
  );
  out.push(box.left - origin.left, box.top - origin.top, width, box.height);
}

export function measureText(column: Element, origin: Origin): Float32Array {
  const out: number[] = [];
  const top = origin.top - origin.height * REACH_VIEWPORTS;
  const bottom = origin.top + origin.height * (1 + REACH_VIEWPORTS);
  const range = document.createRange();
  const walker = document.createTreeWalker(
    column,
    NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT,
    {
      acceptNode(node) {
        if (node.nodeType === Node.TEXT_NODE)
          return node.nodeValue?.trim()
            ? NodeFilter.FILTER_ACCEPT
            : NodeFilter.FILTER_REJECT;
        const element = node as Element;
        if (element.matches(SKIPPED)) return NodeFilter.FILTER_REJECT;
        if (
          element instanceof HTMLTextAreaElement ||
          element instanceof HTMLInputElement
        ) {
          if (visible(element)) fieldText(out, element, origin);
          return NodeFilter.FILTER_REJECT;
        }
        const box = element.getBoundingClientRect();
        if (box.bottom < top || box.top > bottom)
          return NodeFilter.FILTER_REJECT;
        return NodeFilter.FILTER_SKIP;
      },
    },
  );
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    range.selectNodeContents(node);
    for (const box of range.getClientRects()) push(out, box, origin);
  }
  return new Float32Array(out);
}

export function measureChrome(layer: Element, origin: Origin): Float32Array {
  const out: number[] = [];
  const area = origin.width * origin.height;
  for (const element of document.querySelectorAll(CHROME_SELECTOR)) {
    if (layer.contains(element) || element.closest("[data-backdrop-ignore]"))
      continue;
    const box = element.getBoundingClientRect();
    if (box.width < 1 || box.height < 1) continue;
    if (box.width * box.height > area * CHROME_MAX_SHARE) continue;
    if (box.bottom < origin.top || box.top > origin.top + origin.height)
      continue;
    if (!visible(element)) continue;
    push(out, box, origin);
  }
  return new Float32Array(out);
}
