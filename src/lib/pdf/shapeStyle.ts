import type { PdfShape } from "./annotations";

export type ShapeKind = PdfShape["type"];

export interface ShapeStyle {
  stroke: string;
  width: number;
  fill: string | null;
  opacity: number;
  headWidth: number;
  headHeight: number;
}

export interface ResolvedShapeStyle {
  fill: string | null;
  fillOpacity: number;
  stroke: string;
  strokeOpacity: number;
  width: number;
  border: boolean;
}

export const SHAPE_DEFAULT_WIDTH: Record<ShapeKind, number> = {
  rect: 1,
  ellipse: 1,
  arrow: 2,
  line: 2,
};

export const STROKE_MIN_OPACITY = 0.1;
export const FILL_TINT_OPACITY = 0.4;

export function isStroke(kind: ShapeKind) {
  return kind === "arrow" || kind === "line";
}

export function styleOfShape(shape: PdfShape): ShapeStyle {
  return {
    stroke: shape.strokeColor ?? shape.color,
    width: shape.strokeWidth ?? SHAPE_DEFAULT_WIDTH[shape.type],
    fill: isStroke(shape.type) || shape.filled === false ? null : shape.color,
    opacity: shape.opacity,
    headWidth: shape.headSize ?? 1,
    headHeight: shape.headHeight ?? shape.headSize ?? 1,
  };
}

export function shapeStyleFields(
  kind: ShapeKind,
  style: ShapeStyle,
  unfilledColor: string,
): Pick<
  PdfShape,
  | "color"
  | "strokeColor"
  | "strokeWidth"
  | "filled"
  | "opacity"
  | "headSize"
  | "headHeight"
> {
  const stroke = isStroke(kind);
  return {
    color: stroke ? style.stroke : (style.fill ?? unfilledColor),
    strokeColor: style.stroke,
    strokeWidth: style.width,
    ...(stroke ? {} : { filled: style.fill !== null }),
    ...(kind === "arrow"
      ? { headSize: style.headWidth, headHeight: style.headHeight }
      : {}),
    opacity: stroke
      ? Math.max(STROKE_MIN_OPACITY, style.opacity)
      : style.opacity,
  };
}

export function newShapeStyleFields(kind: ShapeKind, style: ShapeStyle) {
  return shapeStyleFields(kind, style, style.stroke);
}

export function withFillTint(
  current: ShapeStyle,
  patch: Partial<ShapeStyle>,
): Partial<ShapeStyle> {
  const turnsOnFill = patch.fill && !current.fill;
  const explicit = "opacity" in patch;
  return turnsOnFill && !explicit && current.opacity === 1
    ? { ...patch, opacity: FILL_TINT_OPACITY }
    : patch;
}

export function patchShapeStyle(
  shape: PdfShape,
  patch: Partial<ShapeStyle>,
): PdfShape {
  const current = styleOfShape(shape);
  const next = { ...current, ...withFillTint(current, patch) };
  return { ...shape, ...shapeStyleFields(shape.type, next, shape.color) };
}

export function resolveShapeStyle(
  shape: PdfShape,
  target: "screen" | "export",
): ResolvedShapeStyle {
  const stroke = shape.strokeColor ?? shape.color;
  if (isStroke(shape.type)) {
    return {
      fill: null,
      fillOpacity: 0,
      stroke,
      strokeOpacity: shape.opacity,
      width: shape.strokeWidth ?? SHAPE_DEFAULT_WIDTH[shape.type],
      border: true,
    };
  }
  const fill = shape.filled === false ? null : shape.color;
  const outlineOnly = fill === null;
  const unstyledExport = target === "export" && shape.strokeColor === undefined;
  return {
    fill,
    fillOpacity: shape.opacity,
    stroke,
    strokeOpacity: outlineOnly || unstyledExport ? shape.opacity : 1,
    width: shape.strokeWidth ?? SHAPE_DEFAULT_WIDTH[shape.type],
    border: !(unstyledExport && shape.type === "ellipse"),
  };
}
