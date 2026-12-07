import type { LotusTier } from "../../utils/counterDays";

export interface TierCounts {
  crimson: number;
  ember: number;
  lotus: number;
}

export type MergeKind = "merge" | "split" | null;

export function tierCount(counts: TierCounts, tier: LotusTier): number {
  return tier === 3 ? counts.crimson : tier === 2 ? counts.ember : counts.lotus;
}

export function mergeKind(before: TierCounts, after: TierCounts): MergeKind {
  const change = (tier: LotusTier) =>
    tierCount(after, tier) - tierCount(before, tier);
  const gathered = ([3, 2] as const).find(tier => change(tier) > 0);
  if (
    gathered &&
    ([2, 1] as const).some(tier => tier < gathered && change(tier) < 0)
  ) {
    return "merge";
  }
  const scattered = ([3, 2] as const).find(tier => change(tier) < 0);
  if (
    scattered &&
    ([2, 1] as const).some(tier => tier < scattered && change(tier) > 0)
  ) {
    return "split";
  }
  return null;
}

export interface Hsl {
  h: number;
  s: number;
  l: number;
}

export interface TierPalette {
  stroke: Hsl;
  fill: Hsl;
  halo: Hsl;
  core: Hsl;
}

export const EMBER_HUE = 15;
export const CRIMSON_HUE = 355;
export const PURPLE_BAND = { from: 258, to: 342 } as const;

export const EMBER_PALETTE: TierPalette = {
  stroke: { h: EMBER_HUE, s: 100, l: 58 },
  fill: { h: EMBER_HUE, s: 94, l: 50 },
  halo: { h: EMBER_HUE, s: 96, l: 52 },
  core: { h: EMBER_HUE + 1, s: 100, l: 62 },
};

export const CRIMSON_PALETTE: TierPalette = {
  stroke: { h: CRIMSON_HUE, s: 88, l: 50 },
  fill: { h: CRIMSON_HUE, s: 84, l: 38 },
  halo: { h: CRIMSON_HUE, s: 90, l: 44 },
  core: { h: CRIMSON_HUE + 1, s: 94, l: 54 },
};

export function hslToRgb({ h, s, l }: Hsl): [number, number, number] {
  const saturation = s / 100;
  const lightness = l / 100;
  const chroma = (1 - Math.abs(2 * lightness - 1)) * saturation;
  const sector = (((h % 360) + 360) % 360) / 60;
  const second = chroma * (1 - Math.abs((sector % 2) - 1));
  const offset = lightness - chroma / 2;
  const [r, g, b] =
    sector < 1
      ? [chroma, second, 0]
      : sector < 2
        ? [second, chroma, 0]
        : sector < 3
          ? [0, chroma, second]
          : sector < 4
            ? [0, second, chroma]
            : sector < 5
              ? [second, 0, chroma]
              : [chroma, 0, second];
  return [
    Math.round((r + offset) * 255),
    Math.round((g + offset) * 255),
    Math.round((b + offset) * 255),
  ];
}

export function hslToHex(color: Hsl): string {
  return `#${hslToRgb(color)
    .map(channel => channel.toString(16).padStart(2, "0"))
    .join("")}`;
}

export function hueOfHex(hex: string): number {
  const value = Number.parseInt(hex.slice(1), 16);
  const r = ((value >> 16) & 255) / 255;
  const g = ((value >> 8) & 255) / 255;
  const b = (value & 255) / 255;
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const delta = max - min;
  if (delta === 0) return 0;
  const sector =
    max === r
      ? ((g - b) / delta) % 6
      : max === g
        ? (b - r) / delta + 2
        : (r - g) / delta + 4;
  return (sector * 60 + 360) % 360;
}

export function tierPaletteCss(palette: TierPalette): string {
  return [
    `--tier-stroke: ${hslToHex(palette.stroke)}`,
    `--tier-fill: ${hslToHex(palette.fill)}`,
    `--tier-halo: ${hslToHex(palette.halo)}`,
    `--tier-core: ${hslToHex(palette.core)}`,
  ].join("; ");
}
