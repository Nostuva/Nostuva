import { scrollerOf } from "../../blocks/blockHandles";
import { dockTopEdge } from "../../dock/dockEdge";
import { icons } from "../../dock/icons";

const GAP_PX = 6;
const EDGE_PX = 8;

export interface TableMenuItem {
  label: string;
  run: () => void;
  danger?: boolean;
  checked?: boolean;
  disabled?: boolean;
}

export interface OpenTableMenu {
  close: () => void;
  reposition: () => void;
}

function itemButton(item: TableMenuItem, close: () => void) {
  const button = document.createElement("button");
  button.type = "button";
  button.className = "table-menu__item";
  button.setAttribute("role", "menuitem");
  button.classList.toggle("is-danger", !!item.danger);
  button.disabled = !!item.disabled;
  const label = document.createElement("span");
  label.textContent = item.label;
  button.append(label);
  if (item.checked !== undefined) {
    const mark = document.createElement("span");
    mark.className = "table-menu__check";
    mark.innerHTML = item.checked ? icons.check : "";
    button.setAttribute("role", "menuitemcheckbox");
    button.setAttribute("aria-checked", String(item.checked));
    button.append(mark);
  }
  button.addEventListener("pointerdown", event => event.preventDefault());
  button.addEventListener("click", () => {
    close();
    item.run();
  });
  return button;
}

function visibleBounds(host: HTMLElement) {
  const scroller = scrollerOf(host);
  const box =
    scroller === document.scrollingElement
      ? {
          top: 0,
          bottom: window.innerHeight,
          left: 0,
          right: window.innerWidth,
        }
      : scroller.getBoundingClientRect();
  return {
    top: Math.max(EDGE_PX, box.top + EDGE_PX),
    bottom:
      Math.min(window.innerHeight, dockTopEdge() ?? Infinity, box.bottom) -
      EDGE_PX,
    left: Math.max(EDGE_PX, box.left + EDGE_PX),
    right: Math.min(window.innerWidth, box.right) - EDGE_PX,
  };
}

function place(menu: HTMLElement, anchor: HTMLElement, host: HTMLElement) {
  const hostBox = host.getBoundingClientRect();
  const anchorBox = anchor.getBoundingClientRect();
  const bounds = visibleBounds(host);
  const width = menu.offsetWidth;
  const height = menu.offsetHeight;
  const below = anchorBox.bottom + GAP_PX;
  const above = anchorBox.top - GAP_PX - height;
  const wanted =
    below + height <= bounds.bottom
      ? below
      : above >= bounds.top
        ? above
        : below;
  const top = Math.max(bounds.top, Math.min(wanted, bounds.bottom - height));
  const left = Math.max(
    bounds.left,
    Math.min(anchorBox.left, bounds.right - width),
  );
  menu.style.transform = `translate(${left - hostBox.left}px, ${top - hostBox.top}px)`;
}

export function openTableMenu(
  anchor: HTMLElement,
  host: HTMLElement,
  label: string,
  items: TableMenuItem[],
  onClosed: () => void,
): OpenTableMenu {
  const menu = document.createElement("div");
  menu.className = "table-menu";
  menu.setAttribute("role", "menu");
  menu.setAttribute("aria-label", label);
  let closed = false;

  function close() {
    if (closed) return;
    closed = true;
    document.removeEventListener("pointerdown", onOutside, true);
    document.removeEventListener("keydown", onKey, true);
    menu.remove();
    onClosed();
  }

  function onOutside(event: PointerEvent) {
    const target = event.target as Node | null;
    if (target && (menu.contains(target) || anchor.contains(target))) return;
    close();
  }

  function onKey(event: KeyboardEvent) {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      close();
      return;
    }
    if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
    event.preventDefault();
    const buttons = [...menu.querySelectorAll<HTMLElement>("button")];
    const at = buttons.indexOf(document.activeElement as HTMLElement);
    const step = event.key === "ArrowDown" ? 1 : -1;
    buttons[(at + step + buttons.length) % buttons.length]?.focus();
  }

  for (const item of items) menu.append(itemButton(item, close));
  host.append(menu);
  place(menu, anchor, host);
  document.addEventListener("pointerdown", onOutside, true);
  document.addEventListener("keydown", onKey, true);
  return { close, reposition: () => place(menu, anchor, host) };
}
