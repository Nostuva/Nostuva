const MAX_RATIO = 2;
const PIXEL_BUDGET = 8_000_000;
// 2 MP comes from the 3026×1200 Linux desktop run, where ratio 1 dropped the page to 3–30 fps.
const LINUX_PIXEL_BUDGET = 2_000_000;
const SNAP_SHARE = 0.9;

export function sceneRatio(
  width: number,
  height: number,
  devicePixelRatio: number,
  os: string,
): number {
  const budget = os === "linux" ? LINUX_PIXEL_BUDGET : PIXEL_BUDGET;
  const fit = Math.sqrt(budget / Math.max(1, width * height));
  const whole = Math.ceil(fit);
  const snapped = fit >= whole * SNAP_SHARE ? whole : fit;
  return Math.min(devicePixelRatio || 1, MAX_RATIO, snapped);
}
