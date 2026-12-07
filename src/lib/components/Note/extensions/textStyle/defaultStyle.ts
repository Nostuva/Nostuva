import { fontById } from "./fonts";
import { CUSTOM_SIZE_PX } from "./sizes";

export interface DefaultStyle {
  fontFamily?: string;
  fontSize?: number;
  lineHeight?: number;
  paragraphSpacing?: number;
  lineWidth?: number;
}

export type DefaultStyleKey = keyof DefaultStyle;

export type DefaultStylePatch = {
  [Key in DefaultStyleKey]?: DefaultStyle[Key] | null;
};

export const DEFAULT_STYLE_KEYS: readonly DefaultStyleKey[] = [
  "fontFamily",
  "fontSize",
  "lineHeight",
  "paragraphSpacing",
  "lineWidth",
];

export const TODAYS_LOOK = {
  fontFamily: undefined,
  fontSize: undefined,
  lineHeight: 1.75,
  paragraphSpacing: 0.15,
  lineWidth: undefined,
} as const satisfies Record<DefaultStyleKey, unknown>;

export const FULL_LINE_WIDTH = 0;

export const NOTE_PAGE_LINE_WIDTH = 88;

export const STYLE_LIMITS = {
  fontSize: CUSTOM_SIZE_PX,
  lineHeight: { min: 1, max: 3 },
  paragraphSpacing: { min: 0, max: 4 },
  lineWidth: { min: 30, max: 200 },
} as const;

const CARD_LIMITS = {
  lineHeight: { min: 1.3, max: 1.6 },
  paragraphSpacing: { min: 0.1, max: 0.6 },
} as const;

function boundedNumber(
  value: unknown,
  limits: { min: number; max: number },
): number | undefined {
  if (typeof value !== "number" || !Number.isFinite(value)) return undefined;
  if (value < limits.min || value > limits.max) return undefined;
  return value;
}

export function sanitizeDefaultStyle(raw: unknown): DefaultStyle {
  if (!raw || typeof raw !== "object") return {};
  const source = raw as Record<string, unknown>;
  const style: DefaultStyle = {};
  if (typeof source.fontFamily === "string" && fontById(source.fontFamily)) {
    style.fontFamily = source.fontFamily;
  }
  const fontSize = boundedNumber(source.fontSize, STYLE_LIMITS.fontSize);
  if (fontSize !== undefined) style.fontSize = fontSize;
  const lineHeight = boundedNumber(source.lineHeight, STYLE_LIMITS.lineHeight);
  if (lineHeight !== undefined) style.lineHeight = lineHeight;
  const paragraphSpacing = boundedNumber(
    source.paragraphSpacing,
    STYLE_LIMITS.paragraphSpacing,
  );
  if (paragraphSpacing !== undefined) style.paragraphSpacing = paragraphSpacing;
  const lineWidth =
    source.lineWidth === FULL_LINE_WIDTH
      ? FULL_LINE_WIDTH
      : boundedNumber(source.lineWidth, STYLE_LIMITS.lineWidth);
  if (lineWidth !== undefined) style.lineWidth = lineWidth;
  return style;
}

export function mergeDefaultStyle(
  base: DefaultStyle,
  patch: DefaultStylePatch,
): DefaultStyle {
  const merged: Record<string, unknown> = { ...base };
  for (const key of DEFAULT_STYLE_KEYS) {
    if (!(key in patch)) continue;
    const value = patch[key];
    if (value === null || value === undefined) delete merged[key];
    else merged[key] = value;
  }
  return sanitizeDefaultStyle(merged);
}

export function isEmptyDefaultStyle(style: DefaultStyle): boolean {
  return DEFAULT_STYLE_KEYS.every(key => style[key] === undefined);
}

export function sameDefaultStyle(a: DefaultStyle, b: DefaultStyle): boolean {
  return DEFAULT_STYLE_KEYS.every(key => a[key] === b[key]);
}

export interface PropertyLayers<Key extends DefaultStyleKey> {
  override?: DefaultStyle[Key] | null;
  note?: DefaultStyle;
  global?: DefaultStyle;
  key: Key;
}

export function resolveProperty<Key extends DefaultStyleKey>({
  key,
  override,
  note,
  global,
}: PropertyLayers<Key>): DefaultStyle[Key] {
  return (override ??
    note?.[key] ??
    global?.[key] ??
    TODAYS_LOOK[key]) as DefaultStyle[Key];
}

export function resolveDefaultStyle(
  note: DefaultStyle,
  global: DefaultStyle,
): DefaultStyle {
  const resolved: Record<string, unknown> = {};
  for (const key of DEFAULT_STYLE_KEYS) {
    const value = note[key] ?? global[key];
    if (value !== undefined) resolved[key] = value;
  }
  return resolved as DefaultStyle;
}

export function withLineWidthDefault(
  style: DefaultStyle,
  fallback: number | undefined,
): DefaultStyle {
  if (style.lineWidth !== undefined || fallback === undefined) return style;
  return { ...style, lineWidth: fallback };
}

export function defaultStyleVars(style: DefaultStyle): Record<string, string> {
  const vars: Record<string, string> = {};
  const font = fontById(style.fontFamily);
  if (font) vars["--ns-font-family"] = font.stack;
  if (style.fontSize !== undefined) {
    vars["--ns-font-size"] = `${style.fontSize}px`;
  }
  if (style.lineHeight !== undefined) {
    vars["--ns-line-height"] = String(style.lineHeight);
  }
  if (style.paragraphSpacing !== undefined) {
    vars["--ns-paragraph-spacing"] = `${style.paragraphSpacing}em`;
  }
  if (style.lineWidth !== undefined) {
    vars["--ns-line-width"] =
      style.lineWidth === FULL_LINE_WIDTH ? "none" : `${style.lineWidth}ch`;
  }
  return vars;
}

function cssText(vars: Record<string, string>): string {
  return Object.entries(vars)
    .map(([name, value]) => `${name}: ${value}`)
    .join("; ");
}

export function defaultStyleCss(style: DefaultStyle): string {
  return cssText(defaultStyleVars(style));
}

function clamp(value: number, limits: { min: number; max: number }): number {
  return Math.min(limits.max, Math.max(limits.min, value));
}

export function cardStyleCss(style: DefaultStyle): string {
  const vars: Record<string, string> = {};
  const font = fontById(style.fontFamily);
  if (font) vars["--ns-font-family"] = font.stack;
  if (style.lineHeight !== undefined) {
    vars["--ns-card-line-height"] = String(
      clamp(style.lineHeight, CARD_LIMITS.lineHeight),
    );
  }
  if (style.paragraphSpacing !== undefined) {
    vars["--ns-card-paragraph-spacing"] = `${clamp(
      style.paragraphSpacing,
      CARD_LIMITS.paragraphSpacing,
    )}em`;
  }
  return cssText(vars);
}

interface DocumentJson {
  type?: string;
  attrs?: Record<string, unknown> | null;
}

export function noteDefaultStyleOf(
  content: string | DocumentJson | null | undefined,
): DefaultStyle {
  let document: DocumentJson | null | undefined;
  if (typeof content === "string") {
    try {
      document = JSON.parse(content) as DocumentJson;
    } catch {
      return {};
    }
  } else {
    document = content;
  }
  if (!document || document.type !== "doc") return {};
  return sanitizeDefaultStyle(document.attrs);
}
