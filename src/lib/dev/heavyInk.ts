// Deterministic hand-drawn-looking pen strokes for the heavy test library.
// Output is in PDF user space (points, origin bottom-left), in the shape pdf.js's ink editor
// serializes: `lines` uses the app's own points->curve rule (src/lib/pdf/inkEndPoint.ts).
import { Util } from "pdfjs-dist/legacy/build/pdf.mjs";
import { extendToLastPoint } from "$lib/pdf/inkEndPoint";

export type InkPlan = {
  seed: number;
  pages: number[];
  strokes: number;
  verify?: boolean;
};

type Page = { index: number; view: number[]; rotate: number };

export type InkAnnotation = {
  page: number;
  rotate: number;
  rect: number[];
  color: number[];
  opacity: number;
  thickness: number;
  lines: Float32Array[];
  points: number[][];
};

const PENS = [
  { color: [9, 9, 11], opacity: 1, thickness: 1 },
  { color: [9, 9, 11], opacity: 1, thickness: 2 },
  { color: [220, 38, 38], opacity: 1, thickness: 1.5 },
  { color: [37, 99, 235], opacity: 1, thickness: 1.5 },
  { color: [250, 204, 21], opacity: 0.35, thickness: 12 },
];

function random(seed: number) {
  let state = seed >>> 0 || 1;
  return () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let t = state;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

// Same interpolation as rebuildStroke in src/lib/pdf/inkEndPoint.ts.
function lineFor(points: number[]) {
  const line = [NaN, NaN, NaN, NaN, points[0], points[1]];
  if (points.length === 4) line.push(NaN, NaN, NaN, NaN, points[2], points[3]);
  for (let at = 4; at < points.length; at += 2) {
    const [ax, ay, bx, by, cx, cy] = points.slice(at - 4, at + 2);
    line.push(
      (ax + 5 * bx) / 6,
      (ay + 5 * by) / 6,
      (5 * bx + cx) / 6,
      (5 * by + cy) / 6,
      (bx + cx) / 2,
      (by + cy) / 2,
    );
  }
  extendToLastPoint({ line, points });
  return Float32Array.from(line);
}

function bounds(lines: Float32Array[], thickness: number) {
  const box = [Infinity, Infinity, -Infinity, -Infinity];
  for (const line of lines) {
    let x = line[4];
    let y = line[5];
    Util.pointBoundingBox(x, y, box);
    for (let at = 6; at < line.length; at += 6) {
      const [cx1, cy1, cx2, cy2, nx, ny] = line.subarray(at, at + 6);
      if (Number.isNaN(cx1)) Util.pointBoundingBox(nx, ny, box);
      else Util.bezierBoundingBox(x, y, cx1, cy1, cx2, cy2, nx, ny, box);
      x = nx;
      y = ny;
    }
  }
  const radius = thickness / 2 || 0.5;
  return [box[0] - radius, box[1] - radius, box[2] + radius, box[3] + radius];
}

function stroke(rand: () => number, page: Page, highlighter: boolean) {
  const [x0, y0, x1, y1] = page.view;
  const width = x1 - x0;
  const height = y1 - y0;
  const jitter = (amount: number) => (rand() - 0.5) * amount;
  const points: number[] = [];
  const shape = highlighter ? 0 : Math.floor(rand() * 5);
  const cx = x0 + width * (0.1 + 0.8 * rand());
  const cy = y0 + height * (0.08 + 0.84 * rand());
  if (shape === 0 || shape === 1) {
    // underline or highlighter sweep
    const length = width * (0.15 + 0.45 * rand());
    const start = Math.max(x0 + 20, Math.min(cx, x1 - length - 20));
    for (let x = 0; x <= length; x += 3 + rand() * 2)
      points.push(start + x, cy + Math.sin(x / 37) * 1.2 + jitter(1));
  } else if (shape === 2) {
    // loose ellipse around a passage
    const rx = 20 + rand() * width * 0.2;
    const ry = 8 + rand() * 30;
    const turns = 1.05 + rand() * 0.2;
    const steps = 36 + Math.floor(rand() * 20);
    for (let i = 0; i <= steps; i++) {
      const angle = (i / steps) * turns * Math.PI * 2;
      points.push(
        cx + Math.cos(angle) * (rx + jitter(3)),
        cy + Math.sin(angle) * (ry + jitter(2)),
      );
    }
  } else if (shape === 3) {
    // cursive margin note: a row of loops
    const letters = 6 + Math.floor(rand() * 16);
    const left = rand() < 0.5 ? x0 + 8 : x1 - 8 - letters * 7;
    for (let i = 0; i < letters * 6; i++) {
      const t = i / 6;
      points.push(
        left + t * 7 + Math.cos(t * Math.PI * 2) * 3 + jitter(0.6),
        cy +
          Math.sin(t * Math.PI * 2) * (4 + (i % 13 === 0 ? 5 : 0)) +
          jitter(0.6),
      );
    }
  } else {
    // arrow or tick
    const dx = 30 + rand() * 80;
    const dy = jitter(60);
    for (let i = 0; i <= 12; i++)
      points.push(
        cx + (dx * i) / 12 + jitter(0.8),
        cy + (dy * i) / 12 + jitter(0.8),
      );
    points.push(
      cx + dx - 8,
      cy + dy + 6,
      cx + dx,
      cy + dy,
      cx + dx - 8,
      cy + dy - 6,
    );
  }
  return points.map((value, i) =>
    i % 2 === 0
      ? Math.min(x1 - 2, Math.max(x0 + 2, value))
      : Math.min(y1 - 2, Math.max(y0 + 2, value)),
  );
}

export function inkStrokes(plan: InkPlan, pages: Page[]): InkAnnotation[] {
  const rand = random(plan.seed);
  const out: InkAnnotation[] = [];
  if (!pages.length) return out;
  let left = plan.strokes;
  let turn = 0;
  while (left > 0) {
    const page = pages[turn++ % pages.length];
    const pen = PENS[Math.floor(rand() * PENS.length)];
    const highlighter = pen.thickness > 5;
    // A pen session groups a few strokes into one ink annotation, as the editor does.
    const group = Math.min(left, 1 + Math.floor(rand() * 4));
    const points = Array.from({ length: group }, () =>
      stroke(rand, page, highlighter),
    );
    const lines = points.map(lineFor);
    out.push({
      page: page.index,
      rotate: page.rotate,
      rect: bounds(lines, pen.thickness),
      color: pen.color,
      opacity: pen.opacity,
      thickness: pen.thickness,
      lines,
      points,
    });
    left -= group;
  }
  return out;
}
