export type Pt = readonly [number, number];

export interface Contour {
  points: Pt[];
}

export type ShapeKind =
  | "photo"
  | "landscape"
  | "note"
  | "voice"
  | "countdown"
  | "link"
  | "todo"
  | "file"
  | "video"
  | "streak";

export interface ShapeDefinition {
  kind: ShapeKind;
  aspect: number;
  contours: Contour[];
}

export const SHAPE_DECK: readonly ShapeKind[] = [
  "photo",
  "photo",
  "landscape",
  "note",
  "note",
  "voice",
  "countdown",
  "countdown",
  "link",
  "todo",
  "file",
  "video",
  "streak",
  "note",
];

const CORNER_STEPS = 6;
const FRAME_RADIUS = 0.055;

function trace(points: Pt[]): Contour {
  return { points };
}

function line(x0: number, y0: number, x1: number, y1: number): Contour {
  return trace([
    [x0, y0],
    [x1, y1],
  ]);
}

function arcPoints(
  cx: number,
  cy: number,
  radius: number,
  from: number,
  to: number,
  steps: number,
): Pt[] {
  const points: Pt[] = [];
  for (let step = 0; step <= steps; step++) {
    const angle = from + ((to - from) * step) / steps;
    points.push([cx + Math.cos(angle) * radius, cy + Math.sin(angle) * radius]);
  }
  return points;
}

function arc(
  cx: number,
  cy: number,
  radius: number,
  from: number,
  to: number,
): Contour {
  const steps = Math.max(6, Math.ceil((Math.abs(to - from) * 18) / Math.PI));
  return trace(arcPoints(cx, cy, radius, from, to, steps));
}

function circle(cx: number, cy: number, radius: number): Contour {
  return arc(cx, cy, radius, -Math.PI / 2, Math.PI * 1.5);
}

function roundedRect(
  x: number,
  y: number,
  width: number,
  height: number,
  corner: number,
): Contour {
  const radius = Math.min(corner, width / 2, height / 2);
  const points: Pt[] = [
    ...arcPoints(
      x + width - radius,
      y + radius,
      radius,
      -Math.PI / 2,
      0,
      CORNER_STEPS,
    ),
    ...arcPoints(
      x + width - radius,
      y + height - radius,
      radius,
      0,
      Math.PI / 2,
      CORNER_STEPS,
    ),
    ...arcPoints(
      x + radius,
      y + height - radius,
      radius,
      Math.PI / 2,
      Math.PI,
      CORNER_STEPS,
    ),
    ...arcPoints(
      x + radius,
      y + radius,
      radius,
      Math.PI,
      Math.PI * 1.5,
      CORNER_STEPS,
    ),
  ];
  points.push(points[0]);
  return trace(points);
}

function frame(aspect: number): Contour {
  return roundedRect(0, 0, aspect, 1, FRAME_RADIUS);
}

function textLines(
  x: number,
  top: number,
  gap: number,
  lengths: readonly number[],
): Contour[] {
  return lengths.map((length, row) =>
    line(x, top + gap * row, x + length, top + gap * row),
  );
}

function photo(aspect: number, kind: ShapeKind): ShapeDefinition {
  const left = 0.07 * aspect;
  const right = 0.93 * aspect;
  return {
    kind,
    aspect,
    contours: [
      frame(aspect),
      circle(aspect * 0.72, 0.27, 0.07),
      trace([
        [left, 0.84],
        [aspect * 0.3, 0.52],
        [aspect * 0.46, 0.7],
        [aspect * 0.64, 0.43],
        [right, 0.84],
      ]),
      line(left, 0.84, right, 0.84),
    ],
  };
}

function note(): ShapeDefinition {
  const aspect = 0.86;
  const left = 0.11 * aspect;
  return {
    kind: "note",
    aspect,
    contours: [
      frame(aspect),
      line(left, 0.16, aspect * 0.58, 0.16),
      line(left, 0.185, aspect * 0.58, 0.185),
      ...textLines(left, 0.32, 0.1, [
        aspect * 0.78,
        aspect * 0.72,
        aspect * 0.78,
        aspect * 0.66,
        aspect * 0.4,
      ]),
      roundedRect(left, 0.86, aspect * 0.22, 0.06, 0.03),
    ],
  };
}

function voice(): ShapeDefinition {
  const aspect = 2.5;
  const bars: Contour[] = [];
  const barCount = 22;
  for (let index = 0; index < barCount; index++) {
    const height =
      0.1 + 0.5 * Math.abs(Math.sin(index * 0.72) * Math.cos(index * 0.29));
    const x = 1.0 + (index * (aspect - 1.2)) / (barCount - 1);
    bars.push(line(x, 0.5 - height / 2, x, 0.5 + height / 2));
  }
  return {
    kind: "voice",
    aspect,
    contours: [
      roundedRect(0, 0, aspect, 1, 0.5),
      circle(0.52, 0.5, 0.26),
      trace([
        [0.45, 0.38],
        [0.45, 0.62],
        [0.62, 0.5],
        [0.45, 0.38],
      ]),
      ...bars,
    ],
  };
}

