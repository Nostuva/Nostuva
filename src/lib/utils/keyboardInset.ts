export interface KeyboardMeasureInput {
  layoutHeight: number;
  visualHeight: number;
  visualOffsetTop: number;
  virtualKeyboardHeight: number;
  nativeImeHeight: number;
}

export interface KeyboardMeasure {
  inset: number;
  overlap: number;
}

export interface NativeInsets {
  edges: Record<string, number>;
  imeHeight: number;
}

export function measureKeyboard({
  layoutHeight,
  visualHeight,
  visualOffsetTop,
  virtualKeyboardHeight,
  nativeImeHeight,
}: KeyboardMeasureInput): KeyboardMeasure {
  const visualInset = Math.max(
    0,
    layoutHeight - visualHeight - visualOffsetTop,
  );
  const overlayInset = Math.max(virtualKeyboardHeight, nativeImeHeight);
  return {
    inset: Math.max(visualInset, overlayInset),
    overlap: visualInset > 0 ? 0 : overlayInset,
  };
}

export function parseNativeInsets(
  json: string,
  pixelRatio: number,
): NativeInsets {
  const { ime = 0, ...edgePixels } = JSON.parse(json) as Record<string, number>;
  const edges: Record<string, number> = {};
  for (const [edge, pixels] of Object.entries(edgePixels)) {
    edges[edge] = pixels / pixelRatio;
  }
  return { edges, imeHeight: ime / pixelRatio };
}
