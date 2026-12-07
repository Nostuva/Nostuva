export interface Box {
  x0: number;
  y0: number;
  x1: number;
  y1: number;
}

export interface ViewSize {
  w: number;
  h: number;
}

export interface Framing {
  scale: number;
  offsetX: number;
  offsetY: number;
}

export interface FramingBoxes {
  master: ViewSize;
  must: Box;
  want: Box;
  margin: number;
  band?: { y0: number; y1: number };
}

function clamp(value: number, low: number, high: number): number {
  return Math.min(high, Math.max(low, value));
}

function visibleStart(
  visible: number,
  length: number,
  must: readonly [number, number],
  want: readonly [number, number],
  margin: number,
  usable = visible,
  band: readonly [number, number] | null = null,
  lead = 0,
): number {
  if (visible >= length) return (length - visible) / 2;
  const centred = (want[0] + want[1]) / 2 - visible / 2;
  const lowest = must[1] + margin - usable;
  const highest = must[0] - margin - lead;
  let kept =
    lowest > highest
      ? (must[0] + must[1]) / 2 - usable / 2
      : clamp(centred, lowest, highest);
  if (band && band[1] - band[0] <= usable - lead + 1e-6)
    kept = clamp(kept, band[1] - usable, band[0] - lead);
  return clamp(kept, 0, length - visible);
}

function fitInside(
  offset: number,
  view: number,
  content: number,
  must: readonly [number, number],
  margin: number,
): number {
  if (content <= view) return (view - content) / 2;
  const from = offset + must[0] - margin;
  const to = offset + must[1] + margin;
  let shifted = offset;
  if (to - from > view) shifted = view / 2 - (from + to) / 2 + offset;
  else if (from < 0) shifted -= from;
  else if (to > view) shifted -= to - view;
  return clamp(shifted, view - content, 0);
}

export function roomFraming(
  view: ViewSize,
  boxes: FramingBoxes,
  frame: ViewSize | null = null,
  bottomInset = 0,
  topInset = 0,
): Framing {
  const reference = frame ?? view;
  const { master, must, want, margin, band } = boxes;
  const inset = clamp(bottomInset, 0, reference.h * 0.5);
  const lead = clamp(topInset, 0, reference.h * 0.3);
  const cover = Math.max(reference.w / master.w, reference.h / master.h);
  const fit = band ? (reference.h - inset - lead) / (band.y1 - band.y0) : cover;
  const clearOfBar = band ? inset / (master.h - band.y1) : 0;
  const scale = Math.min(Math.max(cover, clearOfBar), fit);
  let offsetX =
    -visibleStart(
      reference.w / scale,
      master.w,
      [must.x0, must.x1],
      [want.x0, want.x1],
      margin,
    ) * scale;
  let offsetY =
    -visibleStart(
      reference.h / scale,
      master.h,
      [must.y0, must.y1],
      [want.y0, want.y1],
      margin,
      (reference.h - inset) / scale,
      band ? [band.y0, band.y1] : null,
      lead / scale,
    ) * scale;
  if (frame) {
    offsetX = fitInside(
      offsetX + (view.w - frame.w) / 2,
      view.w,
      master.w * scale,
      [must.x0 * scale, must.x1 * scale],
      margin * scale,
    );
    offsetY = fitInside(
      offsetY + (view.h - frame.h) / 2,
      view.h,
      master.h * scale,
      [must.y0 * scale, must.y1 * scale],
      margin * scale,
    );
  }
  return { scale, offsetX, offsetY };
}

export function boxInView(box: Box, framing: Framing) {
  return {
    left: framing.offsetX + box.x0 * framing.scale,
    top: framing.offsetY + box.y0 * framing.scale,
    width: (box.x1 - box.x0) * framing.scale,
    height: (box.y1 - box.y0) * framing.scale,
  };
}

export interface TopChip {
  right: number;
  bottom: number;
}

const CHIP_GAP = 8;

export function roomFramingClearOfChip(
  view: ViewSize,
  boxes: FramingBoxes,
  frame: ViewSize | null,
  bottomInset: number,
  chip: TopChip | null,
): Framing {
  const base = roomFraming(view, boxes, frame, bottomInset);
  if (!chip) return base;
  const scroll = boxInView(
    {
      x0: boxes.must.x0,
      y0: boxes.must.y0,
      x1: boxes.must.x1,
      y1: boxes.must.y1,
    },
    base,
  );
  const covered =
    scroll.left < chip.right + CHIP_GAP && scroll.top < chip.bottom + CHIP_GAP;
  return covered
    ? roomFraming(view, boxes, frame, bottomInset, chip.bottom + CHIP_GAP)
    : base;
}
