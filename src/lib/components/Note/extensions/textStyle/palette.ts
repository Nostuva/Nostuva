import {
  blend,
  contrastRatio,
  hexToRgb,
  normalizeHex,
  parseColour,
  rgbToHex,
  type Rgb,
} from "./colorMath";

export type TokenReader = (name: string) => string;

export type PaletteGroup = "ink" | "signal" | "hue";

export interface PaletteColour {
  id: string;
  label: string;
  group: PaletteGroup;
  hex: string;
}

export const GROUND_TOKEN = "--nk-base";
export const SURFACE_TOKEN = "--nk-surface";

export const INK_TONES = [
  { id: "ink", label: "Ink", alpha: 0.9 },
  { id: "ink-soft", label: "Soft", alpha: 0.62 },
  { id: "ink-muted", label: "Muted", alpha: 0.5 },
] as const;

export const HUES = [
  { id: "sea", name: "Sea", hex: "#5fb3b3" },
  { id: "sky", name: "Sky", hex: "#6f9fe0" },
  { id: "moss", name: "Moss", hex: "#8fbf7a" },
  { id: "sand", name: "Sand", hex: "#cdb98c" },
  { id: "clay", name: "Clay", hex: "#e08f6a" },
  { id: "rose", name: "Rose", hex: "#e0788a" },
  { id: "stone", name: "Stone", hex: "#9aa3ad" },
] as const;

export const SIGNAL_TOKENS = [
  { id: "cyan", label: "Cyan", token: "--nk-cyan" },
  { id: "amber", label: "Amber", token: "--nk-amber" },
] as const;

export const TEXT_PRESET_IDS = [
  "ink-muted",
  "cyan",
  "moss",
  "amber",
  "rose",
] as const;

export const HIGHLIGHT_PRESET_IDS = ["cyan", "moss", "amber", "rose"] as const;

export const HIGHLIGHT_ALPHA = 0.3;

export const BASE_TEXT_ALPHA = INK_TONES[0].alpha;

const WHITE: Rgb = [255, 255, 255];

export function readCssToken(name: string): string {
  return getComputedStyle(document.documentElement)
    .getPropertyValue(name)
    .trim();
}

function tokenRgb(read: TokenReader, token: string): Rgb {
  const parsed = parseColour(read(token));
  if (!parsed) throw new Error(`Design token ${token} is not a colour`);
  return parsed.rgb;
}

export function groundRgb(read: TokenReader): Rgb {
  return tokenRgb(read, GROUND_TOKEN);
}

export function surfaceRgb(read: TokenReader): Rgb {
  const surface = parseColour(read(SURFACE_TOKEN));
  if (!surface)
    throw new Error(`Design token ${SURFACE_TOKEN} is not a colour`);
  return blend(surface.rgb, surface.alpha, groundRgb(read));
}

export function resolvePalette(read: TokenReader): PaletteColour[] {
  const ground = groundRgb(read);
  return [
    ...INK_TONES.map(tone => ({
      id: tone.id,
      label: tone.label,
      group: "ink" as const,
      hex: rgbToHex(blend(WHITE, tone.alpha, ground)),
    })),
    ...SIGNAL_TOKENS.map(signal => ({
      id: signal.id,
      label: signal.label,
      group: "signal" as const,
      hex: rgbToHex(tokenRgb(read, signal.token)),
    })),
    ...HUES.map(colour => ({
      id: colour.id,
      label: colour.name,
      group: "hue" as const,
      hex: normalizeHex(colour.hex)!,
    })),
  ];
}

let tokenReader: TokenReader = readCssToken;
let runtimePalette: PaletteColour[] | null = null;

export function useTokenReader(read: TokenReader): void {
  tokenReader = read;
  runtimePalette = null;
}

export function palette(): PaletteColour[] {
  runtimePalette ??= resolvePalette(tokenReader);
  return runtimePalette;
}

export function presetColours(
  ids: readonly string[],
  colours: readonly PaletteColour[] = palette(),
): PaletteColour[] {
  return ids.flatMap(id => colours.filter(colour => colour.id === id));
}

export function paletteEntryFor(
  hex: string | null | undefined,
  colours: readonly PaletteColour[] = palette(),
): PaletteColour | null {
  const normalized = hex ? normalizeHex(hex) : null;
  return colours.find(colour => colour.hex === normalized) ?? null;
}

export function highlightFill(hex: string): string | null {
  const rgb = hexToRgb(hex);
  if (!rgb) return null;
  return `rgb(${rgb[0]} ${rgb[1]} ${rgb[2]} / ${HIGHLIGHT_ALPHA})`;
}

export function baseTextOnHighlight(
  highlightHex: string,
  ground: Rgb,
): { text: Rgb; fill: Rgb } {
  const hue = hexToRgb(highlightHex);
  if (!hue) throw new Error(`${highlightHex} is not a hex colour`);
  const fill = blend(hue, HIGHLIGHT_ALPHA, ground);
  return { fill, text: blend(WHITE, BASE_TEXT_ALPHA, fill) };
}

export function highlightContrast(highlightHex: string, ground: Rgb): number {
  const { text, fill } = baseTextOnHighlight(highlightHex, ground);
  return contrastRatio(text, fill);
}

export function paletteHighlightContrast(
  read: TokenReader = readCssToken,
): { id: string; ground: number; surface: number }[] {
  const ground = groundRgb(read);
  const surface = surfaceRgb(read);
  return resolvePalette(read).map(colour => ({
    id: colour.id,
    ground: highlightContrast(colour.hex, ground),
    surface: highlightContrast(colour.hex, surface),
  }));
}

export function isHexColour(input: string): boolean {
  return normalizeHex(input) !== null;
}
