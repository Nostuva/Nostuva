import type { Contour, Pt } from "./shapes";

export interface Lane {
  first: number;
  last: number;
  total: number;
}

export interface Outline {
  aspect: number;
  xy: Float32Array;
  cum: Float32Array;
  starts: Int32Array;
  ends: Int32Array;
  lanes: Lane[];
  total: number;
}

function distance(a: Pt, b: Pt): number {
  return Math.hypot(b[0] - a[0], b[1] - a[1]);
}

export function buildOutline(definition: {
  aspect: number;
  contours: Contour[];
  lanes?: number[][];
}): Outline {
  const { aspect } = definition;
  const centred = (point: Pt): Pt => [point[0] - aspect / 2, point[1] - 0.5];
  const order = (
    definition.lanes ?? [definition.contours.map((_, index) => index)]
  ).filter(lane => lane.length > 0);
  const traced = order.map(lane =>
    lane.map(index => definition.contours[index].points.map(centred)),
  );

  const pointCount = traced.reduce(
    (sum, lane) =>
      sum + lane.reduce((inner, points) => inner + points.length, 0),
    0,
  );
  const contourCount = traced.reduce((sum, lane) => sum + lane.length, 0);
  const xy = new Float32Array(pointCount * 2);
  const cum = new Float32Array(pointCount);
  const starts = new Int32Array(contourCount);
  const ends = new Int32Array(contourCount);
  const lanes: Lane[] = [];
  let cursor = 0;
  let contour = 0;
  for (const group of traced) {
    const first = contour;
    let travelled = 0;
    for (const points of group) {
      starts[contour] = cursor;
      points.forEach((point, index) => {
        if (index > 0) travelled += distance(points[index - 1], point);
        xy[cursor * 2] = point[0];
        xy[cursor * 2 + 1] = point[1];
        cum[cursor] = travelled;
        cursor += 1;
      });
      ends[contour] = cursor;
      contour += 1;
    }
    lanes.push({ first, last: contour, total: travelled });
  }
  const total = lanes.reduce(
    (longest, lane) => Math.max(longest, lane.total),
    0,
  );
  return { aspect, xy, cum, starts, ends, lanes, total };
}
