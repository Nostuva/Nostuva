import { mount, unmount } from "svelte";
import type { PluginKey } from "@tiptap/pm/state";
import {
  exitSuggestion,
  type SuggestionKeyDownProps,
  type SuggestionProps,
} from "@tiptap/suggestion";
import SuggestionMenu from "../SuggestionMenu.svelte";
import { layerStack } from "../../../utils/layerStack";
import { formFactor } from "$lib/runes/formFactor.svelte";
import { keyboardInset } from "$lib/runes/keyboardInset.svelte";
import { dockTopEdge } from "../dock/dockEdge";
import { MenuController } from "./menuKeys";
import { safeAreaTop } from "./safeAreaTop";
import {
  MENU_GAP,
  MENU_MAX_HEIGHT,
  VIEWPORT_PADDING,
  clampLeft,
  placeMenu,
  type MenuSide,
} from "./menuPlacement";
import type { MenuEntry, MenuViewState } from "./types";

export interface MenuAdapter<Item> {
  closeLabel: string;
  closeWhenEmpty: boolean;
  entries(items: Item[]): MenuEntry[];
  hint(items: Item[], query: string): string | null;
}

interface MenuHandle {
  setState(state: MenuViewState): void;
}

function bottomLimit(): number {
  const keyboardTop = window.innerHeight - keyboardInset.height;
  if (formFactor.compact) return keyboardTop;
  return Math.min(keyboardTop, dockTopEdge() ?? keyboardTop);
}

