export interface ZoomView {
  scale: number;
  x: number;
  y: number;
}

export interface ZoomFrame {
  stageWidth: number;
  stageHeight: number;
  fitWidth: number;
  fitHeight: number;
  maxScale: number;
}

export interface ZoomAnchor {
  cx: number;
  cy: number;
  view: ZoomView;
}

export interface AxisMotion {
  position: number;
  velocity: number;
  settled: boolean;
}

export const FIT: ZoomView = { scale: 1, x: 0, y: 0 };
export const FIT_SNAP = 1.06;
export const MIN_SCALE_FLOOR = 4;
export const MAX_SCALE_CEILING = 32;
export const TOGGLE_CEILING = 16;

const SCALE_RESISTANCE = 0.35;
const EDGE_REACH = 0.35;
const EDGE_PULL = 0.55;
const FRICTION_MS = 380;
const SPRING_FREQUENCY = 0.02;
const MAX_STEP_MS = 32;
const REST_SPEED = 0.01;
const REST_DISTANCE = 0.4;

export function clamp(value: number, low: number, high: number) {
  return Math.min(high, Math.max(low, value));
}

export function maxScaleFor(
  naturalWidth: number,
  fitWidth: number,
  pixelsPerCssPixel = 3,
) {
  if (!naturalWidth || !fitWidth) return MIN_SCALE_FLOOR;
  return clamp(
    (naturalWidth / fitWidth) * pixelsPerCssPixel,
    MIN_SCALE_FLOOR,
    MAX_SCALE_CEILING,
  );
}

export function panLimit(frame: ZoomFrame, scale: number) {
  return {
    x: Math.max(0, (frame.fitWidth * scale - frame.stageWidth) / 2),
    y: Math.max(0, (frame.fitHeight * scale - frame.stageHeight) / 2),
  };
}

export function softEdge(value: number, limit: number, extent: number) {
  const over = Math.abs(value) - limit;
  if (over <= 0) return value;
  const reach = extent * EDGE_REACH;
  return (
    Math.sign(value) *
    (limit + reach * (1 - 1 / (1 + (EDGE_PULL * over) / reach)))
  );
}

export function hardenEdge(value: number, limit: number, extent: number) {
  const over = Math.abs(value) - limit;
  if (over <= 0) return value;
  const reach = extent * EDGE_REACH;
  const eased = Math.min(over, reach * 0.999);
  const raw = (reach / EDGE_PULL) * (1 / (1 - eased / reach) - 1);
  return Math.sign(value) * (limit + raw);
}

export function softScale(raw: number, max: number) {
  if (raw < 1) return Math.pow(raw, SCALE_RESISTANCE);
  if (raw > max) return max * Math.pow(raw / max, SCALE_RESISTANCE);
  return raw;
}

export function hardenScale(shown: number, max: number) {
  if (shown < 1) return Math.pow(shown, 1 / SCALE_RESISTANCE);
  if (shown > max) return max * Math.pow(shown / max, 1 / SCALE_RESISTANCE);
  return shown;
}

export function anchorAt(
  frame: ZoomFrame,
  view: ZoomView,
  cx: number,
  cy: number,
): ZoomAnchor {
  const scale = hardenScale(view.scale, frame.maxScale);
  const limit = panLimit(frame, view.scale);
  const x = hardenEdge(view.x, limit.x, frame.stageWidth);
  const y = hardenEdge(view.y, limit.y, frame.stageHeight);
  const ratio = scale / view.scale;
  return {
    cx,
    cy,
    view: {
      scale,
      x: cx - (cx - x) * ratio,
      y: cy - (cy - y) * ratio,
    },
  };
}

export function anchoredView(
  frame: ZoomFrame,
  anchor: ZoomAnchor,
  cx: number,
  cy: number,
  ratio: number,
): ZoomView {
  const scale = softScale(anchor.view.scale * ratio, frame.maxScale);
  const ux = (anchor.cx - anchor.view.x) / anchor.view.scale;
  const uy = (anchor.cy - anchor.view.y) / anchor.view.scale;
  const limit = panLimit(frame, scale);
  return {
    scale,
    x: softEdge(cx - scale * ux, limit.x, frame.stageWidth),
    y: softEdge(cy - scale * uy, limit.y, frame.stageHeight),
  };
}

