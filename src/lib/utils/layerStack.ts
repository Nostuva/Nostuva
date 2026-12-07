export const LAYER_ORDER = [
  "menu",
  "quickMenu",
  "sheet",
  "modal",
  "readerTop",
  "readerBase",
  "imageZoom",
  "immersive",
  "select",
] as const;

export type LayerKind = (typeof LAYER_ORDER)[number];

interface Layer {
  kind: LayerKind;
  close: () => void;
  sequence: number;
}

export function createLayerStack() {
  let layers: Layer[] = [];
  let sequence = 0;
  const listeners = new Set<(size: number) => void>();

  function rank(layer: Layer) {
    return LAYER_ORDER.indexOf(layer.kind);
  }

  function top(): Layer | undefined {
    let best: Layer | undefined;
    for (const layer of layers) {
      if (
        !best ||
        rank(layer) < rank(best) ||
        (rank(layer) === rank(best) && layer.sequence > best.sequence)
      )
        best = layer;
    }
    return best;
  }

  function changed() {
    for (const listener of listeners) listener(layers.length);
  }

  return {
    push(kind: LayerKind, close: () => void) {
      const layer: Layer = { kind, close, sequence: ++sequence };
      layers.push(layer);
      changed();
      return function remove() {
        if (!layers.includes(layer)) return;
        layers = layers.filter(entry => entry !== layer);
        changed();
      };
    },
    get size() {
      return layers.length;
    },
    get overlays() {
      return layers.filter(
        layer => layer.kind !== "readerTop" && layer.kind !== "readerBase",
      ).length;
    },
    topKind(): LayerKind | null {
      return top()?.kind ?? null;
    },
    has(kind: LayerKind) {
      return layers.some(layer => layer.kind === kind);
    },
    dismissTop() {
      const layer = top();
      if (!layer) return false;
      layer.close();
      return true;
    },
    subscribe(listener: (size: number) => void) {
      listeners.add(listener);
      return () => void listeners.delete(listener);
    },
  };
}

export type LayerStack = ReturnType<typeof createLayerStack>;

export const layerStack = createLayerStack();

export interface EscapeKeyEvent {
  key: string;
  defaultPrevented: boolean;
  isComposing: boolean;
  target?: EventTarget | null;
  preventDefault(): void;
}

export interface EscapeKeyOptions {
  stack: LayerStack;
  focusedEditable(): { blur(): void } | null;
  pageAction(): (() => void) | null;
  inEditor?(target: EventTarget | null | undefined): boolean;
}

export function createEscapeKeyHandler(options: EscapeKeyOptions) {
  let topWhenPressed: LayerKind | null = null;

  function observe(event: { key: string }) {
    if (event.key === "Escape") topWhenPressed = options.stack.topKind();
  }

  function swallowedByEditorAlone(event: EscapeKeyEvent) {
    return !!options.inEditor?.(event.target) && topWhenPressed !== "menu";
  }

  function onEscapeKey(event: EscapeKeyEvent) {
    if (event.key !== "Escape" || event.isComposing) return;
    if (event.defaultPrevented && !swallowedByEditorAlone(event)) return;
    if (options.stack.dismissTop()) {
      event.preventDefault();
      return;
    }
    const editable = options.focusedEditable();
    if (editable) {
      editable.blur();
      event.preventDefault();
      return;
    }
    const action = options.pageAction();
    if (!action) return;
    event.preventDefault();
    action();
  }

  return Object.assign(onEscapeKey, { observe });
}