export function createMenuRenderer<Item>(
  pluginKey: PluginKey,
  adapter: MenuAdapter<Item>,
) {
  return () => {
    const controller = new MenuController();
    let handle: MenuHandle | null = null;
    let floatingElement: HTMLDivElement | null = null;
    let latest: SuggestionProps<Item, Item> | null = null;
    let entries: MenuEntry[] = [];
    let renderedQuery: string | null = null;
    let pendingEnterQuery: string | null = null;
    let removeLayer: (() => void) | null = null;
    let side: MenuSide | undefined;
    let sizeObserver: ResizeObserver | null = null;

    function close() {
      if (!latest) return;
      const view = latest.editor.view;
      exitSuggestion(view, pluginKey);
      view.focus();
    }

    function pick(index: number) {
      const item = latest?.items[index];
      if (!latest || latest.loading || item === undefined) return false;
      latest.command(item);
      return true;
    }

    function requestEnter() {
      if (!latest) return false;
      if (latest.loading) {
        pendingEnterQuery = latest.query;
        return true;
      }
      return pick(controller.highlightedIndex);
    }

    function acceptParagraph(event: Event) {
      const input = event as InputEvent;
      if (!["insertParagraph", "insertLineBreak"].includes(input.inputType))
        return;
      if (!latest || !input.cancelable) return;
      if (
        !latest.loading &&
        latest.items[controller.highlightedIndex] === undefined
      )
        return;
      input.preventDefault();
      input.stopImmediatePropagation();
      queueMicrotask(requestEnter);
    }

    function dismissOnOutsidePointer(event: PointerEvent) {
      if (!floatingElement || !latest) return;
      if (
        event.target instanceof Node &&
        floatingElement.contains(event.target)
      )
        return;
      exitSuggestion(latest.editor.view, pluginKey);
    }

    function viewState(props: SuggestionProps<Item, Item>): MenuViewState {
      return {
        entries,
        highlightedIndex: controller.highlightedIndex,
        hint: adapter.hint(props.items, props.query),
        query: props.query,
      };
    }

    function position() {
      const clientRect = latest?.clientRect?.();
      const element = floatingElement;
      if (!clientRect || !element) return;

      const placement = placeMenu(
        {
          caretTop: clientRect.top,
          caretBottom: clientRect.bottom,
          topLimit: safeAreaTop(),
          bottomLimit: bottomLimit(),
        },
        formFactor.compact ? Infinity : MENU_MAX_HEIGHT,
        side,
      );
      side = placement.side === "sheet" ? undefined : placement.side;
      element.dataset.placement = placement.side;
      element.style.maxHeight = `${placement.maxHeight}px`;
      if (placement.side === "sheet") {
        placeAsSheet(element);
        return;
      }
      element.style.width = "max-content";
      element.style.right = "auto";
      element.style.left = `${clampLeft(clientRect.left, element.offsetWidth, window.innerWidth)}px`;
      if (placement.side === "below") {
        element.style.top = `${clientRect.bottom + MENU_GAP}px`;
        element.style.bottom = "auto";
      } else {
        element.style.top = "auto";
        element.style.bottom = `${window.innerHeight - clientRect.top + MENU_GAP}px`;
      }
    }

    function placeAsSheet(element: HTMLDivElement) {
      element.style.left = `${VIEWPORT_PADDING}px`;
      element.style.right = `${VIEWPORT_PADDING}px`;
      element.style.width = "auto";
      element.style.top = "auto";
      element.style.bottom = `${window.innerHeight - bottomLimit() + VIEWPORT_PADDING}px`;
    }

    function open() {
      const element = document.createElement("div");
      Object.assign(element.style, {
        position: "fixed",
        top: "0",
        left: "0",
        width: "max-content",
        maxWidth: `calc(100vw - ${VIEWPORT_PADDING * 2}px)`,
        display: "flex",
        zIndex: "9000",
      });
      document.body.appendChild(element);
      floatingElement = element;
      sizeObserver = new ResizeObserver(position);
      sizeObserver.observe(element);
      if (latest) sizeObserver.observe(latest.editor.view.dom);
      document.addEventListener("scroll", position, true);
      latest?.editor.view.dom.addEventListener(
        "beforeinput",
        acceptParagraph,
        true,
      );

      handle = mount(SuggestionMenu, {
        target: element,
        props: { closeLabel: adapter.closeLabel, onPick: pick, onClose: close },
      }) as MenuHandle;

      document.addEventListener("pointerdown", dismissOnOutsidePointer, true);
      removeLayer = layerStack.push("menu", close);
    }

    function render(props: SuggestionProps<Item, Item>) {
      latest = props;
      entries = adapter.entries(props.items);
      if (renderedQuery !== props.query) controller.reset();
      renderedQuery = props.query;
      controller.setIds(entries.map(entry => entry.id));
      handle?.setState(viewState(props));
    }

    function receive(props: SuggestionProps<Item, Item>) {
      latest = props;
      if (props.loading) {
        handle?.setState({
          entries: [],
          highlightedIndex: -1,
          hint: "Finding matches…",
          query: props.query,
        });
        return;
      }
      const requestedEnter = pendingEnterQuery === props.query;
      pendingEnterQuery = null;
      if (requestedEnter) {
        queueMicrotask(() => {
          if (latest !== props) return;
          if (props.items.length) pick(controller.highlightedIndex);
          else {
            exitSuggestion(props.editor.view, pluginKey);
            props.editor.commands.keyboardShortcut("Enter");
          }
        });
      }

      if (props.items.length === 0 && adapter.closeWhenEmpty) {
        const view = props.editor.view;
        queueMicrotask(() => exitSuggestion(view, pluginKey));
        return;
      }

      if (!handle) open();
      render(props);
      position();
    }

    return {
      onStart(props: SuggestionProps<Item, Item>) {
        controller.reset();
        receive(props);
      },
      onUpdate: receive,
      onKeyDown({ event }: SuggestionKeyDownProps) {
        if (
          event.key === "Enter" &&
          !event.shiftKey &&
          !event.ctrlKey &&
          !event.metaKey &&
          !event.altKey
        )
          return requestEnter();
        if (latest?.loading) return false;
        const outcome = controller.handleKey(event);
        if (outcome.kind === "pass") return false;

        if (outcome.kind === "highlighted") {
          if (latest) handle?.setState(viewState(latest));
        } else {
          return pick(outcome.index);
        }
        return true;
      },
      onExit() {
        latest?.editor.view.dom.removeEventListener(
          "beforeinput",
          acceptParagraph,
          true,
        );
        document.removeEventListener(
          "pointerdown",
          dismissOnOutsidePointer,
          true,
        );
        removeLayer?.();
        removeLayer = null;
        sizeObserver?.disconnect();
        sizeObserver = null;
        document.removeEventListener("scroll", position, true);
        side = undefined;
        renderedQuery = null;
        pendingEnterQuery = null;
        if (handle) unmount(handle);
        floatingElement?.remove();
        handle = null;
        floatingElement = null;
        latest = null;
      },
    };
  };
}
