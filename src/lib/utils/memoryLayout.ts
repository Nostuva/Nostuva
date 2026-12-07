export type MemoryLayout = "compact" | "normal" | "wide";
export type CardVariant = "standard" | "compact";

export const DEFAULT_MEMORY_LAYOUT: MemoryLayout = "normal";

export const MEMORY_LAYOUTS: ReadonlyArray<{
  id: MemoryLayout;
  label: string;
}> = [
  { id: "compact", label: "Compact" },
  { id: "normal", label: "Normal" },
  { id: "wide", label: "Wide" },
];

export const STANDARD_MIN_COLUMN_WIDTH = 280;

export const COMPOSER_FULL_ROW_MAX_COLUMNS = 2;

export function parseMemoryLayout(value: unknown): MemoryLayout {
  return MEMORY_LAYOUTS.some(layout => layout.id === value)
    ? (value as MemoryLayout)
    : DEFAULT_MEMORY_LAYOUT;
}

export function cardVariantFor(columnWidth: number): CardVariant {
  return Math.round(columnWidth) >= STANDARD_MIN_COLUMN_WIDTH
    ? "standard"
    : "compact";
}

export function readColumnTracks(template: string): {
  columns: number;
  width: number;
} {
  const widths = template
    .split(/\s+/)
    .map(Number.parseFloat)
    .filter(width => Number.isFinite(width));
  return { columns: widths.length, width: widths[0] ?? 0 };
}

export function composerSpansFullRow(columns: number): boolean {
  return columns <= COMPOSER_FULL_ROW_MAX_COLUMNS;
}
