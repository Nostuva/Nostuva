import type { ZoomGestureSink } from "$lib/utils/zoomGestures";
import {
  FIT,
  FIT_SNAP,
  anchorAt,
  anchoredView,
  blendViews,
  clamp,
  isOutside,
  maxScaleFor,
  panLimit,
  settledView,
  steppedView,
  stepAxis,
  toggledView,
  type ZoomAnchor,
  type ZoomFrame,
  type ZoomView,
} from "$lib/utils/zoomMotion";

export interface ImageZoomState {
  zoomed: boolean;
  engaged: boolean;
  percent: number;
}

interface ImageZoomHost {
  stage(): HTMLElement | undefined;
  image(): HTMLImageElement | undefined;
  /** The full picture's width when the element shows a smaller copy of it. */
  sourceWidth?(): number | undefined;
  changed(state: ImageZoomState): void;
}

const TWEEN_MS = 240;
const KEY_PAN_PX = 96;
const WHEEL_SETTLE_MS = 160;
const FLING_SPEED = 0.05;
const ZOOMED_ABOVE = 1.001;

function reducedMotion() {
  return matchMedia("(prefers-reduced-motion: reduce)").matches;
}

export function createImageZoom(host: ImageZoomHost) {
  let view: ZoomView = FIT;
  let anchor: ZoomAnchor | null = null;
  let frame: ZoomFrame | null = null;
  let moving = false;
  let engaged = false;
  let raf = 0;
  let wheelTimer: ReturnType<typeof setTimeout> | undefined;
  let reported: ImageZoomState = {
    zoomed: false,
    engaged: false,
    percent: 100,
  };

  function measure(): ZoomFrame | null {
    const stage = host.stage();
    const image = host.image();
    if (!stage || !image?.naturalWidth) return null;
    const fitWidth = image.offsetWidth;
    const fitHeight = image.offsetHeight;
    if (!fitWidth || !fitHeight) return null;
    return {
      stageWidth: stage.clientWidth,
      stageHeight: stage.clientHeight,
      fitWidth,
      fitHeight,
      maxScale: maxScaleFor(
        host.sourceWidth?.() ?? image.naturalWidth,
        fitWidth,
      ),
    };
  }

  function centre() {
    const rect = host.stage()?.getBoundingClientRect();
    if (!rect) return { x: 0, y: 0 };
    return { x: rect.left + rect.width / 2, y: rect.top + rect.height / 2 };
  }

  function report() {
    const image = host.image();
    const zoomed = view.scale > ZOOMED_ABOVE;
    const next = {
      zoomed,
      engaged: engaged || zoomed,
      percent: Math.round(view.scale * 100),
    };
    if (
      next.zoomed === reported.zoomed &&
      next.engaged === reported.engaged &&
      next.percent === reported.percent
    ) {
      return;
    }
    reported = next;
    host.changed(next);
  }

  function render() {
    const image = host.image();
    if (!image) return;
    const atFit = view.scale === 1 && view.x === 0 && view.y === 0;
    image.style.transform = atFit
      ? ""
      : `translate(${view.x}px, ${view.y}px) scale(${view.scale})`;
    image.style.willChange = moving || atFit ? "transform" : "";
    report();
  }

  function stopLoop() {
    cancelAnimationFrame(raf);
    raf = 0;
    clearTimeout(wheelTimer);
  }

  function finish() {
    moving = false;
    engaged = false;
    if (view.scale <= FIT_SNAP) view = FIT;
    render();
  }

  function run(step: (now: number, elapsed: number) => boolean) {
    stopLoop();
    moving = true;
    engaged = true;
    let previous = performance.now();
    function tick(now: number) {
      const elapsed = now - previous;
      previous = now;
      if (step(now, elapsed)) {
        raf = 0;
        finish();
        return;
      }
      raf = requestAnimationFrame(tick);
    }
    raf = requestAnimationFrame(tick);
  }

  function tweenTo(target: ZoomView) {
    if (reducedMotion()) {
      view = target;
      finish();
      return;
    }
    const from = view;
    const started = performance.now();
    run(now => {
      const progress = (now - started) / TWEEN_MS;
      view = blendViews(from, target, progress);
      render();
      return progress >= 1;
    });
  }

  function glide(velocity: { x: number; y: number }) {
    let speed = velocity;
    run((_now, elapsed) => {
      if (!frame) return true;
      const limit = panLimit(frame, view.scale);
      const x = stepAxis(
        { position: view.x, velocity: speed.x },
        limit.x,
        frame.stageWidth,
        elapsed,
      );
      const y = stepAxis(
        { position: view.y, velocity: speed.y },
        limit.y,
        frame.stageHeight,
        elapsed,
      );
      view = { scale: view.scale, x: x.position, y: y.position };
      speed = { x: x.velocity, y: y.velocity };
      render();
      return x.settled && y.settled;
    });
  }

  function release(velocity: { x: number; y: number } | null) {
    if (!frame) {
      finish();
      return;
    }
    const target = settledView(frame, view);
    if (reducedMotion()) {
      view = target;
      finish();
      return;
    }
    if (Math.abs(target.scale - view.scale) > 1e-3) {
      tweenTo(target);
      return;
    }
    const fling = velocity ?? { x: 0, y: 0 };
    if (Math.hypot(fling.x, fling.y) < FLING_SPEED && !isOutside(frame, view)) {
      finish();
      return;
    }
    glide(fling);
  }

  function ready() {
    stopLoop();
    frame = measure();
    return frame;
  }

  const sink: ZoomGestureSink = {
    zoomed: () => view.scale > ZOOMED_ABOVE,
    begin(x, y) {
      const current = ready();
      if (!current) return;
      const origin = centre();
      anchor = anchorAt(current, view, x - origin.x, y - origin.y);
      moving = true;
      engaged = true;
      render();
    },
    change(change) {
      if (!frame || !anchor) return;
      const origin = centre();
      view = anchoredView(
        frame,
        anchor,
        change.x - origin.x,
        change.y - origin.y,
        change.ratio,
      );
      render();
    },
    end(velocity) {
      anchor = null;
      release(velocity);
    },
    toggle(x, y) {
      const current = ready();
      if (!current) return;
      const origin = centre();
      tweenTo(toggledView(current, view, x - origin.x, y - origin.y));
    },
    wheelPan(dx, dy) {
      const current = ready();
      if (!current) return;
      const limit = panLimit(current, view.scale);
      view = {
        scale: view.scale,
        x: clamp(view.x + dx, -limit.x, limit.x),
        y: clamp(view.y + dy, -limit.y, limit.y),
      };
      moving = true;
      render();
      wheelTimer = setTimeout(finish, WHEEL_SETTLE_MS);
    },
  };

  return {
    sink,
    step(direction: 1 | -1) {
      const current = ready();
      if (current) tweenTo(steppedView(current, view, direction));
    },
    reset(animate = true) {
      stopLoop();
      anchor = null;
      if (animate && view.scale > 1) {
        tweenTo(FIT);
        return;
      }
      view = FIT;
      finish();
    },
    nudge(direction: { x: number; y: number }) {
      const current = ready();
      if (!current || view.scale <= ZOOMED_ABOVE) return;
      const limit = panLimit(current, view.scale);
      tweenTo({
        scale: view.scale,
        x: clamp(view.x + direction.x * KEY_PAN_PX, -limit.x, limit.x),
        y: clamp(view.y + direction.y * KEY_PAN_PX, -limit.y, limit.y),
      });
    },
    prepare() {
      render();
    },
    resize() {
      if (anchor) return;
      const current = measure();
      frame = current;
      if (!current) return;
      view = settledView(current, view);
      render();
    },
    destroy() {
      stopLoop();
      anchor = null;
      const image = host.image();
      image?.style.removeProperty("transform");
      image?.style.removeProperty("will-change");
    },
  };
}
