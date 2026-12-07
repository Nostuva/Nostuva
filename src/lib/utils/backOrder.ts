import type { LayerStack } from "./layerStack";

export type BackStep = "field" | "layer" | "page";

export interface BackOrderOptions {
  stack: LayerStack;
  focusedEditable(): { blur(): void } | null;
  page(): void;
}

export function createBackOrder(options: BackOrderOptions) {
  return function back(): BackStep {
    const editable = options.focusedEditable();
    if (editable) {
      editable.blur();
      return "field";
    }
    if (options.stack.dismissTop()) return "layer";
    options.page();
    return "page";
  };
}

export function editableHoldingKeyboard(
  editable: HTMLElement | null,
  keyboardUp: boolean,
): HTMLElement | null {
  if (!keyboardUp || editable?.hasAttribute("data-layer-field")) return null;
  return editable;
}
