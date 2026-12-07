import type { PdfShape } from "./annotations";
import { isStroke, resolveShapeStyle } from "./shapeStyle";

export const TOUCH_REACH = 12;
export const MOUSE_REACH = 6;
export const HANDLE_SIZE = 44;
export const HANDLE_INSET = 8;

export interface Point {
  x: number;
  y: number;
}

export interface Box {
  left: number;
  top: number;
  width: number;
  height: number;
}

export function isFilled(shape: Pick<PdfShape, "type" | "opacity" | "filled">) {
  return !isStroke(shape.type) && shape.filled !== false && shape.opacity > 0;
}

function segmentDistance(p: Point, a: Point, b: Point) {
  const dx = b.x - a.x;
  const dy = b.y - a.y;
  const length = dx * dx + dy * dy;
  const t = length
    ? Math.max(0, Math.min(1, ((p.x - a.x) * dx + (p.y - a.y) * dy) / length))
    : 0;
  return Math.hypot(p.x - a.x - t * dx, p.y - a.y - t * dy);
}

export function polylineDistance(p: Point, points: Point[]) {
  if (points.length === 1)
    return Math.hypot(p.x - points[0].x, p.y - points[0].y);
  let nearest = Infinity;
  for (let i = 1; i < points.length; i++) {
    nearest = Math.min(nearest, segmentDistance(p, points[i - 1], points[i]));
  }
  return nearest;
}

export function boxDistance(p: Point, box: Box, filled: boolean) {
  const right = box.left + box.width;
  const bottom = box.top + box.height;
  const inside =
    p.x >= box.left && p.x <= right && p.y >= box.top && p.y <= bottom;
  if (inside && filled) return 0;
  if (inside)
    return Math.min(p.x - box.left, right - p.x, p.y - box.top, bottom - p.y);
  const dx = Math.max(box.left - p.x, 0, p.x - right);
  const dy = Math.max(box.top - p.y, 0, p.y - bottom);
  return Math.hypot(dx, dy);
}

function ellipseDistance(p: Point, box: Box, filled: boolean) {
  const rx = box.width / 2;
  const ry = box.height / 2;
  const cx = box.left + rx;
  const cy = box.top + ry;
  if (rx === 0 || ry === 0)
    return segmentDistance(
      p,
      { x: box.left, y: box.top },
      { x: box.left + box.width, y: box.top + box.height },
    );
  const dx = p.x - cx;
  const dy = p.y - cy;
  if (filled && Math.hypot(dx / rx, dy / ry) <= 1) return 0;
  const near = nearestOnEllipse(Math.abs(dx), Math.abs(dy), rx, ry);
  return Math.hypot(Math.abs(dx) - near.x, Math.abs(dy) - near.y);
}

// Iterates the curvature-centre construction (Chou 2019); three rounds land within a fraction of a pixel
function nearestOnEllipse(px: number, py: number, a: number, b: number) {
  if (px + py < 1e-9) return a <= b ? { x: a, y: 0 } : { x: 0, y: b };
  let tx = Math.SQRT1_2;
  let ty = Math.SQRT1_2;
  for (let round = 0; round < 4; round++) {
    const ex = ((a * a - b * b) * tx ** 3) / a;
    const ey = ((b * b - a * a) * ty ** 3) / b;
    const r = Math.hypot(a * tx - ex, b * ty - ey);
    const q = Math.hypot(px - ex, py - ey) || 1;
    tx = Math.min(1, Math.max(0, (((px - ex) * r) / q + ex) / a));
    ty = Math.min(1, Math.max(0, (((py - ey) * r) / q + ey) / b));
    const length = Math.hypot(tx, ty) || 1;
    tx /= length;
    ty /= length;
  }
  return { x: a * tx, y: b * ty };
}

export function shapeCorners(shape: PdfShape, width: number, height: number) {
  return {
    a: { x: shape.x0 * width, y: shape.y0 * height },
    b: { x: shape.x1 * width, y: shape.y1 * height },
  };
}

