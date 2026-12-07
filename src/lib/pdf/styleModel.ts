import { normalizeHex } from "../utils/hexColor";
import {
  SHAPE_DEFAULT_WIDTH,
  STROKE_MIN_OPACITY,
  type ShapeKind,
  type ShapeStyle,
} from "./shapeStyle";

export type EditorTool = "text" | "pen" | "highlight";
export type ShapeGroup = "box" | "stroke";
export type StyleTool = EditorTool | ShapeGroup;

export function shapeGroup(kind: ShapeKind): ShapeGroup {
  return kind === "arrow" || kind === "line" ? "stroke" : "box";
}

export interface TextStyle {
  size: number;
  color: string;
}

export interface PenStyle {
  thickness: number;
  color: string;
  opacity: number;
}

export interface HighlightStyle {
  color: string;
}

export interface StyleOf {
  text: TextStyle;
  pen: PenStyle;
  highlight: HighlightStyle;
  box: ShapeStyle;
  stroke: ShapeStyle;
}

export type PdfStyles = { [K in StyleTool]: StyleOf[K] };

export const STYLE_LIMITS = {
  textSize: { min: 6, max: 144 },
  penThickness: { min: 1, max: 40 },
  shapeWidth: { min: 0.5, max: 24 },
  arrowHead: { min: 0.5, max: 4 },
  boxOpacity: { min: 0.05, max: 1 },
  strokeOpacity: { min: STROKE_MIN_OPACITY, max: 1 },
} as const;

export const COLOUR_PRESETS = [
  { id: "amber", label: "Amber", hex: "#f0a64e" },
  { id: "ink", label: "Black", hex: "#09090b" },
  { id: "cyan", label: "Cyan", hex: "#7fd0f0" },
  { id: "moss", label: "Moss", hex: "#8fbf7a" },
  { id: "rose", label: "Rose", hex: "#e0788a" },
] as const;

export const HIGHLIGHT_PRESETS = [
  { id: "yellow", label: "Yellow", hex: "#fff066" },
  { id: "amber", label: "Amber", hex: "#f0a64e" },
  { id: "cyan", label: "Cyan", hex: "#7fd0f0" },
  { id: "moss", label: "Moss", hex: "#8fbf7a" },
  { id: "rose", label: "Rose", hex: "#e0788a" },
] as const;

const AMBER = "#f0a64e";
const INK = "#09090b";

function shapeDefault(group: ShapeGroup): ShapeStyle {
  return {
    stroke: AMBER,
    width: SHAPE_DEFAULT_WIDTH[group === "box" ? "rect" : "line"],
    fill: null,
    opacity: 1,
    headWidth: 1,
    headHeight: 1,
  };
}

export function defaultStyles(): PdfStyles {
  return {
    text: { size: 10, color: INK },
    pen: { thickness: 1, color: INK, opacity: 1 },
    highlight: { color: HIGHLIGHT_PRESETS[0].hex },
    box: shapeDefault("box"),
    stroke: shapeDefault("stroke"),
  };
}

export function opacityLimits(tool: StyleTool) {
  return tool === "stroke"
    ? STYLE_LIMITS.strokeOpacity
    : STYLE_LIMITS.boxOpacity;
}

function bounded(
  value: unknown,
  limits: { min: number; max: number },
  fallback: number,
): number {
  if (typeof value !== "number" || !Number.isFinite(value)) return fallback;
  return Math.min(limits.max, Math.max(limits.min, value));
}

function colour(value: unknown, fallback: string): string {
  return typeof value === "string"
    ? (normalizeHex(value) ?? fallback)
    : fallback;
}

function plain(value: unknown): Record<string, unknown> {
  return value && typeof value === "object"
    ? (value as Record<string, unknown>)
    : {};
}

export function sanitizeStyle<K extends StyleTool>(
  tool: K,
  raw: unknown,
  fallback: StyleOf[K],
): StyleOf[K] {
  const value = plain(raw);
  if (tool === "text") {
    const base = fallback as TextStyle;
    return {
      size: bounded(value.size, STYLE_LIMITS.textSize, base.size),
      color: colour(value.color, base.color),
    } as StyleOf[K];
  }
  if (tool === "pen") {
    const base = fallback as PenStyle;
    return {
      thickness: bounded(
        value.thickness,
        STYLE_LIMITS.penThickness,
        base.thickness,
      ),
      color: colour(value.color, base.color),
      opacity: bounded(value.opacity, STYLE_LIMITS.boxOpacity, base.opacity),
    } as StyleOf[K];
  }
  if (tool === "highlight") {
    return {
      color: colour(value.color, (fallback as HighlightStyle).color),
    } as StyleOf[K];
  }
  const base = fallback as ShapeStyle;
  return {
    stroke: colour(value.stroke, base.stroke),
    width: bounded(value.width, STYLE_LIMITS.shapeWidth, base.width),
    fill:
      value.fill === null
        ? null
        : typeof value.fill === "string"
          ? colour(value.fill, base.fill ?? AMBER)
          : base.fill,
    opacity: bounded(value.opacity, opacityLimits(tool), base.opacity),
    headWidth: bounded(
      value.headWidth ?? value.head,
      STYLE_LIMITS.arrowHead,
      base.headWidth,
    ),
    headHeight: bounded(
      value.headHeight ?? value.head,
      STYLE_LIMITS.arrowHead,
      base.headHeight,
    ),
  } as StyleOf[K];
}

export function sanitizeStyles(raw: unknown): PdfStyles {
  const stored = plain(raw);
  const defaults = defaultStyles();
  const result = {} as Record<StyleTool, unknown>;
  for (const tool of Object.keys(defaults) as StyleTool[]) {
    result[tool] = sanitizeStyle(tool, stored[tool], defaults[tool] as never);
  }
  return result as PdfStyles;
}

export function mergeStyle<K extends StyleTool>(
  tool: K,
  current: StyleOf[K],
  patch: Partial<StyleOf[K]>,
): StyleOf[K] {
  return sanitizeStyle(tool, { ...current, ...patch }, current);
}