export function viewAround(
  frame: ZoomFrame,
  view: ZoomView,
  focalX: number,
  focalY: number,
  scale: number,
): ZoomView {
  if (scale <= FIT_SNAP) return FIT;
  const next = clamp(scale, 1, frame.maxScale);
  const ux = (focalX - view.x) / view.scale;
  const uy = (focalY - view.y) / view.scale;
  const limit = panLimit(frame, next);
  return {
    scale: next,
    x: clamp(focalX - next * ux, -limit.x, limit.x),
    y: clamp(focalY - next * uy, -limit.y, limit.y),
  };
}

export function settledView(frame: ZoomFrame, view: ZoomView): ZoomView {
  const scale = clamp(view.scale, 1, frame.maxScale);
  if (scale <= FIT_SNAP) return FIT;
  const limit = panLimit(frame, scale);
  const ratio = scale / view.scale;
  return {
    scale,
    x: clamp(view.x * ratio, -limit.x, limit.x),
    y: clamp(view.y * ratio, -limit.y, limit.y),
  };
}

export function isOutside(frame: ZoomFrame, view: ZoomView) {
  const settled = settledView(frame, view);
  return (
    Math.abs(settled.scale - view.scale) > 1e-3 ||
    Math.abs(settled.x - view.x) > REST_DISTANCE ||
    Math.abs(settled.y - view.y) > REST_DISTANCE
  );
}

export function coverScale(frame: ZoomFrame) {
  return Math.max(
    frame.stageWidth / frame.fitWidth,
    frame.stageHeight / frame.fitHeight,
  );
}

export function toggleScale(frame: ZoomFrame) {
  return clamp(coverScale(frame), 2, Math.min(TOGGLE_CEILING, frame.maxScale));
}

export function toggledView(
  frame: ZoomFrame,
  view: ZoomView,
  focalX: number,
  focalY: number,
): ZoomView {
  if (view.scale > FIT_SNAP) return FIT;
  return viewAround(frame, view, focalX, focalY, toggleScale(frame));
}

export function steppedView(
  frame: ZoomFrame,
  view: ZoomView,
  direction: 1 | -1,
  factor = 1.5,
): ZoomView {
  const scale = view.scale * (direction === 1 ? factor : 1 / factor);
  return viewAround(frame, view, 0, 0, scale);
}

export function easeOut(progress: number) {
  const inverse = 1 - clamp(progress, 0, 1);
  return 1 - inverse * inverse * inverse;
}

export function blendViews(from: ZoomView, to: ZoomView, progress: number) {
  const eased = easeOut(progress);
  return {
    scale: from.scale * Math.pow(to.scale / from.scale, eased),
    x: from.x + (to.x - from.x) * eased,
    y: from.y + (to.y - from.y) * eased,
  };
}

export function stepAxis(
  state: { position: number; velocity: number },
  limit: number,
  extent: number,
  elapsed: number,
): AxisMotion {
  const dt = Math.min(elapsed, MAX_STEP_MS);
  let { position, velocity } = state;
  const edge = Math.sign(position) * limit;
  const outside = Math.abs(position) > limit;
  if (outside) {
    const stiffness = SPRING_FREQUENCY * SPRING_FREQUENCY;
    const damping = 2 * SPRING_FREQUENCY;
    velocity += (-stiffness * (position - edge) - damping * velocity) * dt;
  } else {
    velocity *= Math.exp(-dt / FRICTION_MS);
  }
  position += velocity * dt;
  const reach = extent * EDGE_REACH;
  if (Math.abs(position) > limit + reach) {
    position = Math.sign(position) * (limit + reach);
    velocity = 0;
  }
  const settled =
    Math.abs(velocity) < REST_SPEED &&
    (Math.abs(position) <= limit || Math.abs(position) - limit < REST_DISTANCE);
  if (settled) {
    return {
      position: Math.abs(position) > limit ? edge : position,
      velocity: 0,
      settled: true,
    };
  }
  return { position, velocity, settled: false };
}
