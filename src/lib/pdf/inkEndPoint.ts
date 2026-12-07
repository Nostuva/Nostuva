import { Util } from "pdfjs-dist/legacy/build/pdf.mjs";

type InkCoordinates = number[] | Float32Array;

interface StrokeElement {
  line: InkCoordinates;
  points: InkCoordinates;
}

interface InkDrawer {
  end(x?: number, y?: number): unknown;
  getLastElement(): StrokeElement | undefined;
  toSVGPath(): string;
}

interface SavedInk {
  paths: {
    lines?: InkCoordinates[];
    points: InkCoordinates[];
  };
}

interface SerializedInk {
  paths: { lines: InkCoordinates[] };
  thickness: number;
  rect: number[];
}

interface EditorType {
  _editorType: number;
  prototype?: {
    serialize(
      isForCopying?: boolean,
    ): SerializedInk | { paths?: undefined } | null;
  };
  createDrawerInstance?(params: unknown): InkDrawer;
  deserializeDraw?(
    pageX: number,
    pageY: number,
    pageWidth: number,
    pageHeight: number,
    innerMargin: number,
    data: SavedInk,
  ): unknown;
}

interface UiManager {
  registerEditorTypes(types: EditorType[]): void;
}

const patched = new WeakSet<object>();

export function extendToLastPoint(element: StrokeElement | undefined) {
  if (!element || !Array.isArray(element.line)) return false;
  const { line, points } = element;
  if (points.length < 6 || line.length < 12) return false;
  const endX = line[line.length - 2];
  const endY = line[line.length - 1];
  const lastX = points[points.length - 2];
  const lastY = points[points.length - 1];
  if (Number.isNaN(endX) || (endX === lastX && endY === lastY)) return false;
  line.push(endX, endY, lastX, lastY, lastX, lastY);
  return true;
}

// pdf.js draws a stroke as curves through the midpoints of its points, so its last half segment is never drawn or saved.
function reachingLastPoint(drawer: InkDrawer): InkDrawer {
  const end = drawer.end.bind(drawer);
  drawer.end = (x?: number, y?: number) => {
    const result = end(x, y);
    return extendToLastPoint(drawer.getLastElement())
      ? { path: { d: drawer.toSVGPath() } }
      : result;
  };
  return drawer;
}

function rebuildStroke(points: InkCoordinates) {
  const line = [NaN, NaN, NaN, NaN, points[0], points[1]];
  if (points.length === 4) line.push(NaN, NaN, NaN, NaN, points[2], points[3]);
  // Match PDF.js's ink interpolation so reopening only changes the final segment.
  for (let at = 4; at < points.length; at += 2) {
    const ax = points[at - 4];
    const ay = points[at - 3];
    const bx = points[at - 2];
    const by = points[at - 1];
    const cx = points[at];
    const cy = points[at + 1];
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

function inkBounds(lines: InkCoordinates[], thickness: number) {
  const bounds = [Infinity, Infinity, -Infinity, -Infinity];
  for (const line of lines) {
    let x = line[4];
    let y = line[5];
    Util.pointBoundingBox(x, y, bounds);
    for (let at = 6; at < line.length; at += 6) {
      const cx1 = line[at];
      const cy1 = line[at + 1];
      const cx2 = line[at + 2];
      const cy2 = line[at + 3];
      const nextX = line[at + 4];
      const nextY = line[at + 5];
      if (Number.isNaN(cx1)) Util.pointBoundingBox(nextX, nextY, bounds);
      else
        Util.bezierBoundingBox(x, y, cx1, cy1, cx2, cy2, nextX, nextY, bounds);
      x = nextX;
      y = nextY;
    }
  }
  const [left, bottom, right, top] = bounds;
  if (!bounds.every(Number.isFinite)) return null;
  const radius = thickness / 2 || 0.5;
  return [left - radius, bottom - radius, right + radius, top + radius];
}

export function drawInkToLastPoint(uiManager: UiManager, inkType: number) {
  const register = uiManager.registerEditorTypes.bind(uiManager);
  uiManager.registerEditorTypes = types => {
    const ink = types.find(type => type._editorType === inkType);
    if (ink?.createDrawerInstance && !patched.has(ink)) {
      patched.add(ink);
      const create = ink.createDrawerInstance.bind(ink);
      ink.createDrawerInstance = params => reachingLastPoint(create(params));
      const serialize = ink.prototype?.serialize;
      if (ink.prototype && serialize)
        ink.prototype.serialize = function (isForCopying) {
          const data = serialize.call(this, isForCopying);
          // PDF.js's editor rectangle includes screen-space padding that changes with zoom.
          if (data?.paths && !isForCopying)
            data.rect =
              inkBounds(data.paths.lines, data.thickness) ?? data.rect;
          return data;
        };
      const deserialize = ink.deserializeDraw?.bind(ink);
      if (deserialize)
        ink.deserializeDraw = (x, y, width, height, margin, data) =>
          deserialize(
            x,
            y,
            width,
            height,
            margin,
            data.paths.lines
              ? data
              : {
                  ...data,
                  paths: {
                    ...data.paths,
                    lines: data.paths.points.map(rebuildStroke),
                  },
                },
          );
    }
    register(types);
  };
}