function shapeBox(a: Point, b: Point): Box {
  return {
    left: Math.min(a.x, b.x),
    top: Math.min(a.y, b.y),
    width: Math.abs(b.x - a.x),
    height: Math.abs(b.y - a.y),
  };
}

export function shapeDistance(
  shape: PdfShape,
  p: Point,
  width: number,
  height: number,
) {
  const { a, b } = shapeCorners(shape, width, height);
  if (isStroke(shape.type)) return segmentDistance(p, a, b);
  const box = shapeBox(a, b);
  return shape.type === "ellipse"
    ? ellipseDistance(p, box, isFilled(shape))
    : boxDistance(p, box, isFilled(shape));
}

export const ARROWHEAD_LENGTH = 4;
export const ARROWHEAD_HALF_WIDTH = 1.5;

export function arrowHead(
  a: Point,
  b: Point,
  stroke: number,
  clamp = true,
  widthScale = 1,
  heightScale = widthScale,
): [Point, Point, Point] | null {
  const length = Math.hypot(b.x - a.x, b.y - a.y);
  if (!length) return null;
  const d = { x: (b.x - a.x) / length, y: (b.y - a.y) / length };
  const back = clamp
    ? Math.min(length, ARROWHEAD_LENGTH * stroke * heightScale)
    : ARROWHEAD_LENGTH * stroke * heightScale;
  const base = { x: b.x - d.x * back, y: b.y - d.y * back };
  const half = Math.max(stroke / 2, ARROWHEAD_HALF_WIDTH * stroke * widthScale);
  return [
    b,
    { x: base.x - d.y * half, y: base.y + d.x * half },
    { x: base.x + d.y * half, y: base.y - d.x * half },
  ];
}

export function arrowOutline(
  a: Point,
  b: Point,
  stroke: number,
  widthScale = 1,
  heightScale = widthScale,
): Point[] | null {
  const head = arrowHead(a, b, stroke, true, widthScale, heightScale);
  if (!head) return null;
  const [tip, left, right] = head;
  const length = Math.hypot(b.x - a.x, b.y - a.y);
  const n = { x: -(b.y - a.y) / length, y: (b.x - a.x) / length };
  const side = (p: Point, sign: number) => ({
    x: p.x + (n.x * stroke * sign) / 2,
    y: p.y + (n.y * stroke * sign) / 2,
  });
  const base = { x: (left.x + right.x) / 2, y: (left.y + right.y) / 2 };
  return [
    side(a, 1),
    side(base, 1),
    left,
    tip,
    right,
    side(base, -1),
    side(a, -1),
  ];
}

function triangleDistance(p: Point, [a, b, c]: [Point, Point, Point]) {
  const side = (u: Point, v: Point) =>
    (v.x - u.x) * (p.y - u.y) - (v.y - u.y) * (p.x - u.x);
  const signs = [side(a, b), side(b, c), side(c, a)];
  if (signs.every(value => value >= 0) || signs.every(value => value <= 0))
    return 0;
  return Math.min(
    segmentDistance(p, a, b),
    segmentDistance(p, b, c),
    segmentDistance(p, c, a),
  );
}

export function paintedDistance(
  shape: PdfShape,
  p: Point,
  width: number,
  height: number,
  pt: number,
) {
  const stroke = Math.max(1, resolveShapeStyle(shape, "screen").width * pt);
  const shaft = Math.max(
    0,
    shapeDistance(shape, p, width, height) - stroke / 2,
  );
  if (shape.type !== "arrow") return shaft;
  const { a, b } = shapeCorners(shape, width, height);
  const head = arrowHead(
    a,
    b,
    stroke,
    shape.strokeWidth !== undefined,
    shape.headSize,
    shape.headHeight,
  );
  if (!head) return shaft;
  return Math.min(shaft, triangleDistance(p, head));
}

