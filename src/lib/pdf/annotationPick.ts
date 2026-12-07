import type { PdfShape } from "./annotations";
import {
  boxDistance,
  polylineDistance,
  paintedDistance,
  type Point,
} from "./shapeEditing";

export type AnnotationKind = "shape" | "ink" | "highlight" | "text";

export interface AnnotationRef {
  kind: AnnotationKind;
  id: string;
  page: number;
}

export interface PickTarget extends AnnotationRef {
  element?: Element;
  distance(point: Point): number;
}

export const TAP_SLOP = 10;

const PDF_KINDS: [string, AnnotationKind][] = [
  ["inkAnnotation", "ink"],
  ["inkEditor", "ink"],
  ["highlightAnnotation", "highlight"],
  ["highlightEditor", "highlight"],
  ["freeTextAnnotation", "text"],
  ["freeTextEditor", "text"],
];

function kindOf(element: Element): AnnotationKind | null {
  for (const [name, kind] of PDF_KINDS) {
    if (element.classList.contains(name)) return kind;
  }
  return null;
}

function svgPoints(
  shape: SVGGeometryElement,
  points: ArrayLike<DOMPointInit>,
): Point[] {
  const matrix = shape.getScreenCTM();
  if (!matrix) return [];
  return Array.from(points, point => {
    const mapped = new DOMPoint(point.x, point.y).matrixTransform(matrix);
    return { x: mapped.x, y: mapped.y };
  });
}

// ponytail: fixed sample count; a stroke longer than ~2400 px on screen picks with up to 3 px error
const PATH_SAMPLES = 800;
const sampled = new WeakMap<SVGGeometryElement, DOMPointInit[]>();

function pathPoints(path: SVGGeometryElement): DOMPointInit[] {
  const cached = sampled.get(path);
  if (cached) return cached;
  const length = path.getTotalLength();
  const points = Array.from({ length: PATH_SAMPLES + 1 }, (_, i) =>
    path.getPointAtLength((length * i) / PATH_SAMPLES),
  );
  sampled.set(path, points);
  return points;
}

function strokeDistance(paths: SVGGeometryElement[]) {
  return function (point: Point) {
    let nearest = Infinity;
    for (const path of paths) {
      const points =
        path instanceof SVGPolylineElement
          ? svgPoints(path, Array.from(path.points))
          : svgPoints(path, pathPoints(path));
      if (points.length)
        nearest = Math.min(nearest, polylineDistance(point, points));
    }
    return nearest;
  };
}

function rectDistance(element: Element) {
  return function (point: Point) {
    const box = element.getBoundingClientRect();
    return boxDistance(point, box, true);
  };
}

function sameBox(a: DOMRect, b: DOMRect) {
  return (
    Math.abs(a.left - b.left) < 2 &&
    Math.abs(a.top - b.top) < 2 &&
    Math.abs(a.width - b.width) < 2 &&
    Math.abs(a.height - b.height) < 2
  );
}

function liveInkPaths(pageDiv: Element, editor: Element) {
  const box = editor.getBoundingClientRect();
  for (const svg of pageDiv.querySelectorAll<SVGSVGElement>(
    ".canvasWrapper > svg.draw",
  )) {
    if (!sameBox(svg.getBoundingClientRect(), box)) continue;
    const paths = [...svg.querySelectorAll<SVGGeometryElement>("path")];
    if (paths.length) return paths;
  }
  return null;
}

function pdfTarget(
  pageDiv: Element,
  element: Element,
  page: number,
): PickTarget | null {
  const kind = kindOf(element);
  const id = element.getAttribute("data-annotation-id") ?? element.id;
  const box = element.getBoundingClientRect();
  if (!kind || !id || box.width === 0 || box.height === 0) return null;
  let distance = rectDistance(element);
  if (kind === "ink") {
    const committed = element.querySelector("svg");
    const polylines = committed
      ? [...committed.querySelectorAll<SVGGeometryElement>("polyline, path")]
      : [];
    const live = committed ? null : liveInkPaths(pageDiv, element);
    if (committed && polylines.length) distance = strokeDistance(polylines);
    else if (live) distance = strokeDistance(live);
  }
  return { kind, id, page, element, distance };
}

export function pdfTargets(pageDiv: Element, page: number): PickTarget[] {
  const elements = pageDiv.querySelectorAll(
    ".annotationLayer > section[data-annotation-id], .annotationEditorLayer > :is(.inkEditor, .highlightEditor, .freeTextEditor)",
  );
  return [...elements].flatMap(
    element => pdfTarget(pageDiv, element, page) ?? [],
  );
}

export function shapeTargets(
  shapes: PdfShape[],
  page: number,
  pageBox: DOMRect,
  pt = 1,
): PickTarget[] {
  return shapes
    .filter(shape => shape.page === page)
    .map(shape => ({
      kind: "shape" as const,
      id: shape.id,
      page,
      distance: (point: Point) =>
        paintedDistance(
          shape,
          { x: point.x - pageBox.left, y: point.y - pageBox.top },
          pageBox.width,
          pageBox.height,
          pt,
        ),
    }));
}

export function pickAll(
  targets: PickTarget[],
  point: Point,
  reach: number,
): AnnotationRef[] {
  return targets
    .toReversed()
    .filter(target => target.distance(point) <= reach)
    .map(({ kind, id, page }) => ({ kind, id, page }));
}

export function editorAt(
  pageDiv: Element,
  page: number,
  kind: AnnotationKind,
  point: Point,
  reach: number,
  rank = 0,
) {
  const matches = pdfTargets(pageDiv, page)
    .toReversed()
    .filter(
      target =>
        target.kind === kind &&
        !!target.element?.closest(".annotationEditorLayer") &&
        target.distance(point) <= reach,
    );
  return (matches[rank] ?? matches[0])?.element as HTMLElement | undefined;
}

export function sameRef(a: AnnotationRef | null, b: AnnotationRef | null) {
  return !!a && !!b && a.kind === b.kind && a.id === b.id && a.page === b.page;
}

export interface TapMemory {
  point: Point;
  hits: AnnotationRef[];
}

export function nextPick(
  hits: AnnotationRef[],
  current: AnnotationRef | null,
  point: Point,
  last: TapMemory | null,
): AnnotationRef | null {
  if (!hits.length) return null;
  const again =
    !!last &&
    Math.hypot(point.x - last.point.x, point.y - last.point.y) <= TAP_SLOP;
  const index = hits.findIndex(hit => sameRef(hit, current));
  if (!again || index < 0) return hits[0];
  return hits[(index + 1) % hits.length];
}