function countdown(): ShapeDefinition {
  const aspect = 0.92;
  return {
    kind: "countdown",
    aspect,
    contours: [
      frame(aspect),
      line(aspect * 0.12, 0.12, aspect * 0.4, 0.12),
      circle(aspect / 2, 0.47, 0.27),
      arc(aspect / 2, 0.47, 0.2, -Math.PI / 2, Math.PI * 0.82),
      line(aspect / 2, 0.47, aspect / 2, 0.33),
      line(aspect * 0.12, 0.86, aspect * 0.88, 0.86),
      circle(aspect * 0.62, 0.86, 0.022),
    ],
  };
}

function link(): ShapeDefinition {
  const aspect = 1.2;
  const left = 0.08 * aspect;
  return {
    kind: "link",
    aspect,
    contours: [
      frame(aspect),
      roundedRect(left, 0.1, aspect * 0.84, 0.42, 0.03),
      trace([
        [aspect * 0.18, 0.46],
        [aspect * 0.38, 0.28],
        [aspect * 0.52, 0.4],
        [aspect * 0.66, 0.24],
        [aspect * 0.86, 0.46],
      ]),
      ...textLines(left, 0.66, 0.12, [aspect * 0.76, aspect * 0.5]),
    ],
  };
}

function todo(): ShapeDefinition {
  const aspect = 0.86;
  const left = 0.1 * aspect;
  const rows = [0.24, 0.46, 0.68];
  const contours: Contour[] = [
    frame(aspect),
    line(left, 0.1, aspect * 0.9, 0.1),
  ];
  rows.forEach((top, row) => {
    const size = 0.1;
    contours.push(roundedRect(left, top, size, size, 0.025));
    contours.push(
      line(
        left + 0.2,
        top + size / 2,
        left + 0.2 + aspect * (0.5 - row * 0.08),
        top + size / 2,
      ),
    );
  });
  contours.push(
    trace([
      [left + 0.02, 0.29],
      [left + 0.045, 0.325],
      [left + 0.085, 0.265],
    ]),
  );
  return { kind: "todo", aspect, contours };
}

function file(): ShapeDefinition {
  const aspect = 0.78;
  const fold = aspect * 0.3;
  return {
    kind: "file",
    aspect,
    contours: [
      trace([
        [0, 0.04],
        [aspect - fold, 0],
        [aspect, 0.2],
        [aspect, 0.96],
        [0, 1],
        [0, 0.04],
      ]),
      trace([
        [aspect - fold, 0],
        [aspect - fold, 0.2],
        [aspect, 0.2],
      ]),
      roundedRect(aspect * 0.12, 0.42, aspect * 0.3, 0.09, 0.03),
      ...textLines(aspect * 0.12, 0.64, 0.1, [
        aspect * 0.76,
        aspect * 0.76,
        aspect * 0.5,
      ]),
    ],
  };
}

function video(): ShapeDefinition {
  const aspect = 1.6;
  return {
    kind: "video",
    aspect,
    contours: [
      frame(aspect),
      circle(aspect / 2, 0.45, 0.2),
      trace([
        [aspect / 2 - 0.05, 0.35],
        [aspect / 2 - 0.05, 0.55],
        [aspect / 2 + 0.09, 0.45],
        [aspect / 2 - 0.05, 0.35],
      ]),
      line(aspect * 0.07, 0.86, aspect * 0.93, 0.86),
      circle(aspect * 0.34, 0.86, 0.026),
    ],
  };
}

function streak(): ShapeDefinition {
  const aspect = 1.25;
  const cell = 0.1;
  const gap = 0.032;
  const columns = 7;
  const rows = 4;
  const width = columns * cell + (columns - 1) * gap;
  const left = (aspect - width) / 2;
  const contours: Contour[] = [frame(aspect)];
  for (let row = 0; row < rows; row++) {
    for (let column = 0; column < columns; column++) {
      const x = left + column * (cell + gap);
      const y = 0.14 + row * (cell + gap);
      contours.push(roundedRect(x, y, cell, cell, 0.02));
      if ((row * 5 + column * 3) % 4 !== 1) {
        contours.push(line(x + 0.025, y + 0.075, x + 0.075, y + 0.025));
      }
    }
  }
  contours.push(line(left, 0.82, left + 0.34, 0.82));
  contours.push(line(left, 0.9, left + 0.2, 0.9));
  return { kind: "streak", aspect, contours };
}

const BUILDERS: Record<ShapeKind, () => ShapeDefinition> = {
  photo: () => photo(0.8, "photo"),
  landscape: () => photo(1.32, "landscape"),
  note,
  voice,
  countdown,
  link,
  todo,
  file,
  video,
  streak,
};

const cache = new Map<ShapeKind, ShapeDefinition>();

export function shapeOf(kind: ShapeKind): ShapeDefinition {
  let definition = cache.get(kind);
  if (!definition) {
    definition = BUILDERS[kind]();
    cache.set(kind, definition);
  }
  return definition;
}