export function hitPdfShape(
  shapes: PdfShape[],
  page: number,
  x: number,
  y: number,
  width: number,
  height: number,
  reach = TOUCH_REACH,
): PdfShape | undefined {
  const p = { x: x * width, y: y * height };
  return shapes
    .toReversed()
    .find(
      shape =>
        shape.page === page && shapeDistance(shape, p, width, height) <= reach,
    );
}

export function movePdfShape(
  shape: PdfShape,
  dx: number,
  dy: number,
): PdfShape {
  dx = Math.max(
    -Math.min(shape.x0, shape.x1),
    Math.min(1 - Math.max(shape.x0, shape.x1), dx),
  );
  dy = Math.max(
    -Math.min(shape.y0, shape.y1),
    Math.min(1 - Math.max(shape.y0, shape.y1), dy),
  );
  return {
    ...shape,
    x0: shape.x0 + dx,
    x1: shape.x1 + dx,
    y0: shape.y0 + dy,
    y1: shape.y1 + dy,
  };
}

export interface ShapeHandle {
  x: "x0" | "x1";
  y: "y0" | "y1";
}

export type ShapePart = "move" | ShapeHandle;

export function shapeHandles(shape: Pick<PdfShape, "type">): ShapeHandle[] {
  if (isStroke(shape.type))
    return [
      { x: "x0", y: "y0" },
      { x: "x1", y: "y1" },
    ];
  return [
    { x: "x0", y: "y0" },
    { x: "x1", y: "y0" },
    { x: "x1", y: "y1" },
    { x: "x0", y: "y1" },
  ];
}

export function handlePoint(
  shape: Pick<PdfShape, "x0" | "y0" | "x1" | "y1">,
  handle: ShapeHandle,
): Point {
  return { x: shape[handle.x], y: shape[handle.y] };
}

function outwardOf(
  shape: PdfShape,
  handle: ShapeHandle,
  width: number,
  height: number,
) {
  const other: ShapeHandle = {
    x: handle.x === "x0" ? "x1" : "x0",
    y: handle.y === "y0" ? "y1" : "y0",
  };
  const here = handlePoint(shape, handle);
  const there = handlePoint(shape, other);
  const dx = (here.x - there.x) * width;
  const dy = (here.y - there.y) * height;
  if (isStroke(shape.type)) {
    const length = Math.hypot(dx, dy) || 1;
    return { x: dx / length, y: dy / length };
  }
  return { x: dx < 0 ? -1 : 1, y: dy < 0 ? -1 : 1 };
}

export function handleArea(
  shape: PdfShape,
  handle: ShapeHandle,
  width: number,
  height: number,
): Box {
  const here = handlePoint(shape, handle);
  const out = outwardOf(shape, handle, width, height);
  const reach = HANDLE_SIZE / 2 - HANDLE_INSET;
  return {
    left: here.x * width + out.x * reach - HANDLE_SIZE / 2,
    top: here.y * height + out.y * reach - HANDLE_SIZE / 2,
    width: HANDLE_SIZE,
    height: HANDLE_SIZE,
  };
}

export interface PdfShapeEdit {
  shape: PdfShape;
  x: number;
  y: number;
  part: ShapePart;
}

export function beginPdfShapeEdit(
  shape: PdfShape,
  part: ShapePart,
  x: number,
  y: number,
): PdfShapeEdit {
  return { shape: { ...shape }, x, y, part };
}

function clampUnit(value: number) {
  return Math.min(1, Math.max(0, value));
}

export function editPdfShape(
  edit: PdfShapeEdit,
  x: number,
  y: number,
): PdfShape {
  const dx = x - edit.x;
  const dy = y - edit.y;
  if (edit.part === "move") return movePdfShape(edit.shape, dx, dy);
  const { x: xKey, y: yKey } = edit.part;
  return {
    ...edit.shape,
    [xKey]: clampUnit(edit.shape[xKey] + dx),
    [yKey]: clampUnit(edit.shape[yKey] + dy),
  };
}

export function activePoint(edit: PdfShapeEdit, shape: PdfShape): Point | null {
  return edit.part === "move" ? null : handlePoint(shape, edit.part);
}
