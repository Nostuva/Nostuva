export interface PixelRect {
  left: number;
  top: number;
  width: number;
  height: number;
}

const FIGURE_HEIGHT = 0.7;
const FIGURE_ADVANCE = 0.55;

export function labelLines(label: string): string[] {
  return label.split(" ").filter(Boolean);
}

export function digitSize(text: string, width: number, height: number): number {
  const byHeight = height / FIGURE_HEIGHT;
  const byWidth = width / (Math.max(1, text.length) * FIGURE_ADVANCE);
  return Math.min(byHeight, byWidth);
}
